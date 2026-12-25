//! The thread that keeps the panes current and performs their writes.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use serde_json::{json, Value};

use crate::api::backend::Endpoint;
use crate::api::client::{ApiClient, ApiError, Transport};
use crate::api::http::HttpTransport;
use crate::api::model::{Job, LocalModelsStatus, ModelCatalog, SessionSummary};

/// A change the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write {
    SetModel {
        provider: String,
        model: String,
    },
    Server {
        start: bool,
    },
    InstallRuntime,
    /// Install a user-installed engine (mirai uzu) through the backend.
    InstallEngine(String),
    Quickstart,
    Activate(String),
    /// Choose the engine; `model` for a single-model engine; `start` also starts the server.
    SetEngine {
        engine: String,
        model: Option<String>,
        start: bool,
    },
}

impl Write {
    fn request(&self) -> (&'static str, Value) {
        match self {
            Write::SetModel { provider, model } => (
                "/api/model/set",
                json!({"scope": "main", "provider": provider, "model": model}),
            ),
            Write::Server { start } => (
                "/api/local-models/server",
                json!({"action": if *start { "start" } else { "stop" }}),
            ),
            Write::InstallRuntime => ("/api/local-models/runtime/install", json!({})),
            Write::InstallEngine(engine) => (
                "/api/local-models/engine/install",
                json!({"engine": engine}),
            ),
            Write::Quickstart => ("/api/local-models/quickstart", json!({})),
            Write::Activate(id) => ("/api/local-models/activate", json!({"model_id": id})),
            Write::SetEngine {
                engine,
                model,
                start,
            } => (
                "/api/local-models/engine",
                json!({"engine": engine, "model": model, "start": start}),
            ),
        }
    }
}

/// One refresh. A `None` domain failed this round and keeps its previous value.
#[derive(Debug, Default)]
pub struct Snapshot {
    pub sessions: Option<Vec<SessionSummary>>,
    pub catalog: Option<ModelCatalog>,
    pub local: Option<LocalModelsStatus>,
    pub jobs: Option<Vec<Job>>,
    /// The outcome of a write, or why a read failed.
    pub notice: Option<String>,
}

fn read<R>(result: Result<R, ApiError>, notice: &mut Option<String>) -> Option<R> {
    result.map_err(|e| *notice = Some(e.to_string())).ok()
}

pub fn fetch<T: Transport>(client: &ApiClient<T>, with_catalog: bool) -> Snapshot {
    let mut notice = None;
    // The session store answers 503 until the first chat starts the gateway; not worth a warning.
    let sessions = client.sessions().ok().map(|p| p.sessions);
    Snapshot {
        sessions,
        catalog: with_catalog
            .then(|| read(client.model_catalog(), &mut notice))
            .flatten(),
        local: read(client.local_status(), &mut notice),
        jobs: read(client.local_jobs(), &mut notice).map(|j| j.jobs),
        notice,
    }
}

/// Wait for the backend address, then refresh every few seconds and after each write.
pub fn spawn(
    endpoint: Receiver<Endpoint>,
    writes: Receiver<Write>,
    snapshots: Sender<Snapshot>,
    wake: fn(),
) {
    std::thread::spawn(move || {
        let Ok(endpoint) = endpoint.recv() else {
            return;
        };
        let client = ApiClient {
            transport: HttpTransport::new(endpoint.authority, Some(endpoint.token)),
        };
        let mut outcome = None;
        // The catalog can reach out to providers, so ask only every tenth round and after writes.
        let mut round = 0u32;
        loop {
            let mut snapshot = fetch(&client, round.is_multiple_of(10));
            round = round.wrapping_add(1);
            snapshot.notice = outcome.take().or(snapshot.notice);
            if snapshots.send(snapshot).is_err() {
                return;
            }
            wake();
            match writes.recv_timeout(Duration::from_secs(3)) {
                Ok(write) => {
                    let (path, body) = write.request();
                    outcome = client.post(path, &body).err().map(|e| e.to_string());
                    round = 0;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_use_the_backend_request_shapes() {
        let (path, body) = Write::SetModel {
            provider: "p".into(),
            model: "m".into(),
        }
        .request();
        assert_eq!(path, "/api/model/set");
        assert_eq!(
            body,
            json!({"scope": "main", "provider": "p", "model": "m"})
        );
        assert_eq!(
            Write::Server { start: false }.request().1,
            json!({"action": "stop"})
        );
    }
}
