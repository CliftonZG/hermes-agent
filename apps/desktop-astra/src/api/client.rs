//! Backend API client: a transport-agnostic typed client over the Hermes REST surface.
//!
//! The client is split from its transport so the UI and tests depend on the typed methods
//! (`status()`, `local_models_status()`), not on any HTTP library. A real HTTP transport is
//! supplied when the app runs live; tests use [`FakeTransport`], which serves canned JSON with no
//! network. This mirrors the Electron app's `client.ts`, which also funnels every call through one
//! request function, but keeps the transport injectable for hermetic tests.
//!
//! Scope note: the gateway's JSON-RPC-over-WebSocket canonical/prompt protocol (chat streaming) is
//! a separate, later increment. This increment covers the request/response REST calls the shell
//! and status panes need.

#[cfg(test)]
use std::collections::HashMap;

use serde::de::DeserializeOwned;

use crate::api::model::{
    LocalModelsStatus, ModelOptionsResponse, SessionsResponse, StatusResponse,
};

/// An API transport error. Kept coarse on purpose — the UI distinguishes "couldn't reach the
/// backend" from "the backend answered with an error", which is all the panes need to decide
/// between a retry affordance and a surfaced message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// The request never produced a response (connection refused, timeout, DNS, socket closed).
    Transport(String),
    /// The backend answered with a non-success HTTP status.
    Status { code: u16, body: String },
    /// The response body did not match the expected shape.
    Decode(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Transport(m) => write!(f, "could not reach the Hermes backend: {m}"),
            ApiError::Status { code, body } => write!(f, "backend returned HTTP {code}: {body}"),
            ApiError::Decode(m) => write!(f, "unexpected response from the backend: {m}"),
        }
    }
}

impl std::error::Error for ApiError {}

/// Start/stop action for the managed local server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerAction {
    Start,
    Stop,
}

impl ServerAction {
    /// The wire value the backend expects.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ServerAction::Start => "start",
            ServerAction::Stop => "stop",
        }
    }
}

/// The common `{ "ok": bool }` mutation response.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct OkResponse {
    #[serde(default)]
    pub ok: bool,
}

/// A raw JSON response: HTTP status plus body text. The transport does no decoding; the client
/// decodes into typed models so the transport stays trivial to fake.
pub struct RawResponse {
    pub status: u16,
    pub body: String,
}

/// The transport seam. A real implementation performs an HTTP GET/POST; [`FakeTransport`] replays
/// canned responses. `get`/`post` return the raw response or a transport-level failure.
pub trait Transport {
    /// GET `path` (relative to the backend base URL).
    fn get(&self, path: &str) -> Result<RawResponse, ApiError>;
    /// POST `body` (already-serialized JSON) to `path`. Used by the first mutating endpoint
    /// (e.g. `/api/model/set`) in an upcoming increment; part of the transport contract now.
    #[allow(dead_code)]
    fn post(&self, path: &str, body: String) -> Result<RawResponse, ApiError>;
}

/// The typed API client. Thin: it builds paths, delegates to the transport, and decodes.
pub struct ApiClient<T: Transport> {
    transport: T,
}

impl<T: Transport> ApiClient<T> {
    /// Wrap a transport.
    #[must_use]
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    /// `GET /api/status` — backend liveness. Consumed by the status/update banner (upcoming);
    /// not part of the initial data load yet.
    #[allow(dead_code)]
    pub fn status(&self) -> Result<StatusResponse, ApiError> {
        self.get_json("/api/status")
    }

    /// Local-models runtime status for the Local Models pane.
    pub fn local_models_status(&self) -> Result<LocalModelsStatus, ApiError> {
        self.get_json("/api/local-models/status")
    }

    /// A page of conversation summaries for the chat sidebar (recency order, archived excluded).
    pub fn list_sessions(&self, limit: u32) -> Result<SessionsResponse, ApiError> {
        self.get_json(&format!("/api/sessions?limit={limit}&offset=0"))
    }

    /// The model picker catalog.
    pub fn model_options(&self) -> Result<ModelOptionsResponse, ApiError> {
        self.get_json("/api/model/options")
    }

    /// Start or stop the managed local server. `POST /api/local-models/server {action}`.
    pub fn set_local_server(&self, action: ServerAction) -> Result<OkResponse, ApiError> {
        self.post_json(
            "/api/local-models/server",
            &serde_json::json!({ "action": action.as_str() }),
        )
    }

