//! Background polling: fetch backend data off the UI thread, hand snapshots back to it.
//!
//! The reactive runtime is thread-local — signals must be written on the UI thread. HTTP is
//! blocking and must NOT run there. So a [`Poller`] thread does the blocking fetch and sends plain
//! [`BackendSnapshot`] data over a channel; the UI thread drains it each frame and applies it to
//! its signals (`app::apply_snapshot`). This keeps the UI responsive while staying within the
//! single-threaded reactive contract.

use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use crate::api::client::{ApiClient, ApiError, ServerAction, Transport};
use crate::api::model::{LocalModelsStatus, ModelOption, SessionSummary};

/// A plain-data snapshot of backend state, produced off-thread and applied on the UI thread.
/// `Send`: it owns no signal handles, only decoded values. Each field is `None` when its fetch
/// failed on this tick, so a transient error leaves the corresponding signal unchanged.
#[derive(Debug, Default, Clone)]
pub struct BackendSnapshot {
    pub local_models: Option<LocalModelsStatus>,
    pub sessions: Option<Vec<SessionSummary>>,
    pub models: Option<Vec<ModelOption>>,
    /// Per-domain errors encountered on this tick, for logging.
    pub errors: Vec<ApiError>,
}

/// Fetch one snapshot via `client`. Runs anywhere (no signal access), so it is the unit the poller
/// thread calls. Best-effort per domain.
#[must_use]
pub fn fetch_snapshot<T: Transport>(client: &ApiClient<T>, sessions_limit: u32) -> BackendSnapshot {
    let mut snap = BackendSnapshot::default();
    match client.local_models_status() {
        Ok(s) => snap.local_models = Some(s),
        Err(e) => snap.errors.push(e),
    }
    match client.list_sessions(sessions_limit) {
        Ok(p) => snap.sessions = Some(p.sessions),
        Err(e) => snap.errors.push(e),
    }
    match client.model_options() {
        Ok(c) => snap.models = Some(c.models),
        Err(e) => snap.errors.push(e),
    }
    snap
}

/// Handle to a running poller thread. Dropping it signals the thread to stop at the next tick.
pub struct Poller {
    stop: Sender<()>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Poller {
    /// Spawn a thread that fetches a snapshot via `client` every `interval` and sends it on the
    /// returned receiver, until this `Poller` is dropped. The first snapshot is sent immediately.
    ///
    /// `client` must be `Send` (its transport performs the blocking I/O); the UI thread keeps the
    /// `Receiver` and drains it each frame via [`drain_latest`].
    pub fn spawn<T>(
        client: ApiClient<T>,
        sessions_limit: u32,
        interval: Duration,
    ) -> (Self, Receiver<BackendSnapshot>)
    where
        T: Transport + Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let handle = std::thread::Builder::new()
            .name("hermes-backend-poller".into())
            .spawn(move || loop {
                let _ = tx.send(fetch_snapshot(&client, sessions_limit));
                // Wait `interval` for a stop signal; Err(Timeout) means keep polling.
                match stop_rx.recv_timeout(interval) {
                    Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
            })
            .expect("spawn poller thread");
        (
            Self {
                stop: stop_tx,
                handle: Some(handle),
            },
            rx,
        )
    }
}

impl Drop for Poller {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// A write the UI requests against the local-models runtime. Executed off the UI thread by the
/// [`MutationWorker`]; the poller's next tick reflects the result in the pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalModelsMutation {
    StartServer,
    StopServer,
    InstallRuntime,
    SetEngine(String),
}

/// A worker thread that executes [`LocalModelsMutation`]s against the backend off the UI thread.
/// The UI sends mutations over the returned sender; errors are logged (the poller is the source of
/// truth for resulting state). Dropping it stops the thread.
pub struct MutationWorker {
    handle: Option<std::thread::JoinHandle<()>>,
}

impl MutationWorker {
    /// Spawn the worker. Returns it plus the sender the UI uses to request mutations. The thread
    /// exits when the sender is dropped.
    pub fn spawn<T>(client: ApiClient<T>) -> (Self, Sender<LocalModelsMutation>)
    where
        T: Transport + Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel::<LocalModelsMutation>();
        let handle = std::thread::Builder::new()
            .name("hermes-local-models-writes".into())
            .spawn(move || {
                while let Ok(mutation) = rx.recv() {
                    let result = match &mutation {
                        LocalModelsMutation::StartServer => {
                            client.set_local_server(ServerAction::Start).map(|_| ())
                        }
                        LocalModelsMutation::StopServer => {
                            client.set_local_server(ServerAction::Stop).map(|_| ())
                        }
                        LocalModelsMutation::InstallRuntime => {
                            client.install_local_runtime().map(|_| ())
                        }
                        LocalModelsMutation::SetEngine(name) => {
                            client.set_local_engine(name).map(|_| ())
                        }
                    };
                    if let Err(e) = result {
                        eprintln!("hermes: local-models {mutation:?} failed: {e}");
                    }
                }
            })
            .expect("spawn mutation worker");
        (
            Self {
                handle: Some(handle),
            },
            tx,
        )
    }
}

