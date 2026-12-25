//! WebSocket adapter implementing [`PromptTransport`] over the gateway's `/api/ws` endpoint.
//!
//! The protocol logic (request building, event decoding) lives in [`crate::api::prompt`]; this is
//! the transport that carries the bytes. It owns a background thread running tungstenite's blocking
//! `WebSocket`: outbound JSON-RPC frames are queued from the UI thread over one channel, inbound
//! event frames land on another. The UI thread never blocks on the socket — it enqueues sends and
//! polls `try_next_event` each frame, exactly like the backend poller.
//!
//! Plain `ws://` only (the localhost gateway); no TLS. On connect failure the thread exits and
//! sends surface as errors.

use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use tungstenite::Message;

use crate::api::client::ApiError;
use crate::api::prompt::PromptTransport;

/// A connected prompt WebSocket. Dropping it closes the socket and joins the I/O thread.
pub struct WsPromptTransport {
    outbound: Sender<String>,
    inbound: Receiver<String>,
    stop: Sender<()>,
    handle: Option<JoinHandle<()>>,
}

impl WsPromptTransport {
    /// Connect to `ws://<authority>/api/ws` (optionally presenting `bearer` as a query token, the
    /// gateway's one-use ticket style) and start the I/O thread. Returns an error if the initial
    /// connection fails.
    pub fn connect(authority: &str, bearer: Option<&str>) -> Result<Self, ApiError> {
        let url = match bearer {
            Some(tok) => format!("ws://{authority}/api/ws?token={tok}"),
            None => format!("ws://{authority}/api/ws"),
        };
        let (mut socket, _resp) = tungstenite::connect(&url)
            .map_err(|e| ApiError::Transport(format!("ws connect {url}: {e}")))?;

        // Non-blocking reads so the I/O loop can interleave sends and a stop check without parking
        // on recv. WouldBlock is the idle case.
        if let tungstenite::stream::MaybeTlsStream::Plain(s) = socket.get_ref() {
            let _ = s.set_nonblocking(true);
        }

        let (out_tx, out_rx) = std::sync::mpsc::channel::<String>();
        let (in_tx, in_rx) = std::sync::mpsc::channel::<String>();
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();

        let handle = std::thread::Builder::new()
            .name("hermes-ws-prompt".into())
            .spawn(move || io_loop(&mut socket, &out_rx, &in_tx, &stop_rx))
            .map_err(|e| ApiError::Transport(format!("spawn ws thread: {e}")))?;

        Ok(Self {
            outbound: out_tx,
            inbound: in_rx,
            stop: stop_tx,
            handle: Some(handle),
        })
    }
}

/// The I/O loop: pump queued outbound frames, drain inbound frames, and poll for a stop signal.
/// Runs until the socket closes, a stop is requested, or the outbound channel is dropped.
fn io_loop(
    socket: &mut tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>,
    out_rx: &Receiver<String>,
    in_tx: &Sender<String>,
    stop_rx: &Receiver<()>,
) {
    loop {
        if stop_rx.try_recv().is_ok() {
            let _ = socket.close(None);
            let _ = socket.flush();
            return;
        }
        // Send everything queued from the UI thread.
        let mut disconnected = false;
        loop {
            match out_rx.try_recv() {
                Ok(frame) => {
                    if socket.send(Message::text(frame)).is_err() {
                        return;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            let _ = socket.close(None);
            return;
        }
        // Drain any inbound frames.
        match socket.read() {
            Ok(Message::Text(text)) => {
                if in_tx.send(text.to_string()).is_err() {
                    return; // UI side gone
                }
                continue; // keep draining before sleeping
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {} // ignore binary/ping/pong at this layer
            Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                // Idle: nothing to read right now.
                std::thread::sleep(Duration::from_millis(16));
            }
            Err(_) => return, // connection error/closed
        }
    }
}

impl WsPromptTransport {
    /// A clonable outbound sender for queuing `prompt.submit` frames from the UI thread. Lets the
    /// app's submit handler enqueue sends without holding the transport directly.
    #[must_use]
    pub fn sender(&self) -> Sender<String> {
        self.outbound.clone()
    }
}

impl PromptTransport for WsPromptTransport {
    fn send(&self, wire: &str) -> Result<(), ApiError> {
        self.outbound
            .send(wire.to_owned())
            .map_err(|_| ApiError::Transport("ws prompt transport is closed".into()))
    }

    fn try_next_event(&self) -> Option<String> {
        self.inbound.try_recv().ok()
    }
}

impl Drop for WsPromptTransport {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::prompt::{build_submit, decode_event, StreamEvent};
    use std::net::TcpListener;

    /// A minimal WebSocket echo/scripted server for one client, enough to exercise the adapter:
    /// completes the handshake, then sends each frame in `script` as a text message, and collects
    /// whatever the client sends. Returns (authority, received-frames receiver).
    fn scripted_ws_server(script: Vec<String>) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let authority = listener.local_addr().unwrap().to_string();
        let (recv_tx, recv_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            // Use tungstenite's server handshake so framing matches the client.
            let mut ws = tungstenite::accept(stream).unwrap();
            for frame in script {
                let _ = ws.send(Message::text(frame));
            }
            // Read one client frame (the prompt.submit), record it, then close.
            if let Ok(Message::Text(t)) = ws.read() {
                let _ = recv_tx.send(t.to_string());
            }
            let _ = ws.close(None);
        });
        (authority, recv_rx)
    }

    #[test]
    fn connect_failure_is_a_transport_error() {
        // Nothing listening on this port.
        match WsPromptTransport::connect("127.0.0.1:1", None) {
            Err(ApiError::Transport(_)) => {}
            Ok(_) => panic!("connect should fail with nothing listening"),
            Err(other) => panic!("expected a transport error, got {other:?}"),
        }
    }

    #[test]
    fn round_trips_a_submit_and_decodes_streamed_events() {
        let events = vec![
            r#"{"method":"message.start","params":{"session_id":"s"}}"#.to_string(),
            r#"{"method":"message.delta","params":{"session_id":"s","text":"Hi"}}"#.to_string(),
            r#"{"method":"message.complete","params":{"session_id":"s","text":"Hi!"}}"#.to_string(),
        ];
        let (authority, received) = scripted_ws_server(events);
        let ws = WsPromptTransport::connect(&authority, None).expect("connect");

        // Send a prompt.submit.
        ws.send(&build_submit("s", "sub-1", "hello").to_wire())
            .expect("send");

        // Collect the three streamed events (poll with a timeout).
        let mut decoded = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while decoded.len() < 3 && std::time::Instant::now() < deadline {
            if let Some(line) = ws.try_next_event() {
                decoded.push(decode_event(&line));
            } else {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(decoded.len(), 3, "should receive all three events");
        assert_eq!(
            decoded[0],
            StreamEvent::Start {
                session_id: "s".into()
            }
        );
        assert_eq!(
            decoded[1],
            StreamEvent::Delta {
                session_id: "s".into(),
                text: "Hi".into()
            }
        );
        assert_eq!(
            decoded[2],
            StreamEvent::Complete {
                session_id: "s".into(),
                text: Some("Hi!".into())
            }
        );

        // The server received our submit frame.
        let got = received
            .recv_timeout(Duration::from_secs(2))
            .expect("server got the submit");
        let v: serde_json::Value = serde_json::from_str(&got).unwrap();
        assert_eq!(v["method"], "prompt.submit");
        assert_eq!(v["params"]["input"], "hello");

        // Dropping closes cleanly (must not hang).
        drop(ws);
    }
}
