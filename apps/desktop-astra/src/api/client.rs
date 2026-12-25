//! Typed REST calls over a [`Transport`].

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::api::model::{
    GatewayConnections, JobsResponse, LocalModelsStatus, ModelCatalog, SessionsResponse,
    SidebarSessions,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    Transport(String),
    Status { code: u16, body: String },
    Decode(String),
}

impl ApiError {
    /// A short message for the UI. A refused connection means the backend isn't up, so say that
    /// in plain terms instead of a raw socket error.
    #[must_use]
    pub fn friendly(&self) -> String {
        match self {
            ApiError::Transport(m)
                if m.contains("Connection refused") || m.contains("os error 61") =>
            {
                "the Hermes backend isn't running. It may still be starting — try again in a \
                 moment."
                    .to_owned()
            }
            other => other.to_string(),
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Transport(m) => write!(f, "could not reach the backend: {m}"),
            ApiError::Status { code, body } => {
                // FastAPI errors are `{"detail": "..."}`.
                let detail = serde_json::from_str::<Value>(body)
                    .ok()
                    .and_then(|v| v.get("detail")?.as_str().map(str::to_owned));
                write!(f, "{} (HTTP {code})", detail.as_deref().unwrap_or(body))
            }
            ApiError::Decode(m) => write!(f, "unexpected response: {m}"),
        }
    }
}

pub struct RawResponse {
    pub status: u16,
    pub body: String,
}

pub trait Transport {
    fn get(&self, path: &str) -> Result<RawResponse, ApiError>;
    fn post(&self, path: &str, body: String) -> Result<RawResponse, ApiError>;
    fn patch(&self, path: &str, body: String) -> Result<RawResponse, ApiError>;
    fn delete(&self, path: &str) -> Result<RawResponse, ApiError>;
}

/// The HTTP method a [`Write`](crate::api::rest::Write) uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Post,
    Patch,
    Delete,
}

pub struct ApiClient<T: Transport> {
    pub transport: T,
}

impl<T: Transport> ApiClient<T> {
    pub fn sessions(&self) -> Result<SessionsResponse, ApiError> {
        self.get("/api/sessions?limit=50&offset=0&min_messages=1")
    }

    pub fn model_catalog(&self) -> Result<ModelCatalog, ApiError> {
        self.get("/api/model/options")
    }

    pub fn local_status(&self) -> Result<LocalModelsStatus, ApiError> {
        self.get("/api/local-models/status")
    }

    pub fn local_jobs(&self) -> Result<JobsResponse, ApiError> {
        self.get("/api/local-models/jobs")
    }

    /// The stored gateway connections (devices).
    pub fn connections(&self) -> Result<GatewayConnections, ApiError> {
        self.get("/api/gateway-connections")
    }

    /// The sidebar sessions grouped by agent/profile (every profile).
    pub fn sidebar_sessions(&self) -> Result<SidebarSessions, ApiError> {
        self.get("/api/profiles/sessions/sidebar?recents_profile=all")
    }

    /// Send `body` to `path` with `method` and return the reply; an `{"ok": false}` body with a
    /// reason becomes an error, like [`Self::post`].
    pub fn send(&self, method: Method, path: &str, body: &Value) -> Result<Value, ApiError> {
        let raw = match method {
            Method::Post => self.transport.post(path, body.to_string())?,
            Method::Patch => self.transport.patch(path, body.to_string())?,
            Method::Delete => self.transport.delete(path)?,
        };
        let reply: Value = decode(raw)?;
        if reply.get("ok") == Some(&json!(false)) {
            let why = reply.get("confirm_message").and_then(Value::as_str);
            return Err(ApiError::Decode(
                why.unwrap_or("the backend refused").to_owned(),
            ));
        }
        Ok(reply)
    }

    fn get<R: DeserializeOwned>(&self, path: &str) -> Result<R, ApiError> {
        decode(self.transport.get(path)?)
    }
}

fn decode<R: DeserializeOwned>(resp: RawResponse) -> Result<R, ApiError> {
    if !(200..300).contains(&resp.status) {
        return Err(ApiError::Status {
            code: resp.status,
            body: resp.body,
        });
    }
    serde_json::from_str(&resp.body).map_err(|e| ApiError::Decode(e.to_string()))
}
