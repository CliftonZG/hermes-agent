//! Find or start the Hermes backend this window talks to.
//!
//! `HERMES_API=host:port` (+ `HERMES_API_KEY`) attaches to a running one. Otherwise the app starts
//! `hermes serve` itself on a free port, the way the Electron desktop does, and stops it on exit.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// Where the backend listens and the token it expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub authority: String,
    pub token: String,
}

/// The backend process this app started, if any. Dropping the last handle stops it.
#[derive(Clone, Default)]
pub struct BackendProcess(Arc<Mutex<Option<Child>>>);

impl BackendProcess {
    pub fn stop(&self) {
        if let Some(mut child) = self.0.lock().ok().and_then(|mut c| c.take()) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Test-only: kill the child in place (as if it crashed) without clearing the handle, so the
    /// socket thread sees a dead process and relaunches it.
    #[cfg(test)]
    pub fn kill_in_place(&self) {
        if let Ok(mut slot) = self.0.lock() {
            if let Some(child) = slot.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// Whether the `hermes serve` this app started is still alive. `true` when the app attached to
    /// an external backend (`HERMES_API`) and started no child of its own — that one is not ours
    /// to monitor or restart.
    #[must_use]
    pub fn is_running(&self) -> bool {
        let mut slot = match self.0.lock() {
            Ok(slot) => slot,
            Err(_) => return true,
        };
        match slot.as_mut() {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => true,
        }
    }
}

/// The port from the backend's `HERMES_BACKEND_READY port=N` line.
fn ready_port(line: &str) -> Option<u16> {
    line.split_once("_READY port=")?.1.trim().parse().ok()
}

fn random_token() -> std::io::Result<String> {
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Attach to `HERMES_API`, or start `hermes serve` (installing Hermes first when it is missing)
/// and wait until it is listening. Blocks; `progress` narrates each step.
pub fn connect_or_launch(
    process: &BackendProcess,
    progress: &dyn Fn(String),
) -> Result<Endpoint, String> {
    if let Ok(authority) = std::env::var("HERMES_API") {
        let token = std::env::var("HERMES_API_KEY")
            .map_err(|_| "HERMES_API is set, so HERMES_API_KEY must be too".to_string())?;
        return Ok(Endpoint { authority, token });
    }
    let bin = crate::api::setup::ensure_hermes(progress)?;
    progress("Starting Hermes".into());
    let token = random_token().map_err(|e| format!("could not create a session token: {e}"))?;
    let mut child = Command::new(&bin)
        .args(["serve", "--host", "127.0.0.1", "--port", "0"])
        .env("HERMES_DASHBOARD_SESSION_TOKEN", &token)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| {
            format!(
                "could not run `{}`: {e}. Set HERMES_BIN to a working hermes.",
                bin.display()
            )
        })?;
    let stdout = child.stdout.take().ok_or("backend has no stdout")?;
    if let Ok(mut slot) = process.0.lock() {
        *slot = Some(child);
    }
    let mut lines = BufReader::new(stdout).lines();
    let mut tail = Vec::new();
    for line in lines.by_ref().map_while(Result::ok) {
        if let Some(port) = ready_port(&line) {
            // Keep draining so the backend never blocks on a full pipe.
            std::thread::spawn(move || lines.map_while(Result::ok).for_each(drop));
            return Ok(Endpoint {
                authority: format!("127.0.0.1:{port}"),
                token,
            });
        }
        tail.push(line);
        if tail.len() > 3 {
            tail.remove(0);
        }
    }
    Err(format!(
        "`hermes serve` exited before it was ready. {}",
        tail.join(" ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_port_from_either_ready_line() {
        assert_eq!(ready_port("HERMES_BACKEND_READY port=18990"), Some(18990));
        assert_eq!(ready_port("HERMES_DASHBOARD_READY port=5"), Some(5));
        assert_eq!(
            ready_port("  Hermes backend listening on 127.0.0.1:1"),
            None
        );
    }
}
