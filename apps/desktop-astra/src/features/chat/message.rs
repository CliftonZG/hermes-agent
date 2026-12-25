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

#[cfg(test)]
mod tests {
    use super::*;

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
