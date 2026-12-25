//! The thread that keeps the panes current and performs their writes.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use serde_json::{json, Value};

use crate::api::backend::Endpoint;
use crate::api::client::{ApiClient, ApiError, Method, Transport};
use crate::api::http::HttpTransport;
use crate::api::model::{
    GatewayConnections, Job, LocalModelsStatus, ModelCatalog, SessionSummary, SidebarSessions,
};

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
    /// Delete a conversation.
    DeleteSession(String),
    /// Rename a conversation.
    RenameSession {
        id: String,
        title: String,
    },
    /// Pin or unpin a conversation in the list.
    PinSession {
        id: String,
        pinned: bool,
    },
}

impl Write {
    /// What this action is, for a success or failure message ("Couldn't {verb}: …").
    fn verb(&self) -> &'static str {
        match self {
            Write::SetModel { .. } => "set the model",
            Write::Server { start: true } => "start the local server",
            Write::Server { start: false } => "stop the local server",
            Write::InstallRuntime => "install the runtime",
            Write::InstallEngine(_) => "install the engine",
            Write::Quickstart => "set up a local model",
            Write::Activate(_) => "activate the model",
            Write::SetEngine { .. } => "switch the engine",
            Write::DeleteSession(_) => "delete the chat",
            Write::RenameSession { .. } => "rename the chat",
            Write::PinSession { pinned: true, .. } => "pin the chat",
            Write::PinSession { pinned: false, .. } => "unpin the chat",
        }
    }

    /// Turn the POST result for this action into a user notice: a confirmation on success, a
    /// labeled, friendly message on any failure.
    fn outcome(&self, result: Result<Value, ApiError>) -> Notice {
        match result {
            Ok(_) => Notice::ok(format!("Done: {}.", self.verb())),
            Err(e) => Notice::fail(format!("Couldn't {}: {}", self.verb(), e.friendly())),
        }
    }

    fn request(&self) -> (Method, String, Value) {
        let post = |path: &str, body: Value| (Method::Post, path.to_owned(), body);
        match self {
            Write::SetModel { provider, model } => post(
                "/api/model/set",
                json!({"scope": "main", "provider": provider, "model": model}),
            ),
            Write::Server { start } => post(
                "/api/local-models/server",
                json!({"action": if *start { "start" } else { "stop" }}),
            ),
            Write::InstallRuntime => post("/api/local-models/runtime/install", json!({})),
            Write::InstallEngine(engine) => post(
                "/api/local-models/engine/install",
                json!({"engine": engine}),
            ),
            Write::Quickstart => post("/api/local-models/quickstart", json!({})),
            Write::Activate(id) => post("/api/local-models/activate", json!({"model_id": id})),
            Write::SetEngine {
                engine,
                model,
                start,
            } => post(
                "/api/local-models/engine",
                json!({"engine": engine, "model": model, "start": start}),
            ),
            Write::DeleteSession(id) => (Method::Delete, format!("/api/sessions/{id}"), json!({})),
            Write::RenameSession { id, title } => (
                Method::Patch,
                format!("/api/sessions/{id}"),
                json!({"title": title}),
            ),
            Write::PinSession { id, pinned } => (
                Method::Patch,
                format!("/api/sessions/{id}"),
                json!({"pinned": pinned}),
            ),
        }
    }
}

/// A message to show the user: the outcome of an action, or why a read failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    /// True for a success confirmation, false for a failure.
    pub ok: bool,
}

impl Notice {
    fn ok(text: String) -> Self {
        Self { text, ok: true }
    }
    fn fail(text: String) -> Self {
        Self { text, ok: false }
    }
}

/// One refresh. A `None` domain failed this round and keeps its previous value.
#[derive(Debug, Default)]
pub struct Snapshot {
    pub sessions: Option<Vec<SessionSummary>>,
    pub catalog: Option<ModelCatalog>,
    pub local: Option<LocalModelsStatus>,
    pub jobs: Option<Vec<Job>>,
    /// The stored gateway connections (devices).
    pub connections: Option<GatewayConnections>,
    /// The sessions grouped by agent/profile for the sidebar tree.
    pub sidebar: Option<SidebarSessions>,
    /// The outcome of a write, or why a read failed.
    pub notice: Option<Notice>,
}

fn read<R>(result: Result<R, ApiError>, notice: &mut Option<Notice>) -> Option<R> {
    result
        .map_err(|e| *notice = Some(Notice::fail(e.friendly())))
        .ok()
}

