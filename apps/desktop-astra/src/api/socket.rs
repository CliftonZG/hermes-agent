//! The thread that starts the backend and owns the gateway WebSocket.

use std::io::ErrorKind;
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::Duration;

use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

use crate::api::backend::{connect_or_launch, BackendProcess, Endpoint};
use crate::api::gateway::{Command, Event, Protocol, Routed};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

/// Start the backend, then keep a gateway socket open (reconnecting), until `commands` closes.
/// `endpoint` receives the address once, for the REST thread. `wake` repaints the window.
pub fn spawn(
    process: BackendProcess,
    commands: Receiver<Command>,
    events: Sender<Routed>,
    endpoint: Sender<Endpoint>,
    wake: fn(),
) {
    std::thread::spawn(move || {
        // Session-scoped events go out tagged; connection-global lines (setup, connected,
        // disconnected) go out with no session via `emit`.
        let route = |routed: Routed| {
            let _ = events.send(routed);
            wake();
        };
        let emit = |event: Event| route(event.into());
        // Setup failures wait for a retry from the setup screen instead of ending the thread.
        let mut target = loop {
            match connect_or_launch(&process, &|line| emit(Event::Setup(line))) {
                Ok(target) => break target,
                Err(message) => {
                    emit(Event::SetupFailed(message));
                    loop {
                        match commands.recv() {
                            Ok(Command::RetrySetup) => break,
                            Ok(_) => {}
                            Err(_) => return,
                        }
                    }
                }
            }
        };
        let _ = endpoint.send(target.clone());
        let mut protocol = Protocol::default();
        let mut restarts = 0u32;
        loop {
            match open(&target) {
                Ok(mut socket) => {
                    emit(Event::Connected);
                    restarts = 0;
                    match pump(&mut socket, &mut protocol, &commands, &route) {
                        Ok(()) => return,
                        Err(message) => emit(Event::Disconnected(message)),
                    }
                }
                Err(message) => emit(Event::Disconnected(message)),
            }
            // A backend this app started that has since exited is relaunched, so Start server and
            // the rest work again instead of hitting a dead port forever. A fresh launch gets a
            // new port and token, which the REST thread picks up from the endpoint channel.
            if !process.is_running() {
                // Say why it died, from its own output, so a crash loop is diagnosable.
                let log = process.recent_log();
                emit(Event::Disconnected(if log.is_empty() {
                    "the Hermes backend stopped".into()
                } else {
                    format!("the Hermes backend stopped: {log}")
                }));
                // Back off so a backend that crashes on every launch does not spin: 2s then up to
                // 16s. After several failures, hand the user the setup screen with the reason.
                restarts += 1;
                if restarts > 4 {
                    emit(Event::SetupFailed(if log.is_empty() {
                        "The Hermes backend keeps stopping right after it starts.".into()
                    } else {
                        format!("The Hermes backend keeps stopping right after it starts: {log}")
                    }));
                    loop {
                        match commands.recv() {
                            Ok(Command::RetrySetup) => break,
                            Ok(_) => {}
                            Err(_) => return,
                        }
                    }
                    restarts = 0;
                }
                let wait = (2u64 << restarts.min(3)).min(16);
                emit(Event::Setup(format!(
                    "The local backend stopped. Restarting it (attempt {restarts})…"
                )));
                std::thread::sleep(Duration::from_secs(wait));
                match connect_or_launch(&process, &|line| emit(Event::Setup(line))) {
                    Ok(fresh) => {
                        target = fresh.clone();
                        protocol = Protocol::default();
                        let _ = endpoint.send(fresh);
                        continue;
                    }
                    Err(message) => emit(Event::SetupFailed(message)),
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

fn open(target: &Endpoint) -> Result<Socket, String> {
    let url = format!("ws://{}/api/ws?token={}", target.authority, target.token);
    let (socket, _) = tungstenite::connect(&url)
        .map_err(|e| format!("could not connect to {}: {e}", target.authority))?;
    if let MaybeTlsStream::Plain(stream) = socket.get_ref() {
        stream
            .set_read_timeout(Some(Duration::from_millis(30)))
            .map_err(|e| e.to_string())?;
    }
    Ok(socket)
}

/// `Ok` when the app is shutting down, `Err` when the connection dropped.
fn pump(
    socket: &mut Socket,
    protocol: &mut Protocol,
    commands: &Receiver<Command>,
    route: &dyn Fn(Routed),
) -> Result<(), String> {
    let send = |socket: &mut Socket, frames: Vec<String>| {
        frames
            .into_iter()
            .try_for_each(|f| socket.send(Message::text(f)))
            .map_err(|e| e.to_string())
    };
    send(socket, protocol.on_connect())?;
    loop {
        loop {
            match commands.try_recv() {
                Ok(command) => send(socket, protocol.on_command(command))?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                let (events, frames) = protocol.on_frame(&text);
                events.into_iter().for_each(route);
                send(socket, frames)?;
            }
            Ok(Message::Close(_)) => return Err("the backend closed the connection".into()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}
