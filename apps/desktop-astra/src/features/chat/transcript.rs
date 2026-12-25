//! The scrolling list of messages.

use astra::prelude::*;

use super::Message;
use crate::app::TRANSCRIPT;
use crate::theme::Palette;

const CHAR_WIDTH: f32 = 7.6;
const LINE_HEIGHT: f32 = 20.0;

/// `(text width, height)` of a bubble, estimated generously so the scroll extent covers it.
fn bubble_size(text_value: &str, max_width: f32) -> (f32, f32) {
    let longest = text_value
        .lines()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0);
    let width = (longest as f32 * CHAR_WIDTH + 12.0).clamp(60.0, max_width);
    let per_line = (width / CHAR_WIDTH).max(1.0);
    let lines: f32 = text_value
        .split('\n')
        .map(|l| (l.chars().count() as f32 / per_line).ceil().max(1.0))
        .sum();
    (width, lines * LINE_HEIGHT + 40.0)
}

#[must_use]
pub fn transcript(messages: &[Message], width: f32, height: f32, palette: Palette) -> impl View {
    let max_text = (width - 90.0).clamp(160.0, 620.0);
    let mut column = VStack::new(10.0);
    let mut content = 24.0;
    if messages.is_empty() {
        column = column.push(
            text("No messages yet. Say something to get started.")
                .font_size(14.0)
                .foreground(palette.text_muted),
        );
    }
    for message in messages {
        let (text_width, bubble_height) = bubble_size(&message.text, max_text);
        content += bubble_height + 10.0;
        let (name, background, justify) = if message.user {
            ("You", palette.selected_bg, MainJustify::End)
        } else {
            ("Hermes", palette.hover_bg, MainJustify::Start)
        };
        let bubble = VStack::new(4.0)
            .push(
                text(name)
                    .font_size(11.0)
                    .semibold()
                    .foreground(palette.text_muted),
            )
            .push(
                text(message.text.clone())
                    .font_size(14.0)
                    .foreground(palette.text)
                    .wrap(true)
                    .width(text_width),
            )
            .pad_xy(12.0, 8.0)
            .rounded(10.0)
            .background(background)
            .a11y_label(format!("{name}: {}", message.text));
        column = column.push(
            HStack::new(0.0)
                .push(bubble)
                .width(width - 24.0)
                .justify_content(justify),
        );
    }
    scroll_view(width, height, content.max(height))
        .push(column.pad(12.0))
        .scroll_id(TRANSCRIPT)
}