pub fn fetch<T: Transport>(client: &ApiClient<T>, with_catalog: bool) -> Snapshot {
    let mut notice = None;
    // The session store answers 503 until the first chat starts the gateway; not worth a warning.
    let sessions = client.sessions().ok().map(|p| p.sessions);
    // Like `sessions`, the connection and sidebar stores answer 503 until the gateway is up — a
    // failure keeps the previous value silently rather than a notice on every poll.
    let connections = client.connections().ok();
    let sidebar = client.sidebar_sessions().ok();
    Snapshot {
        sessions,
        catalog: with_catalog
            .then(|| read(client.model_catalog(), &mut notice))
            .flatten(),
        local: read(client.local_status(), &mut notice),
        jobs: read(client.local_jobs(), &mut notice).map(|j| j.jobs),
        connections,
        sidebar,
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
        let Ok(mut current) = endpoint.recv() else {
            return;
        };
        let mut client = ApiClient {
            transport: HttpTransport::new(current.authority.clone(), Some(current.token.clone())),
        };
        let mut outcome = None;
        // The catalog can reach out to providers, so ask only every tenth round and after writes.
        let mut round = 0u32;
        loop {
            // A relaunched backend (new port and token) publishes a fresh endpoint; adopt it so
            // reads and writes go to the live server, not the dead port.
            while let Ok(next) = endpoint.try_recv() {
                if next != current {
                    current = next;
                    client = ApiClient {
                        transport: HttpTransport::new(
                            current.authority.clone(),
                            Some(current.token.clone()),
                        ),
                    };
                    round = 0;
                }
            }
            let mut snapshot = fetch(&client, round.is_multiple_of(10));
            round = round.wrapping_add(1);
            snapshot.notice = outcome.take().or(snapshot.notice);
            if snapshots.send(snapshot).is_err() {
                return;
            }
            wake();
            match writes.recv_timeout(Duration::from_secs(3)) {
                Ok(write) => {
                    let (method, path, body) = write.request();
                    // `send` fails on a transport error, a non-2xx status, or an `ok:false`
                    // refusal — label whichever it is with the action.
                    outcome = Some(write.outcome(client.send(method, &path, &body)));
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
        let (method, path, body) = Write::SetModel {
            provider: "p".into(),
            model: "m".into(),
        }
        .request();
        assert_eq!(method, Method::Post);
        assert_eq!(path, "/api/model/set");
        assert_eq!(
            body,
            json!({"scope": "main", "provider": "p", "model": "m"})
        );
        assert_eq!(
            Write::Server { start: false }.request().2,
            json!({"action": "stop"})
        );
        let (method, path, _) = Write::DeleteSession("abc".into()).request();
        assert_eq!(
            (method, path.as_str()),
            (Method::Delete, "/api/sessions/abc")
        );
        let (method, path, body) = Write::RenameSession {
            id: "abc".into(),
            title: "New name".into(),
        }
        .request();
        assert_eq!(
            (method, path.as_str()),
            (Method::Patch, "/api/sessions/abc")
        );
        assert_eq!(body, json!({"title": "New name"}));
    }

    #[test]
    fn a_failed_write_names_the_action_and_a_refused_backend_reads_plainly() {
        let refused = ApiError::Transport("connect 127.0.0.1:51918: Connection refused".into());
        let notice = Write::Server { start: true }.outcome(Err(refused));
        assert!(!notice.ok);
        assert!(
            notice.text.starts_with("Couldn't start the local server:"),
            "{}",
            notice.text
        );
        assert!(
            notice.text.contains("backend isn't running"),
            "{}",
            notice.text
        );

        let declined = Write::SetEngine {
            engine: "uzu".into(),
            model: None,
            start: true,
        }
        .outcome(Err(ApiError::Status {
            code: 409,
            body: r#"{"detail":"the mirai uzu engine isn't installed"}"#.into(),
        }));
        assert!(!declined.ok);
        assert!(
            declined.text.contains("switch the engine"),
            "{}",
            declined.text
        );
        assert!(
            declined.text.contains("isn't installed"),
            "{}",
            declined.text
        );

        let ok = Write::Quickstart.outcome(Ok(json!({"ok": true})));
        assert!(
            ok.ok && ok.text.contains("set up a local model"),
            "{}",
            ok.text
        );
    }
}
