//! Chat area — the core conversation screen: transcript above, composer below.
//!
//! Ported from the Electron chat surface. [`conversation_view`] is the live view (messages +
//! composer, wired to app state); [`view`] is the stateless entry the shell dispatcher uses before
//! the app binds a session. The heading is kept for continuity with the other areas and so area
//! tests can assert the Chat area is mounted.

pub mod composer;
pub mod message;
pub mod transcript;

use astra::prelude::*;

use crate::features::area_heading;
use crate::features::chat::composer::composer;
use crate::features::chat::message::ChatMessage;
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

/// The live conversation view sized to `(width, height)`: a scrolling transcript of `messages`
/// above a composer. `on_send` fires when Send is clicked (the app reads the composer field).
#[must_use]
pub fn conversation_view(
    messages: &[ChatMessage],
    width: f32,
    height: f32,
    palette: Palette,
    on_submit: impl Fn(String) + 'static,
) -> impl View {
    let transcript_h = (height - COMPOSER_HEIGHT - HEADING_HEIGHT).max(120.0);
    VStack::new(12.0)
        .push(area_heading(
            AREA_LABEL,
            "Conversations with your agent.",
            palette,
        ))
        .push(transcript(messages, width, transcript_h, palette))
        .push(composer(width, palette, on_submit))
        .fill_max_size()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::chat::message::Role;
    use astra::testing::TestScene;

    #[test]
    fn conversation_shows_messages_and_a_composer() {
        let msgs = vec![
            ChatMessage::new(Role::User, "Hello"),
            ChatMessage::new(Role::Assistant, "Hi there"),
        ];
        let mut s = TestScene::new(Constraints {
            max_width: 700.0,
            max_height: 600.0,
        });
        let frame = s.render(conversation_view(
            &msgs,
            700.0,
            600.0,
            Palette::dark(),
            |_| {},
        ));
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
