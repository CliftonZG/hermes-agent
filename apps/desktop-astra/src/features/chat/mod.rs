//! Chat: the conversation list panel, and the stage with the transcript, the agent's questions
//! and the composer.

pub mod anim;
pub mod composer;
pub mod markdown;
pub mod session_list;
pub mod state;
pub mod tool_card;
pub mod transcript;

pub use session_list::panel;
pub use state::{ChatState, Connection, Message};

use astra::prelude::*;

use crate::api::gateway::Ask;
use crate::app::AppState;
use crate::design::Theme;
use crate::shell::nav::Destination;
use crate::ui::{banner, btn, node, rgba, status_dot, Tone, Variant};

/// Width of the conversation column inside a stage `width` wide.
#[must_use]
pub fn column_width(width: f32, th: Theme) -> f32 {
    (width - 2.0 * th.s.page_inset)
        .min(th.s.conversation)
        .max(280.0)
}

/// The question card shown above the composer while the agent waits.
fn ask_card(ask: &Ask, state: AppState, width: f32, th: Theme) -> impl View {
    let mut buttons = HStack::new(8.0);
    for (index, (label, result)) in ask.options.iter().enumerate() {
        let (id, result) = (ask.id.clone(), result.clone());
        let variant = if index == 0 {
            Variant::Primary
        } else {
            Variant::Secondary
        };
        buttons = buttons.push(btn(label, variant, th, move || {
            state.answer(id.clone(), result.clone());
        }));
    }
    VStack::new(10.0)
        .push(
            HStack::new(8.0)
                .push(status_dot(Tone::Busy, th))
                .push(
                    text(ask.title.clone())
                        .font_size(th.t.body)
                        .semibold()
                        .foreground(rgba(th.c.text)),
                )
                .align_items(CrossAlign::Center),
        )
        .push(
            text(ask.detail.clone())
                .font_size(th.t.body - 1.0)
                .foreground(rgba(th.c.text_secondary))
                .wrap(true)
                .max_size(width - 32.0, 400.0),
        )
        .push(buttons)
        .width(width)
        .pad(16.0)
        .rounded(th.r.floating)
        .background(rgba(th.c.elevated))
        .border(1.0, rgba(th.c.pending.alpha(0.5)))
        .shadow(20.0, rgba(th.c.shadow))
}

/// Title of the open conversation, from the session list.
fn title(chat: &ChatState, sessions: &[crate::api::model::SessionSummary]) -> String {
    chat.session
        .as_deref()
        .and_then(|id| sessions.iter().find(|s| s.id == id))
        .map_or_else(|| "New chat".to_owned(), |s| s.display_title())
}

/// The model chip in the stage header: what new turns use. Clicking it opens the picker.
fn model_chip(state: AppState, th: Theme) -> impl View {
    let chat = state.active_chat();
    let model = state.catalog.get().model.clone();
    let local = state.local.get();
    let (tone, label) = match &chat.connection {
        Connection::Starting => (Tone::Busy, "Starting…".to_owned()),
        Connection::Down(_) | Connection::SetupFailed(_) => (Tone::Bad, "Offline".to_owned()),
        Connection::Up if model.is_empty() => (Tone::Neutral, "Choose a model".to_owned()),
        Connection::Up => {
            let tone = if state.local_model_selected() && !local.is_some_and(|l| l.server_running) {
                Tone::Neutral
            } else {
                Tone::Good
            };
            (tone, model)
        }
    };
    HStack::new(8.0)
        .push(status_dot(tone, th))
        .push(
            text(label.clone())
                .font_size(th.t.meta)
                .foreground(rgba(th.c.text_secondary))
                .max_lines(1)
                .ellipsis()
                .max_size(260.0, 20.0),
        )
        .push(icon("chevron-down", 12.0).foreground(rgba(th.c.text_tertiary)))
        .align_items(CrossAlign::Center)
        .height(28.0)
        .pad_xy(10.0, 0.0)
        .rounded(th.r.control + 1.0)
        .background(rgba(th.c.control))
        .hover_background(rgba(th.c.control_hover))
        .role(SemanticsRoleTag::Button)
        .a11y_label(format!("Model: {label}"))
        .on_click(move || state.destination.set(Destination::Models))
}

#[must_use]
pub fn stage(state: AppState, frame: (f32, f32), th: Theme) -> impl View {
    let (width, height) = frame;
    let chat = state.active_chat();
    let sessions = state.sessions.get();
    let column = column_width(width, th);

    let notice = match &chat.connection {
        Connection::Starting => Some(("Starting Hermes…".to_owned(), Tone::Busy)),
        Connection::Down(why) => Some((format!("Reconnecting to Hermes: {why}"), Tone::Bad)),
        Connection::SetupFailed(why) => Some((why.clone(), Tone::Bad)),
        // An error the last reply ended with stays until the next message.
        Connection::Up if !chat.busy && !chat.activity.is_empty() => {
            Some((chat.activity.clone(), Tone::Bad))
        }
        Connection::Up => None,
    };

    let header = HStack::new(12.0)
        .push(
            text(title(&chat, &sessions))
                .font_size(th.t.body)
                .medium()
                .foreground(rgba(th.c.text))
                .max_lines(1)
                .ellipsis()
                .max_size((width - 360.0).max(120.0), 22.0),
        )
        .push(spacer())
        .push(model_chip(state, th))
        .align_items(CrossAlign::Center)
        .width(width)
        .height(52.0)
        .pad_xy(20.0, 0.0);

    let composer_height = 112.0;
    let ask_height = if chat.ask.is_some() { 170.0 } else { 0.0 };
    let notice_height = if notice.is_some() { 56.0 } else { 0.0 };
    let transcript_height =
        (height - 52.0 - composer_height - ask_height - notice_height).max(160.0);

    let center = |view: astra::widgets::ViewNode| {
        HStack::new(0.0)
            .push(view)
            .width(width)
            .justify_content(MainJustify::Center)
    };
    let mut layout = VStack::new(0.0).push(header);
    if let Some((message, tone)) = notice {
        layout = layout.push(center(node(
            container(banner(message, tone, column, th)).pad_xy(0.0, 6.0),
        )));
    }
    layout = layout.push(transcript::transcript(
        &chat,
        state,
        width,
        transcript_height,
        th,
    ));
    if let Some(ask) = &chat.ask {
        layout = layout.push(center(node(
            container(ask_card(ask, state, column, th)).pad_xy(0.0, 8.0),
        )));
    }
    layout
        .push(center(node(composer::composer(
            column, chat.busy, th, state,
        ))))
        .size(width, height)
}
