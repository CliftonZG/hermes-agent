//! The scrolling conversation: message bubbles with basic Markdown, a typing indicator while the
//! agent works, and a welcome screen with starter prompts when the chat is empty.
//!
//! Bubbles size to their text: wrapped text measures its own lines inside a `max_size`, and the
//! scroll view measures its content from layout, so nothing here estimates text height.

use astra::prelude::*;
use astra::widgets::ViewNode;

use super::markdown::{parse, Block};
use super::{ChatState, Message};
use crate::app::{AppState, TRANSCRIPT};
use crate::shell::nav::Destination;
use crate::theme::Palette;
use crate::ui::{action_button, tint};

/// Starter prompts on the empty screen. Clicking one sends it.
pub const SUGGESTIONS: [&str; 3] = [
    "What can you help me with?",
    "Summarize the files in my current project",
    "Write a shell one-liner to find large files",
];

fn block_view(block: &Block, width: f32, palette: Palette) -> ViewNode {
    let mut next = 0;
    let body = |value: &str| {
        text(value.to_owned())
            .font_size(14.0)
            .line_height(1.5)
            .foreground(palette.text)
            .wrap(true)
            .max_size(width, 100_000.0)
    };
    match block {
        Block::Paragraph(value) => body(value).into_node(&mut next),
        Block::Heading(value) => text(value.clone())
            .font_size(16.0)
            .semibold()
            .foreground(palette.text)
            .wrap(true)
            .max_size(width, 100_000.0)
            .into_node(&mut next),
        Block::Item { marker, text: item } => HStack::new(8.0)
            .push(
                text(marker.clone())
                    .font_size(14.0)
                    .line_height(1.5)
                    .foreground(palette.text_muted),
            )
            .push(body(item).max_size(width - 24.0, 100_000.0))
            .into_node(&mut next),
        Block::Quote(value) => HStack::new(10.0)
            .push(
                box_view()
                    .width(3.0)
                    .height(20.0)
                    .background(palette.border),
            )
            .push(
                text(value.clone())
                    .font_size(14.0)
                    .line_height(1.5)
                    .foreground(palette.text_muted)
                    .wrap(true)
                    .max_size(width - 16.0, 100_000.0),
            )
            .into_node(&mut next),
        Block::Code { language, code } => {
            let mut column = VStack::new(6.0);
            if !language.is_empty() {
                column = column.push(
                    text(language.clone())
                        .font_size(11.0)
                        .foreground(palette.text_muted),
                );
            }
            column
                .push(
                    text(if code.is_empty() {
                        " ".into()
                    } else {
                        code.clone()
                    })
                    .font_size(12.5)
                    .mono()
                    .line_height(1.45)
                    .foreground(palette.text)
                    .wrap(true)
                    .max_size(width - 24.0, 100_000.0),
                )
                .pad(12.0)
                .rounded(8.0)
                .background(palette.window_bg)
                .border(1.0, palette.border)
                .into_node(&mut next)
        }
    }
}

fn bubble(message: &Message, width: f32, palette: Palette) -> impl View {
    let text_width = (width * 0.78).clamp(220.0, 720.0);
    let row = |bubble: ViewNode, justify: MainJustify| {
        HStack::new(0.0)
            .push(bubble)
            .width(width)
            .justify_content(justify)
    };
    let mut next = 0;
    if message.user {
        // Padding lives on a container: on the text node itself it narrows the wrap width
        // the measure uses, which wraps (and sizes) a line the painter draws unwrapped.
        let bubble = container(
            text(message.text.clone())
                .font_size(14.0)
                .line_height(1.5)
                .foreground(palette.text)
                .wrap(true)
                .max_size(text_width, 100_000.0),
        )
        .pad_xy(14.0, 10.0)
        .rounded(14.0)
        .background(tint(palette.accent, 0.22))
        .a11y_label(format!("You: {}", message.text));
        return row(bubble.into_node(&mut next), MainJustify::End);
    }
    let mut column = VStack::new(10.0);
    for block in parse(&message.text) {
        column = column.push(block_view(&block, text_width, palette));
    }
    let bubble = VStack::new(6.0)
        .push(
            text("Hermes")
                .font_size(11.0)
                .semibold()
                .foreground(palette.accent),
        )
        .push(column)
        .pad_xy(14.0, 10.0)
        .rounded(14.0)
        .background(palette.hover_bg)
        .a11y_label(format!("Hermes: {}", message.text));
    row(bubble.into_node(&mut next), MainJustify::Start)
}

