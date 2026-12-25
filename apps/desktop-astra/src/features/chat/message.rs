//! Chat message model, ported from the `SessionMessage` shape in the TS types.
//!
//! Only the fields the transcript renders are modeled: role, text, and an optional timestamp.
//! Tool calls, reactions, and lineage flags are deferred to later chat increments.

use serde::{Deserialize, Serialize};

/// Who authored a message. Mirrors the backend's `role` union.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    System,
    Tool,
}

impl Role {
    /// Short display name for the bubble header.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Role::User => "You",
            Role::Assistant => "Hermes",
            Role::System => "System",
            Role::Tool => "Tool",
        }
    }

    /// Whether this role's bubbles align to the trailing (right) edge. The user speaks on the
    /// right; everyone else on the left, matching the Electron transcript.
    #[must_use]
    pub const fn is_trailing(self) -> bool {
        matches!(self, Role::User)
    }
}

/// One rendered chat message.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ChatMessage {
    pub role: Role,
    #[serde(default)]
    pub text: String,
    /// Unix epoch milliseconds, when the backend supplied one.
    #[serde(default)]
    pub timestamp: Option<i64>,
}

impl ChatMessage {
    /// A message with just a role and text (no timestamp).
    #[must_use]
    pub fn new(role: Role, text: impl Into<String>) -> Self {
        Self {
            role,
            text: text.into(),
            timestamp: None,
        }
    }
}

/// Apply a streamed reply event to a transcript `messages`, for the conversation `session_id`.
///
/// - `Start`: begin a new, empty assistant message.
/// - `Delta`: append text to the in-progress assistant message (starting one if none is open).
/// - `Complete`: replace the in-progress message's text with the final content when the server
///   sends it; otherwise leave the accumulated deltas as-is.
///
/// Events for a different session are ignored. Returns whether the transcript changed.
///
/// Consumed by the chat loop once the WebSocket prompt transport lands (next increment); fully
/// unit-tested meanwhile.
#[allow(dead_code)]
pub fn apply_stream_event(
    messages: &mut Vec<ChatMessage>,
    active_session: &str,
    event: &crate::api::prompt::StreamEvent,
) -> bool {
    use crate::api::prompt::StreamEvent;

    let for_session = |sid: &str| sid == active_session;
    match event {
        StreamEvent::Start { session_id } if for_session(session_id) => {
            messages.push(ChatMessage::new(Role::Assistant, ""));
            true
        }
        StreamEvent::Delta { session_id, text } if for_session(session_id) => {
            match messages.last_mut() {
                Some(m) if m.role == Role::Assistant => m.text.push_str(text),
                _ => messages.push(ChatMessage::new(Role::Assistant, text.clone())),
            }
            true
        }
        StreamEvent::Complete { session_id, text } if for_session(session_id) => {
            if let Some(final_text) = text {
                match messages.last_mut() {
                    Some(m) if m.role == Role::Assistant => m.text = final_text.clone(),
                    _ => messages.push(ChatMessage::new(Role::Assistant, final_text.clone())),
                }
                return true;
            }
            false
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::prompt::StreamEvent;

    #[test]
    fn stream_events_build_up_an_assistant_reply() {
        let mut msgs = vec![ChatMessage::new(Role::User, "capital of France?")];
        assert!(apply_stream_event(
            &mut msgs,
            "s",
            &StreamEvent::Start {
                session_id: "s".into()
            }
        ));
        assert!(apply_stream_event(
            &mut msgs,
            "s",
            &StreamEvent::Delta {
                session_id: "s".into(),
                text: "Par".into()
            }
        ));
        assert!(apply_stream_event(
            &mut msgs,
            "s",
            &StreamEvent::Delta {
                session_id: "s".into(),
                text: "is".into()
            }
        ));
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[1].role, Role::Assistant);
        assert_eq!(msgs[1].text, "Paris");
    }

    #[test]
    fn complete_with_text_replaces_accumulated_deltas() {
        let mut msgs = vec![ChatMessage::new(Role::Assistant, "partial")];
        assert!(apply_stream_event(
            &mut msgs,
            "s",
            &StreamEvent::Complete {
                session_id: "s".into(),
                text: Some("final answer".into())
            }
        ));
        assert_eq!(msgs[0].text, "final answer");
    }

    #[test]
    fn events_for_another_session_are_ignored() {
        let mut msgs = vec![ChatMessage::new(Role::User, "hi")];
        assert!(!apply_stream_event(
            &mut msgs,
            "active",
            &StreamEvent::Delta {
                session_id: "other".into(),
                text: "x".into()
            }
        ));
        assert_eq!(msgs.len(), 1);
    }

    #[test]
    fn roles_deserialize_from_backend_lowercase() {
        let m: ChatMessage =
            serde_json::from_str(r#"{"role":"assistant","text":"hi","timestamp":1700000000000}"#)
                .expect("assistant message parses");
        assert_eq!(m.role, Role::Assistant);
        assert_eq!(m.text, "hi");
        assert_eq!(m.timestamp, Some(1_700_000_000_000));
    }

    #[test]
    fn only_the_user_is_trailing() {
        assert!(Role::User.is_trailing());
        for r in [Role::Assistant, Role::System, Role::Tool] {
            assert!(!r.is_trailing(), "{r:?} should align leading");
        }
    }

    #[test]
    fn missing_text_and_timestamp_default() {
        let m: ChatMessage = serde_json::from_str(r#"{"role":"user"}"#).expect("parses");
        assert_eq!(m.text, "");
        assert_eq!(m.timestamp, None);
    }
}
