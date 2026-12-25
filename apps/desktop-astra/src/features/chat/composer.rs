//! The message input: Enter or Send submits, Stop interrupts a running reply.

use astra::prelude::*;
use astra::widgets::{current_field_value, request_set_field_value};

use crate::app::AppState;
use crate::theme::Palette;

pub const FIELD: &str = "chat.composer";

fn submit(state: AppState, value: &str) {
    state.send(value);
    request_set_field_value(FIELD, "");
}

#[must_use]
pub fn composer(width: f32, busy: bool, palette: Palette, state: AppState) -> impl View {
    let input = text_field(if busy {
        "Hermes is replying… press Stop to interrupt"
    } else {
        "Message Hermes…"
    })
    .field_id(FIELD)
    .width(width - 112.0)
    .height(44.0)
    .foreground(palette.text)
    .background(palette.window_bg)
    .rounded(12.0)
    .a11y_label("Message composer")
    .on_text_submit(move |value| submit(state, &value));
    let action = if busy {
        button("Stop")
            .style(ButtonStyle::Destructive)
            .a11y_label("Stop")
            .on_click(move || state.stop_reply())
    } else {
        button("Send")
            .style(ButtonStyle::Primary)
            .a11y_label("Send")
            .on_click(move || submit(state, &current_field_value(FIELD).unwrap_or_default()))
    };
    VStack::new(6.0)
        .push(
            HStack::new(10.0)
                .push(input)
                .push(action.width(92.0))
                .align_items(CrossAlign::Center),
        )
        .push(
            text("Enter sends · ⌘N starts a new chat")
                .font_size(11.0)
                .foreground(palette.text_muted),
        )
}