    /// Install the local runtime. `POST /api/local-models/runtime/install`.
    pub fn install_local_runtime(&self) -> Result<OkResponse, ApiError> {
        self.post_json("/api/local-models/runtime/install", &serde_json::json!({}))
    }

    /// Switch the managed runtime's inference engine. `POST /api/local-models/engine {engine}` —
    /// the REST surface for the pluggable-engine registry (`engine` config field).
    pub fn set_local_engine(&self, engine: &str) -> Result<OkResponse, ApiError> {
        self.post_json(
            "/api/local-models/engine",
            &serde_json::json!({ "engine": engine }),
        )
    }

    /// POST `body` as JSON to `path` and decode the JSON response into `R`.
    fn post_json<R: DeserializeOwned>(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<R, ApiError> {
        let resp = self.transport.post(path, body.to_string())?;
        decode(resp)
    }

    /// GET `path` and decode the JSON body into `R`, mapping a non-2xx status to [`ApiError::Status`].
    fn get_json<R: DeserializeOwned>(&self, path: &str) -> Result<R, ApiError> {
        let resp = self.transport.get(path)?;
        decode(resp)
    }
}

/// Decode a [`RawResponse`] into `R`, turning non-2xx into [`ApiError::Status`] and a bad body
/// into [`ApiError::Decode`]. Shared by every typed method.
fn decode<R: DeserializeOwned>(resp: RawResponse) -> Result<R, ApiError> {
    if !(200..300).contains(&resp.status) {
        return Err(ApiError::Status {
            code: resp.status,
            body: resp.body,
        });
    }
    serde_json::from_str(&resp.body).map_err(|e| ApiError::Decode(e.to_string()))
}

/// A hermetic transport for tests: maps a path to a canned [`RawResponse`], or a transport error
/// for paths configured to fail. No network, fully deterministic.
#[cfg(test)]
#[derive(Default)]
pub struct FakeTransport {
    get_responses: HashMap<String, RawResponse>,
    post_responses: HashMap<String, RawResponse>,
    fail_paths: HashMap<String, String>,
    /// Records (path, body) of every POST, so tests can assert what was sent.
    posts: std::cell::RefCell<Vec<(String, String)>>,
}

#[cfg(test)]
impl FakeTransport {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Serve `body` with HTTP 200 for GET `path`.
    #[must_use]
    pub fn with_ok(mut self, path: &str, body: &str) -> Self {
        self.get_responses.insert(
            path.to_owned(),
            RawResponse {
                status: 200,
                body: body.to_owned(),
            },
        );
        self
    }

    /// Serve an arbitrary status/body for GET `path`.
    #[must_use]
    pub fn with_response(mut self, path: &str, status: u16, body: &str) -> Self {
        self.get_responses.insert(
            path.to_owned(),
            RawResponse {
                status,
                body: body.to_owned(),
            },
        );
        self
    }

    /// Make GET `path` fail at the transport layer (e.g. backend unreachable).
    #[must_use]
    pub fn with_transport_failure(mut self, path: &str, message: &str) -> Self {
        self.fail_paths.insert(path.to_owned(), message.to_owned());
        self
    }

    /// Serve `body` with HTTP 200 for POST `path`.
    #[must_use]
    pub fn with_post_ok(mut self, path: &str, body: &str) -> Self {
        self.post_responses.insert(
            path.to_owned(),
            RawResponse {
                status: 200,
                body: body.to_owned(),
            },
        );
        self
    }

    /// Every (path, body) POSTed so far, in order.
    #[must_use]
    pub fn posts(&self) -> Vec<(String, String)> {
        self.posts.borrow().clone()
    }
}

#[cfg(test)]
impl Transport for FakeTransport {
    fn get(&self, path: &str) -> Result<RawResponse, ApiError> {
        if let Some(msg) = self.fail_paths.get(path) {
            return Err(ApiError::Transport(msg.clone()));
        }
        match self.get_responses.get(path) {
            Some(r) => Ok(RawResponse {
                status: r.status,
                body: r.body.clone(),
            }),
            None => Err(ApiError::Transport(format!(
                "no fake response configured for {path}"
            ))),
        }
    }

