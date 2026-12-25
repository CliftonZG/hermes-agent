//! The prompt protocol: build a `prompt.submit` request and decode the streamed reply events.
//!
//! The Hermes gateway runs JSON-RPC over a WebSocket (`/api/ws`). Sending a chat message is a
//! `prompt.submit` call carrying `{session_id, submission_id, input}`; the assistant reply arrives
//! as a stream of `message.start` → `message.delta`* → `message.complete` events keyed by the same
//! session.
//!
//! This module is the **pure, socket-free** core: it builds the request JSON and decodes event
//! JSON into [`StreamEvent`]s a view can apply. The WebSocket transport that carries these bytes
//! is a thin adapter (needs a WS library) — kept separate so the protocol is fully unit-tested and
//! the transport can be slotted in without touching this logic. See `PromptTransport`.

use serde_json::{json, Value};

/// A JSON-RPC 2.0 request envelope, serialized to the wire.
#[derive(Debug, Clone, PartialEq)]
pub struct JsonRpcRequest {
    pub id: String,
    pub method: String,
    pub params: Value,
}

impl JsonRpcRequest {
    /// Serialize to a JSON-RPC 2.0 request string.
    #[must_use]
    pub fn to_wire(&self) -> String {
        json!({
            "jsonrpc": "2.0",
            "id": self.id,
            "method": self.method,
            "params": self.params,
        })
        .to_string()
    }
}

/// Build a `prompt.submit` request to send `text` to `session_id`. `submission_id` is the caller's
/// idempotency key (how a sender recognises its own admission); generate a fresh one per send.
#[must_use]
pub fn build_submit(session_id: &str, submission_id: &str, text: &str) -> JsonRpcRequest {
    JsonRpcRequest {
        id: submission_id.to_owned(),
        method: "prompt.submit".to_owned(),
        params: json!({
            "session_id": session_id,
            "submission_id": submission_id,
            "input": text,
        }),
    }
}

/// A decoded streamed reply event from the gateway, in the subset the transcript consumes.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// A new assistant message began for `session_id`.
    Start { session_id: String },
    /// A token/text chunk to append to the in-progress assistant message.
    Delta { session_id: String, text: String },
    /// The assistant message finished; `text` is the full final content when the server sends it.
    Complete {
        session_id: String,
        text: Option<String>,
    },
    /// An event this client does not model (method it does not recognise). Ignored by consumers.
    Other,
}

/// Decode one gateway event JSON object into a [`StreamEvent`].
///
/// Events look like `{"method":"message.delta","params":{"session_id":"..","text":".."}}`. A
/// payload missing the method, or carrying an unknown one, decodes to [`StreamEvent::Other`] so an
/// unexpected frame is skipped rather than crashing the stream.
#[must_use]
pub fn decode_event(raw: &str) -> StreamEvent {
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return StreamEvent::Other;
    };
    let method = value.get("method").and_then(Value::as_str).unwrap_or("");
    let params = value.get("params").cloned().unwrap_or(Value::Null);
    let session_id = params
        .get("session_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    match method {
        "message.start" => StreamEvent::Start { session_id },
        "message.delta" => StreamEvent::Delta {
            session_id,
            text: params
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
        },
        "message.complete" => StreamEvent::Complete {
            session_id,
            text: params
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_owned),
        },
        _ => StreamEvent::Other,
    }
}

/// The transport that carries prompt requests and yields reply events. Implemented by a WebSocket
/// adapter in a live app (needs a WS library); abstracted here so the protocol logic above is
/// testable with a fake and the socket is a swappable detail. Implemented by `api::ws`.
pub trait PromptTransport {
    /// Send a serialized JSON-RPC request. The live app enqueues sends through the transport's own
    /// channel (`WsPromptTransport::sender`) for cheap cloning into the submit handler, so this
    /// trait method is exercised by transport tests rather than the binary's hot path.
    #[allow(dead_code)]
    fn send(&self, wire: &str) -> Result<(), crate::api::client::ApiError>;
    /// Try to receive the next event line without blocking; `None` when nothing is queued.
    fn try_next_event(&self) -> Option<String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_submit_produces_a_valid_json_rpc_request() {
        let req = build_submit("sess-1", "sub-9", "hello");
        assert_eq!(req.method, "prompt.submit");
        assert_eq!(req.id, "sub-9");
        let wire: Value = serde_json::from_str(&req.to_wire()).unwrap();
        assert_eq!(wire["jsonrpc"], "2.0");
        assert_eq!(wire["id"], "sub-9");
        assert_eq!(wire["method"], "prompt.submit");
        assert_eq!(wire["params"]["session_id"], "sess-1");
        assert_eq!(wire["params"]["submission_id"], "sub-9");
        assert_eq!(wire["params"]["input"], "hello");
    }

    #[test]
    fn decode_start_delta_complete() {
        assert_eq!(
            decode_event(r#"{"method":"message.start","params":{"session_id":"s"}}"#),
            StreamEvent::Start {
                session_id: "s".into()
            }
        );
        assert_eq!(
            decode_event(r#"{"method":"message.delta","params":{"session_id":"s","text":"Par"}}"#),
            StreamEvent::Delta {
                session_id: "s".into(),
                text: "Par".into()
            }
        );
        assert_eq!(
            decode_event(
                r#"{"method":"message.complete","params":{"session_id":"s","text":"Paris"}}"#
            ),
            StreamEvent::Complete {
                session_id: "s".into(),
                text: Some("Paris".into())
            }
        );
    }

    #[test]
    fn complete_without_text_is_allowed() {
        assert_eq!(
            decode_event(r#"{"method":"message.complete","params":{"session_id":"s"}}"#),
            StreamEvent::Complete {
                session_id: "s".into(),
                text: None
            }
        );
    }

    #[test]
    fn unknown_or_malformed_events_decode_to_other() {
        assert_eq!(
            decode_event(r#"{"method":"heartbeat","params":{}}"#),
            StreamEvent::Other
        );
        assert_eq!(decode_event("not json"), StreamEvent::Other);
        assert_eq!(decode_event(r#"{"no_method":true}"#), StreamEvent::Other);
    }
}
