//! Chat: the session sidebar, the transcript, the agent's questions, and the composer.

pub mod composer;
pub mod markdown;
pub mod session_list;
pub mod state;
pub mod transcript;

pub use state::{ChatState, Connection, Message};

use astra::prelude::*;

use crate::api::gateway::Ask;
use crate::app::AppState;
use crate::theme::Palette;
use crate::ui::{banner, status_dot, tint, Tone};

/// The question card shown above the composer while the agent waits.
fn ask_card(ask: &Ask, state: AppState, width: f32, palette: Palette) -> impl View {
    let mut buttons = HStack::new(8.0);
    for (index, (label, result)) in ask.options.iter().enumerate() {
        let (id, result) = (ask.id.clone(), result.clone());
        buttons = buttons.push(
            button(label.clone())
                .style(if index == 0 {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Secondary
                })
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
        .width(width)
        .pad(14.0)
        .rounded(12.0)
        .background(tint(palette.warning, 0.08))
        .border(1.0, tint(palette.warning, 0.6))
}

/// Title of the open conversation, from the session list.
fn title(chat: &ChatState, sessions: &[crate::api::model::SessionSummary]) -> String {
    chat.session
        .as_deref()
        .and_then(|id| sessions.iter().find(|s| s.id == id))
        .map_or_else(|| "New chat".to_owned(), |s| s.display_title())
}

fn header(
    title: String,
    model: &str,
    connection: &Connection,
    width: f32,
    palette: Palette,
) -> impl View {
    let (tone, chip) = match connection {
        Connection::Starting => (Tone::Busy, "Starting…".to_owned()),
        Connection::Down(_) => (Tone::Bad, "Offline".to_owned()),
        Connection::Up if model.is_empty() => (Tone::Neutral, "No model".to_owned()),
        Connection::Up => (Tone::Good, model.to_owned()),
    };
    HStack::new(12.0)
        .push(
            text(title)
                .font_size(17.0)
                .semibold()
                .foreground(palette.text)
                .max_lines(1)
                .ellipsis()
                .max_size((width - 260.0).max(120.0), 40.0),
        )
        .push(spacer())
        .push(
            HStack::new(8.0)
                .push(status_dot(tone, palette))
                .push(
                    text(chip.clone())
                        .font_size(12.0)
                        .foreground(palette.text_muted),
                )
                .align_items(CrossAlign::Center)
                .pad_xy(10.0, 5.0)
                .rounded(999.0)
                .background(palette.hover_bg)
                .a11y_label(format!("Model: {chip}")),
        )
        .align_items(CrossAlign::Center)
        .fill_width()
}

#[must_use]
pub fn view(state: AppState, width: f32, height: f32, palette: Palette) -> impl View {
    let chat = state.chat.get();
    let sessions = state.sessions.get();
    let model = state.catalog.get().model.clone();
    let inner = (width - session_list::WIDTH - 20.0).max(320.0);

    let banner_text = match &chat.connection {
        Connection::Starting => Some(("Starting the Hermes backend…".to_owned(), Tone::Busy)),
        Connection::Down(why) => Some((why.clone(), Tone::Bad)),
        // An error the reply ended with stays visible until the next message.
        Connection::Up if !chat.busy && !chat.activity.is_empty() => {
            Some((chat.activity.clone(), Tone::Busy))
        }
        Connection::Up => None,
    };

    let ask_height = if chat.ask.is_some() { 150.0 } else { 0.0 };
    let banner_height = if banner_text.is_some() { 52.0 } else { 0.0 };
    let transcript_height = (height - 44.0 - 86.0 - ask_height - banner_height).max(140.0);

    let mut column = VStack::new(12.0).push(header(
        title(&chat, &sessions),
        &model,
        &chat.connection,
        inner,
        palette,
    ));
    if let Some((message, tone)) = banner_text {
        column = column.push(banner(message, tone, inner, palette));
    }
    column = column.push(transcript::transcript(
        &chat,
        state,
        !model.is_empty(),
        inner,
        transcript_height,
        palette,
    ));
    if let Some(ask) = &chat.ask {
        column = column.push(ask_card(ask, state, inner, palette));
    }
    let column = column
        .push(composer::composer(inner, chat.busy, palette, state))
        .width(inner);

    HStack::new(20.0)
        .push(session_list::session_list(
            &sessions,
            chat.session.as_deref(),
            height,
            palette,
            state,
        ))
        .push(column)
}
