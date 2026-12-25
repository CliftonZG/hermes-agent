//! The composer card: the message field over a row with the model and the send button. Enter or
//! Send submits; while a reply runs the button stops it.

use astra::prelude::*;
use astra::widgets::{current_field_value, request_set_field_value};

use crate::app::AppState;
use crate::design::Theme;
use crate::ui::{keycap, rgba};

pub const FIELD: &str = "chat.composer";

fn submit(state: AppState, value: &str) {
    state.send(value);
    request_set_field_value(FIELD, "");
}

fn send_button(busy: bool, th: Theme, state: AppState) -> impl View {
    let (glyph, label, fill, ink) = if busy {
        ("stop", "Stop", th.c.control_pressed, th.c.text)
    } else {
        ("arrow-up", "Send", th.c.cta, th.c.on_cta)
    };
    HStack::new(0.0)
        .push(icon(glyph, 16.0).foreground(rgba(ink)))
        .size(32.0, 32.0)
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .rounded(th.r.round)
        .background(rgba(fill))
        .hover_background(rgba(fill.mix(th.c.text, 0.12)))
        .role(SemanticsRoleTag::Button)
        .a11y_label(label)
        .on_click(move || {
            if busy {
                state.stop_reply();
            } else {
                submit(state, &current_field_value(FIELD).unwrap_or_default());
            }
        })
}

#[must_use]
pub fn composer(width: f32, busy: bool, th: Theme, state: AppState) -> impl View {
    let placeholder = if busy {
        "Hermes is working… Stop to interrupt"
    } else {
        "Ask Hermes anything"
    };
    let input = text_field(placeholder)
        .field_id(FIELD)
        .width(width - 24.0)
        .height(40.0)
        .text_size(th.t.composer)
        .foreground(rgba(th.c.text))
        .background(rgba(th.c.composer.alpha(0.0)))
        .border(0.0, rgba(th.c.composer.alpha(0.0)))
        .a11y_label("Message composer")
        .on_text_submit(move |value| submit(state, &value));
    let hints = HStack::new(6.0)
        .push(keycap("Enter", th))
        .push(
            text("to send")
                .font_size(th.t.micro)
                .foreground(rgba(th.c.text_quaternary)),
        )
        .align_items(CrossAlign::Center);
    let row = HStack::new(10.0)
        .push(hints)
        .push(spacer())
        .push(send_button(busy, th, state))
        .align_items(CrossAlign::Center)
        .width(width - 24.0);
    VStack::new(6.0)
        .push(input)
        .push(row)
        .width(width)
        .pad(12.0)
        .rounded(th.r.composer)
        .background(rgba(th.c.composer))
        .border(1.0, rgba(th.c.hairline))
        .shadow(24.0, rgba(th.c.shadow))
}