    fn post(&self, path: &str, body: String) -> Result<RawResponse, ApiError> {
        self.posts.borrow_mut().push((path.to_owned(), body));
        if let Some(msg) = self.fail_paths.get(path) {
            return Err(ApiError::Transport(msg.clone()));
        }
        match self.post_responses.get(path) {
            Some(r) => Ok(RawResponse {
                status: r.status,
                body: r.body.clone(),
            }),
            None => Err(ApiError::Transport(format!(
                "no fake POST response configured for {path}"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS_JSON: &str = r#"{
        "active_sessions": 1, "version": "1.0.0", "release_date": "2026-01-01",
        "config_path": "/c", "config_version": 4, "latest_config_version": 4,
        "hermes_home": "/h", "gateway_running": true
    }"#;

    #[test]
    fn status_decodes_from_a_200() {
        let client = ApiClient::new(FakeTransport::new().with_ok("/api/status", STATUS_JSON));
        let status = client.status().expect("status should decode");
        assert_eq!(status.version, "1.0.0");
        assert!(status.gateway_running);
    }

    #[test]
    fn unreachable_backend_surfaces_a_transport_error() {
        let client = ApiClient::new(
            FakeTransport::new().with_transport_failure("/api/status", "connection refused"),
        );
        match client.status() {
            Err(ApiError::Transport(msg)) => assert!(msg.contains("connection refused")),
            other => panic!("expected a transport error, got {other:?}"),
        }
    }

    #[test]
    fn non_success_status_is_reported_with_code() {
        let client = ApiClient::new(FakeTransport::new().with_response(
            "/api/status",
            503,
            "backend starting",
        ));
        match client.status() {
            Err(ApiError::Status { code, body }) => {
                assert_eq!(code, 503);
                assert_eq!(body, "backend starting");
            }
            other => panic!("expected a status error, got {other:?}"),
        }
    }

    #[test]
    fn malformed_body_is_a_decode_error() {
        let client = ApiClient::new(FakeTransport::new().with_ok("/api/status", "not json"));
        assert!(matches!(client.status(), Err(ApiError::Decode(_))));
    }

    #[test]
    fn local_models_status_decodes() {
        let body = r#"{"enabled": true, "runtime_installed": true, "server_running": true}"#;
        let client = ApiClient::new(FakeTransport::new().with_ok("/api/local-models/status", body));
        let st = client
            .local_models_status()
            .expect("local models status should decode");
        assert_eq!(st.readiness_label(), "Running");
    }

    #[test]
    fn set_local_server_posts_the_action() {
        let client = ApiClient::new(
            FakeTransport::new().with_post_ok("/api/local-models/server", r#"{"ok":true}"#),
        );
        let resp = client
            .set_local_server(ServerAction::Stop)
            .expect("post ok");
        assert!(resp.ok);
    }

    #[test]
    fn set_local_engine_posts_the_engine_name() {
        let client = ApiClient::new(
            FakeTransport::new().with_post_ok("/api/local-models/engine", r#"{"ok":true}"#),
        );
        assert!(client.set_local_engine("uzu").expect("post ok").ok);
        // The request carried the engine name in its JSON body.
        let posts = client.transport.posts();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].0, "/api/local-models/engine");
        let body: serde_json::Value = serde_json::from_str(&posts[0].1).unwrap();
        assert_eq!(body["engine"], "uzu");
    }

    #[test]
    fn install_local_runtime_posts_to_the_install_endpoint() {
        let client = ApiClient::new(
            FakeTransport::new()
                .with_post_ok("/api/local-models/runtime/install", r#"{"ok":true}"#),
        );
        assert!(client.install_local_runtime().expect("post ok").ok);
    }

    #[test]
    fn a_failing_write_surfaces_an_error() {
        let client = ApiClient::new(
            FakeTransport::new().with_transport_failure("/api/local-models/server", "down"),
        );
        assert!(matches!(
            client.set_local_server(ServerAction::Start),
            Err(ApiError::Transport(_))
        ));
    }

    #[test]
    fn list_sessions_requests_the_right_path_and_decodes() {
        let body = r#"{"sessions":[{"id":"x","title":"Hi","message_count":1}]}"#;
        let client =
            ApiClient::new(FakeTransport::new().with_ok("/api/sessions?limit=25&offset=0", body));
        let page = client.list_sessions(25).expect("sessions should decode");
        assert_eq!(page.sessions.len(), 1);
        assert_eq!(page.sessions[0].display_title(), "Hi");
    }
}
