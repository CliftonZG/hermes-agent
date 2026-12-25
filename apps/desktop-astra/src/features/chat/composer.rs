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
    let input = text_field("Message Hermes…")
        .field_id(FIELD)
        .width(width - 100.0)
        .height(40.0)
        .foreground(palette.text)
        .background(palette.window_bg)
        .rounded(10.0)
        .a11y_label("Message composer")
        .on_text_submit(move |value| submit(state, &value));
    let label = if busy { "Stop" } else { "Send" };
    let action = button(label).a11y_label(label).on_click(move || {
        if busy {
            state.stop_reply();
        } else {
            submit(state, &current_field_value(FIELD).unwrap_or_default());
        }
    });
    HStack::new(10.0)
        .push(input)
        .push(action)
        .align_items(CrossAlign::Center)
}
