//! Find or start the Hermes backend this window talks to.
//!
//! `HERMES_API=host:port` (+ `HERMES_API_KEY`) attaches to a running one. Otherwise the app starts
//! `hermes serve` itself on a free port, the way the Electron desktop does, and stops it on exit.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// Where the backend listens and the token it expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub authority: String,
    pub token: String,
}

/// How many recent output lines to keep for a crash report.
const LOG_TAIL: usize = 12;

#[derive(Default)]
struct Inner {
    child: Option<Child>,
    /// The most recent stdout+stderr lines, newest last, for diagnosing a crash.
    log: VecDeque<String>,
}

/// The backend process this app started, if any, plus its recent output. Dropping the last handle
/// stops it.
#[derive(Clone, Default)]
pub struct BackendProcess(Arc<Mutex<Inner>>);

impl BackendProcess {
    fn push_log(&self, line: String) {
        if let Ok(mut inner) = self.0.lock() {
            inner.log.push_back(line);
            while inner.log.len() > LOG_TAIL {
                inner.log.pop_front();
            }
        }
    }

    /// The backend's recent output, for a crash message. Empty when it printed nothing.
    #[must_use]
    pub fn recent_log(&self) -> String {
        self.0
            .lock()
            .map(|inner| inner.log.iter().cloned().collect::<Vec<_>>().join(" · "))
            .unwrap_or_default()
    }
}

impl BackendProcess {
    pub fn stop(&self) {
        if let Some(mut child) = self.0.lock().ok().and_then(|mut c| c.child.take()) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Test-only: kill the child in place (as if it crashed) without clearing the handle, so the
    /// socket thread sees a dead process and relaunches it.
    #[cfg(test)]
    pub fn kill_in_place(&self) {
        if let Ok(mut inner) = self.0.lock() {
            if let Some(child) = inner.child.as_mut() {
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
        let mut inner = match self.0.lock() {
            Ok(inner) => inner,
            Err(_) => return true,
        };
        match inner.child.as_mut() {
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

/// The outcome of one spawn attempt: a live endpoint, or the backend's exit output.
enum Spawned {
    Ready(Endpoint),
    Exited(String),
}

/// Attach to `HERMES_API`, or start `hermes serve` (installing Hermes first when it is missing)
/// and wait until it is listening. Blocks; `progress` narrates each step. When a stale backend
/// from a previous run is already holding the host, this stops it and retries once, so a leftover
/// server settles itself instead of blocking startup.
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
    match spawn_serve(process, &bin, progress)? {
        Spawned::Ready(endpoint) => Ok(endpoint),
        Spawned::Exited(output)
            if output.contains("already running") || output.contains("Refusing to start") =>
        {
            // A stale backend from a previous run owns the host; the message names its port but
            // not its token, so stop it and start our own, which we can authenticate to.
            progress("A previous Hermes backend is still running — restarting it…".into());
            stop_stale(&bin);
            std::thread::sleep(std::time::Duration::from_millis(400));
            match spawn_serve(process, &bin, progress)? {
                Spawned::Ready(endpoint) => Ok(endpoint),
                Spawned::Exited(output) => Err(exit_reason(&output)),
            }
        }
        Spawned::Exited(output) => Err(exit_reason(&output)),
    }
}

/// `hermes serve --stop`, best effort: a failure here just means the retry will report the
/// original conflict.
fn stop_stale(bin: &std::path::Path) {
    let _ = Command::new(bin)
        .args(["serve", "--stop"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn exit_reason(output: &str) -> String {
    if output.is_empty() {
        "`hermes serve` exited before it was ready.".to_owned()
    } else {
        format!("`hermes serve` exited before it was ready: {output}")
    }
}

/// Spawn `hermes serve` and wait for its ready line or exit. On exit, returns the recent output.
fn spawn_serve(
    process: &BackendProcess,
    bin: &std::path::Path,
    progress: &dyn Fn(String),
) -> Result<Spawned, String> {
    progress("Starting Hermes".into());
    let token = random_token().map_err(|e| format!("could not create a session token: {e}"))?;
    let mut child = Command::new(bin)
        .args(["serve", "--host", "127.0.0.1", "--port", "0"])
        .env("HERMES_DASHBOARD_SESSION_TOKEN", &token)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            format!(
                "could not run `{}`: {e}. Set HERMES_BIN to a working hermes.",
                bin.display()
            )
        })?;
    let stdout = child.stdout.take().ok_or("backend has no stdout")?;
    // stderr carries the crash: drain it on its own thread into the shared log, so a backend that
    // dies (now or after it was ready) leaves its reason behind instead of a silent dead port.
    if let Some(stderr) = child.stderr.take() {
        let sink = process.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    sink.push_log(line);
                }
            }
        });
    }
    if let Ok(mut inner) = process.0.lock() {
        inner.child = Some(child);
    }
    let mut lines = BufReader::new(stdout).lines();
    for line in lines.by_ref().map_while(Result::ok) {
        if let Some(port) = ready_port(&line) {
            // Keep draining stdout into the log so the pipe never blocks and a later crash is
            // still explained by its final output.
            let sink = process.clone();
            std::thread::spawn(move || {
                for line in lines.map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        sink.push_log(line);
                    }
                }
            });
            return Ok(Spawned::Ready(Endpoint {
                authority: format!("127.0.0.1:{port}"),
                token,
            }));
        }
        process.push_log(line);
    }
    // stdout closed before a ready line: the backend exited during startup. Give stderr a beat to
    // flush, then hand back its recent output for the caller to interpret (a conflict to recover
    // from, or a crash to report).
    std::thread::sleep(std::time::Duration::from_millis(200));
    Ok(Spawned::Exited(process.recent_log()))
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