fn typing(activity: &str, palette: Palette) -> impl View {
    let label = if activity.is_empty() {
        "Hermes is thinking…".to_owned()
    } else {
        activity.to_owned()
    };
    HStack::new(10.0)
        .push(
            HStack::new(4.0)
                .push(dot(6.0).background(palette.accent))
                .push(dot(6.0).background(tint(palette.accent, 0.7)))
                .push(dot(6.0).background(tint(palette.accent, 0.4)))
                .align_items(CrossAlign::Center),
        )
        .push(
            text(label.clone())
                .font_size(13.0)
                .foreground(palette.text_muted),
        )
        .align_items(CrossAlign::Center)
        .pad_xy(14.0, 10.0)
        .rounded(14.0)
        .background(palette.hover_bg)
        .a11y_label(label)
}

fn welcome(state: AppState, model_ready: bool, width: f32, palette: Palette) -> impl View {
    let mut column = VStack::new(14.0).push(
        text("What can Hermes do for you?")
            .font_size(22.0)
            .semibold()
            .foreground(palette.text),
    );
    if model_ready {
        column = column.push(
            text("Ask anything, or start from one of these.")
                .font_size(14.0)
                .foreground(palette.text_muted),
        );
        let mut chips = VStack::new(8.0);
        for prompt in SUGGESTIONS {
            chips = chips.push(
                text(prompt)
                    .font_size(13.0)
                    .foreground(palette.text)
                    .pad_xy(14.0, 9.0)
                    .rounded(999.0)
                    .background(palette.hover_bg)
                    .border(1.0, palette.border)
                    .role(SemanticsRoleTag::Button)
                    .a11y_label(prompt)
                    .on_click(move || state.send(prompt)),
            );
        }
        column = column.push(chips.align_items(CrossAlign::Center));
    } else {
        column = column
            .push(
                text("No model is set up yet. Run one on this Mac, or pick a provider.")
                    .font_size(14.0)
                    .foreground(palette.text_muted)
                    .wrap(true)
                    .max_size(width - 80.0, 1_000.0),
            )
            .push(
                HStack::new(10.0)
                    .push(action_button("Set up a local model", true, move || {
                        state.destination.set(Destination::LocalModels);
                    }))
                    .push(action_button("Choose a provider", false, move || {
                        state.destination.set(Destination::Models);
                    })),
            );
    }
    column
        .align_items(CrossAlign::Center)
        .width(width)
        .pad_xy(0.0, 64.0)
}

#[must_use]
pub fn transcript(
    chat: &ChatState,
    state: AppState,
    model_ready: bool,
    width: f32,
    height: f32,
    palette: Palette,
) -> impl View {
    let inner = width - 32.0;
    let mut column = VStack::new(14.0);
    if chat.messages.is_empty() && !chat.busy {
        column = column.push(welcome(state, model_ready, inner, palette));
    }
    for message in &chat.messages {
        column = column.push(bubble(message, inner, palette));
    }
    let waiting = chat.busy
        && chat
            .messages
            .last()
            .is_none_or(|m| m.user || m.text.is_empty());
    if waiting || (chat.busy && !chat.activity.is_empty()) {
        column = column.push(
            HStack::new(0.0)
                .push(typing(&chat.activity, palette))
                .width(inner),
        );
    }
    // The scroll view measures its content; the declared extent is only a floor.
    scroll_view(width, height, height)
        .push(column.pad(16.0))
        .scroll_id(TRANSCRIPT)
}
