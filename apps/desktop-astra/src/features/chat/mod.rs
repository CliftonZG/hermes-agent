//! Chat: the session sidebar, the transcript, the agent's questions, and the composer.

pub mod composer;
pub mod session_list;
pub mod state;
pub mod transcript;

pub use state::{ChatState, Connection, Message};

use astra::prelude::*;

use crate::api::gateway::Ask;
use crate::app::AppState;
use crate::theme::Palette;

/// The question card shown above the composer while the agent waits.
fn ask_card(ask: &Ask, state: AppState, width: f32, palette: Palette) -> impl View {
    let mut buttons = HStack::new(8.0);
    for (label, result) in &ask.options {
        let (id, result) = (ask.id.clone(), result.clone());
        buttons = buttons.push(
            button(label.clone())
                .a11y_label(label.clone())
                .on_click(move || state.answer(id.clone(), result.clone())),
        );
    }
    VStack::new(8.0)
        .push(
            text(ask.title.clone())
                .font_size(13.0)
                .semibold()
                .foreground(palette.warning),
        )
        .push(
            text(ask.detail.clone())
                .font_size(13.0)
                .foreground(palette.text)
                .wrap(true)
                .width(width - 48.0),
        )
        .push(buttons)
        .pad(12.0)
        .rounded(10.0)
        .border(1.0, palette.warning)
}

#[must_use]
pub fn view(state: AppState, width: f32, height: f32, palette: Palette) -> impl View {
    let chat = state.chat.get();
    let sessions = state.sessions.get();
    let model = state.catalog.get().model.clone();
    let inner = (width - session_list::WIDTH - 16.0).max(300.0);

    let status = match &chat.connection {
        Connection::Starting => "Starting the Hermes backend…".to_owned(),
        Connection::Down(why) => why.clone(),
        Connection::Up if !chat.activity.is_empty() => chat.activity.clone(),
        Connection::Up if model.is_empty() => {
            "No model is set up yet. Pick one under Models or Local Models.".to_owned()
        }
        Connection::Up => model,
    };
    let status_color = match chat.connection {
        Connection::Down(_) => palette.danger,
        _ => palette.text_muted,
    };

    let ask_height = if chat.ask.is_some() { 150.0 } else { 0.0 };
    let mut column = VStack::new(10.0)
        .push(
            text(status)
                .font_size(12.0)
                .foreground(status_color)
                .wrap(true)
                .width(inner),
        )
        .push(transcript::transcript(
            &chat.messages,
            inner,
            (height - 130.0 - ask_height).max(120.0),
            palette,
        ));
    if let Some(ask) = &chat.ask {
        column = column.push(ask_card(ask, state, inner, palette));
    }
    let column = column.push(composer::composer(inner, chat.busy, palette, state));

    HStack::new(16.0)
        .push(session_list::session_list(
            &sessions,
            chat.session.as_deref(),
            height,
            palette,
            state,
        ))
        .push(column)
}
