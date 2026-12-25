//! A minimal blocking HTTP/1.1 transport over `std::net`, for the local backend gateway.
//!
//! The Hermes backend serves its REST API from a localhost HTTP endpoint, so the desktop needs
//! only plain HTTP to `127.0.0.1:<port>` — no TLS, no async, no external HTTP crate. This keeps
//! the native app's dependency surface tiny. A remote/HTTPS backend would need a real client; that
//! is out of scope for the local-first desktop.
//!
//! Scope: GET and POST of JSON bodies, fixed `Content-Length` responses or `Connection: close`.
//! Chunked transfer-encoding is not handled (the gateway sends `Content-Length`).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use crate::api::client::{ApiError, RawResponse, Transport};

/// Blocking HTTP transport pointed at a base authority like `127.0.0.1:18789`.
pub struct HttpTransport {
    authority: String,
    bearer: Option<String>,
    timeout: Duration,
}

impl HttpTransport {
    /// Target `authority` (`host:port`), with an optional bearer token for `Authorization`.
    #[must_use]
    pub fn new(authority: impl Into<String>, bearer: Option<String>) -> Self {
        Self {
            authority: authority.into(),
            bearer,
            timeout: Duration::from_secs(30),
        }
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<RawResponse, ApiError> {
        let mut stream = TcpStream::connect(&self.authority)
            .map_err(|e| ApiError::Transport(format!("connect {}: {e}", self.authority)))?;
        stream
            .set_read_timeout(Some(self.timeout))
            .and_then(|()| stream.set_write_timeout(Some(self.timeout)))
            .map_err(|e| ApiError::Transport(e.to_string()))?;

        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept: application/json\r\n",
            self.authority
        );
        if let Some(token) = &self.bearer {
            req.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        if let Some(b) = body {
            req.push_str("Content-Type: application/json\r\n");
            req.push_str(&format!("Content-Length: {}\r\n", b.len()));
        }
        req.push_str("\r\n");
        if let Some(b) = body {
            req.push_str(b);
        }

        stream
            .write_all(req.as_bytes())
            .map_err(|e| ApiError::Transport(format!("write: {e}")))?;

        let mut raw = Vec::new();
        stream
            .read_to_end(&mut raw)
            .map_err(|e| ApiError::Transport(format!("read: {e}")))?;
        parse_response(&raw)
    }
}

impl Transport for HttpTransport {
    fn get(&self, path: &str) -> Result<RawResponse, ApiError> {
        self.request("GET", path, None)
    }

    fn post(&self, path: &str, body: String) -> Result<RawResponse, ApiError> {
        self.request("POST", path, Some(&body))
    }

    fn patch(&self, path: &str, body: String) -> Result<RawResponse, ApiError> {
        self.request("PATCH", path, Some(&body))
    }

    fn delete(&self, path: &str) -> Result<RawResponse, ApiError> {
        self.request("DELETE", path, None)
    }
}

/// Parse an HTTP/1.1 response into status + body. Tolerant: needs a status line and the blank line
/// separating headers from body; ignores every header except to find the body start.
fn parse_response(raw: &[u8]) -> Result<RawResponse, ApiError> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text.split_once("\r\n\r\n").ok_or_else(|| {
        ApiError::Transport("malformed response: no header/body separator".into())
    })?;
    let status_line = head
        .lines()
        .next()
        .ok_or_else(|| ApiError::Transport("empty response".into()))?;
    // "HTTP/1.1 200 OK"
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| ApiError::Transport(format!("bad status line: {status_line}")))?;
    Ok(RawResponse {
        status,
        body: body.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    /// Spawn a one-shot HTTP server that returns `response` to the first request, and return its
    /// authority. The server records the raw request into `captured`.
    fn one_shot_server(response: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let authority = listener.local_addr().unwrap().to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            if let Ok((mut sock, _)) = listener.accept() {
                let mut buf = [0u8; 2048];
                let n = sock.read(&mut buf).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).to_string());
                let _ = sock.write_all(response.as_bytes());
            }
        });
        (authority, rx)
    }

    #[test]
    fn get_parses_a_200_json_body_and_sends_the_right_request_line() {
        let (authority, rx) = one_shot_server(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 15\r\n\r\n{\"ok\":true,\"x\":1}",
        );
        let t = HttpTransport::new(authority, Some("tok".into()));
        let resp = t.get("/api/status").expect("request should succeed");
        assert_eq!(resp.status, 200);
        assert!(resp.body.starts_with("{\"ok\":true"));
        let req = rx.recv().unwrap();
        assert!(
            req.starts_with("GET /api/status HTTP/1.1"),
            "req was: {req}"
        );
        assert!(req.contains("Authorization: Bearer tok"));
    }

    #[test]
    fn non_200_status_is_reported() {
        let (authority, _rx) = one_shot_server(
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 7\r\n\r\nstarting",
        );
        let t = HttpTransport::new(authority, None);
        let resp = t.get("/api/status").expect("transport succeeds");
        assert_eq!(resp.status, 503);
        assert_eq!(resp.body, "starting");
    }

    #[test]
    fn post_sends_body_and_content_length() {
        let (authority, rx) = one_shot_server("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        let t = HttpTransport::new(authority, None);
        let resp = t
            .post("/api/model/set", "{\"m\":1}".into())
            .expect("post ok");
        assert_eq!(resp.status, 200);
        let req = rx.recv().unwrap();
        assert!(req.starts_with("POST /api/model/set HTTP/1.1"));
        assert!(req.contains("Content-Length: 7"));
        assert!(req.ends_with("{\"m\":1}"));
    }

    #[test]
    fn connect_failure_is_a_transport_error() {
        // Port 1 is privileged and unused; connect should fail fast.
        let t = HttpTransport::new("127.0.0.1:1", None);
        assert!(matches!(t.get("/api/status"), Err(ApiError::Transport(_))));
    }
}
