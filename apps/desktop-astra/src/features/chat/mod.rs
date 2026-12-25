//! Chat area — the core conversation screen: transcript above, composer below.
//!
//! Ported from the Electron chat surface. [`conversation_view`] is the live view (messages +
//! composer, wired to app state); [`view`] is the stateless entry the shell dispatcher uses before
//! the app binds a session. The heading is kept for continuity with the other areas and so area
//! tests can assert the Chat area is mounted.

pub mod composer;
pub mod message;
pub mod session_list;
pub mod transcript;

use astra::prelude::*;

use crate::api::model::SessionSummary;
use crate::features::area_heading;
use crate::features::chat::composer::composer;
use crate::features::chat::message::ChatMessage;
use crate::features::chat::session_list::{session_list, SESSION_LIST_WIDTH};
use crate::features::chat::transcript::transcript;
use crate::theme::Palette;

pub const AREA_LABEL: &str = "Chat";

/// Vertical space the composer occupies, subtracted from the transcript viewport.
const COMPOSER_HEIGHT: f32 = 96.0;
/// Space the area heading occupies.
const HEADING_HEIGHT: f32 = 56.0;

/// Stateless entry for the shell dispatcher: the heading plus an empty transcript. The live app
/// uses [`conversation_view`] with real messages.
#[must_use]
pub fn view(palette: Palette) -> impl View {
    VStack::new(12.0)
        .push(area_heading(
            AREA_LABEL,
            "Conversations with your agent.",
            palette,
        ))
        .push(transcript(&[], 600.0, 360.0, palette))
        .fill_max_size()
}

/// The live chat view: a session sidebar on the left, the active conversation (transcript +
/// composer) on the right. `on_submit` sends a message; `on_select_session` opens a conversation.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn conversation_view(
    sessions: &[SessionSummary],
    active_session: Option<&str>,
    messages: &[ChatMessage],
    width: f32,
    height: f32,
    palette: Palette,
    on_submit: impl Fn(String) + 'static,
    on_select_session: impl Fn(String) + 'static,
) -> impl View {
    let convo_w = (width - SESSION_LIST_WIDTH).max(320.0);
    let transcript_h = (height - COMPOSER_HEIGHT - HEADING_HEIGHT).max(120.0);

    let conversation = VStack::new(12.0)
        .push(area_heading(
            AREA_LABEL,
            "Conversations with your agent.",
            palette,
        ))
        .push(transcript(messages, convo_w, transcript_h, palette))
        .push(composer(convo_w, palette, on_submit))
        .fill_height();

    HStack::new(0.0)
        .push(session_list(
            sessions,
            active_session,
            height,
            palette,
            on_select_session,
        ))
        .push(conversation)
        .fill_max_size()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::chat::message::Role;
    use astra::testing::TestScene;

    #[test]
    fn chat_shows_sessions_messages_and_a_composer() {
        let sessions = vec![SessionSummary {
            id: "a".into(),
            title: Some("Deploy plan".into()),
            preview: None,
            message_count: 2,
            pinned: false,
            unread: false,
            last_active: 1,
        }];
        let msgs = vec![
            ChatMessage::new(Role::User, "Hello"),
            ChatMessage::new(Role::Assistant, "Hi there"),
        ];
        let mut s = TestScene::new(Constraints {
            max_width: 1000.0,
            max_height: 600.0,
        });
        let frame = s.render(conversation_view(
            &sessions,
            Some("a"),
            &msgs,
            1000.0,
            600.0,
            Palette::dark(),
            |_| {},
            |_| {},
        ));
        // Session sidebar, transcript, and composer all present.
        assert!(frame.semantics.iter().any(|n| n.label == "Deploy plan"));
        assert!(frame.semantics.iter().any(|n| n.label == "You: Hello"));
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label == "Hermes: Hi there"));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == "Message composer"),
            "the composer input should be present"
        );
    }
}