impl Drop for MutationWorker {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Drain the channel and return the MOST RECENT snapshot, discarding any older queued ones (the UI
/// only needs current state). `None` when nothing new arrived since the last drain. Non-blocking.
#[must_use]
pub fn drain_latest(rx: &Receiver<BackendSnapshot>) -> Option<BackendSnapshot> {
    let mut latest = None;
    while let Ok(snap) = rx.try_recv() {
        latest = Some(snap);
    }
    latest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::client::FakeTransport;

    const LOCAL: &str = r#"{"enabled":true,"runtime_installed":true,"server_running":true}"#;
    const SESSIONS: &str = r#"{"sessions":[{"id":"s","title":"T","message_count":1}]}"#;
    const MODELS: &str = r#"{"models":[{"provider":"openai","model":"gpt-4o","configured":true}]}"#;

    fn ok_client() -> ApiClient<FakeTransport> {
        ApiClient::new(
            FakeTransport::new()
                .with_ok("/api/local-models/status", LOCAL)
                .with_ok("/api/sessions?limit=50&offset=0", SESSIONS)
                .with_ok("/api/model/options", MODELS),
        )
    }

    #[test]
    fn fetch_snapshot_collects_all_domains() {
        let snap = fetch_snapshot(&ok_client(), 50);
        assert!(snap.errors.is_empty());
        assert_eq!(snap.local_models.unwrap().readiness_label(), "Running");
        assert_eq!(snap.sessions.unwrap().len(), 1);
        assert_eq!(snap.models.unwrap().len(), 1);
    }

    #[test]
    fn fetch_snapshot_records_errors_without_dropping_healthy_domains() {
        let client = ApiClient::new(
            FakeTransport::new()
                .with_ok("/api/sessions?limit=50&offset=0", SESSIONS)
                .with_transport_failure("/api/local-models/status", "down")
                .with_transport_failure("/api/model/options", "down"),
        );
        let snap = fetch_snapshot(&client, 50);
        assert_eq!(snap.errors.len(), 2);
        assert!(snap.sessions.is_some(), "healthy domain still captured");
        assert!(snap.local_models.is_none());
    }

    #[test]
    fn drain_latest_returns_the_newest_and_nothing_when_empty() {
        let (tx, rx) = std::sync::mpsc::channel();
        assert!(drain_latest(&rx).is_none(), "empty channel yields None");
        let a = BackendSnapshot {
            sessions: Some(vec![]),
            ..Default::default()
        };
        let b = BackendSnapshot {
            sessions: Some(vec![SessionSummary {
                id: "newest".into(),
                title: None,
                preview: None,
                message_count: 0,
                pinned: false,
                unread: false,
                last_active: 0,
            }]),
            ..Default::default()
        };
        tx.send(a).unwrap();
        tx.send(b).unwrap();
        let latest = drain_latest(&rx).expect("a snapshot");
        assert_eq!(
            latest.sessions.unwrap()[0].id,
            "newest",
            "older queued snapshot discarded"
        );
        assert!(drain_latest(&rx).is_none(), "channel drained");
    }

    #[test]
    fn mutation_worker_posts_requested_writes_and_stops_when_sender_drops() {
        let client = ApiClient::new(
            FakeTransport::new()
                .with_post_ok("/api/local-models/server", r#"{"ok":true}"#)
                .with_post_ok("/api/local-models/engine", r#"{"ok":true}"#),
        );
        // The worker consumes the client; assert via a FakeTransport whose posts we can read is not
        // possible after move, so this test just confirms the worker drains and stops cleanly.
        let (worker, tx) = MutationWorker::spawn(client);
        tx.send(LocalModelsMutation::StartServer).unwrap();
        tx.send(LocalModelsMutation::SetEngine("uzu".into()))
            .unwrap();
        // Dropping the sender ends the worker's recv loop; joining must not hang.
        drop(tx);
        drop(worker);
    }

    #[test]
    fn poller_sends_an_initial_snapshot_and_stops_on_drop() {
        let (poller, rx) = Poller::spawn(ok_client(), 50, Duration::from_millis(50));
        // The first snapshot is sent immediately; wait briefly for it.
        let snap = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("initial snapshot should arrive");
        assert!(snap.local_models.is_some());
        drop(poller); // joins the thread; must not hang
    }
}
