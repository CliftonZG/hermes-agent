//! The conversation transcript: a vertical, scrollable list of message bubbles.
//!
//! Ported from the Electron chat timeline. Each message is a role-styled bubble; the user aligns
//! trailing (right), everyone else leading (left). The list scrolls when its content exceeds the
//! viewport. Content height is estimated from message count so the `ScrollView` can size itself
//! (Astra's scroll view needs an explicit content extent).

use astra::prelude::*;

use crate::features::chat::message::ChatMessage;
use crate::theme::Palette;

/// Rough per-bubble height (header + one or two text lines + vertical gap), used to size the
/// scroll content. An overestimate is harmless — it only affects the scrollbar thumb.
const APPROX_BUBBLE_HEIGHT: f32 = 76.0;

/// Build the transcript for `messages` within a `viewport_w` x `viewport_h` region.
#[must_use]
pub fn transcript(
    messages: &[ChatMessage],
    viewport_w: f32,
    viewport_h: f32,
    palette: Palette,
) -> impl View {
    let content_h = (messages.len() as f32 * APPROX_BUBBLE_HEIGHT).max(viewport_h);
    let mut list = scroll_view(viewport_w, viewport_h, content_h).scroll_id("chat.transcript");

    if messages.is_empty() {
        list = list.push(
            text("No messages yet. Say something to get started.")
                .font_size(14.0)
                .foreground(palette.text_muted)
                .pad(16.0),
        );
    } else {
        let mut col = VStack::new(12.0);
        for message in messages {
            col = col.push(bubble(message, palette));
        }
        list = list.push(col.pad(16.0));
    }
    list
}

/// One message bubble: a small role header over the message text, tinted and aligned by role.
fn bubble(message: &ChatMessage, palette: Palette) -> impl View {
    let (bg, align) = if message.role.is_trailing() {
        (palette.selected_bg, MainJustify::End)
    } else {
        (palette.hover_bg, MainJustify::Start)
    };

    let body = VStack::new(4.0)
        .push(
            text(message.role.display_name())
                .font_size(11.0)
                .semibold()
                .foreground(palette.text_muted),
        )
        .push(
            text(&message.text)
                .font_size(14.0)
                .foreground(palette.text)
                .wrap(true),
        )
        .pad_xy(12.0, 8.0)
        .rounded(10.0)
        .background(bg)
        .max_size(480.0, f32::INFINITY)
        .a11y_label(role_a11y_label(message));

    // Wrap in a full-width row that pushes the bubble to the correct edge.
    HStack::new(0.0)
        .push(body)
        .fill_width()
        .justify_content(align)
}

/// Accessible label: "<role>: <text>" so a screen reader announces who spoke and what they said.
fn role_a11y_label(message: &ChatMessage) -> String {
    format!("{}: {}", message.role.display_name(), message.text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::chat::message::Role;
    use astra::testing::TestScene;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: 700.0,
            max_height: 500.0,
        })
    }

    fn sample() -> Vec<ChatMessage> {
        vec![
            ChatMessage::new(Role::User, "What is the capital of France?"),
            ChatMessage::new(Role::Assistant, "Paris."),
        ]
    }

    #[test]
    fn empty_transcript_shows_a_hint() {
        let mut s = scene();
        let frame = s.render(transcript(&[], 700.0, 500.0, Palette::dark()));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label.contains("No messages yet")),
            "empty transcript should prompt the user"
        );
    }

    #[test]
    fn renders_a_labeled_bubble_per_message() {
        let msgs = sample();
        let mut s = scene();
        let frame = s.render(transcript(&msgs, 700.0, 500.0, Palette::dark()));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == "You: What is the capital of France?"),
            "user message should be announced with its role"
        );
        assert!(
            frame.semantics.iter().any(|n| n.label == "Hermes: Paris."),
            "assistant message should be announced with its role"
        );
    }
}
