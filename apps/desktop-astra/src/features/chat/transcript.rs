//! The conversation: your messages as bubbles, Hermes's replies as plain Markdown on the stage
//! (headings, lists, quotes, code fences), a working row while the agent runs, and a welcome
//! screen with starter prompts, or one-click local setup when no model exists yet.
//!
//! Text sizes itself: wrapped text measures its own lines inside a `max_size`, and the scroll view
//! measures its content from layout, so nothing here estimates text height.

use astra::prelude::*;
use astra::widgets::ViewNode;

use std::cell::Cell;

use super::markdown::{parse, Block};
use super::{anim, column_width, tool_card, ChatState, Message};
use crate::api::rest::Write;
use crate::app::{write, AppState, TRANSCRIPT};
use crate::design::Theme;
use crate::shell::nav::Destination;
use crate::ui::{btn, display, node, rgba, Variant};

/// Entry reveal (~260ms) of the newest message. Keyed by message count: when it grows, the newest
/// message starts a fade-and-slide; while the count holds, its progress continues from the stamp.
fn newest_reveal(count: usize) -> f32 {
    thread_local! {
        static SEEN: Cell<(usize, f32)> = const { Cell::new((0, 0.0)) };
    }
    SEEN.with(|seen| {
        let (last_count, start) = seen.get();
        let start = if count != last_count {
            let now = anim::now();
            seen.set((count, now));
            now
        } else {
            start
        };
        anim::progress(start, 0.26)
    })
}

/// Starter prompts on the empty screen. Clicking one sends it.
pub const SUGGESTIONS: [(&str, &str); 3] = [
    ("sparkles", "What can you help me with?"),
    ("folder", "Summarize the files in my current project"),
    ("terminal", "Write a shell one-liner to find large files"),
];

fn block_view(block: &Block, width: f32, th: Theme) -> ViewNode {
    let size = th.t.chat;
    let body = |value: &str, ink| {
        text(value.to_owned())
            .font_size(size)
            .line_height(th.t.line + 0.1)
            .foreground(rgba(ink))
            .wrap(true)
            .max_size(width, 100_000.0)
    };
    match block {
        Block::Paragraph(value) => node(body(value, th.c.text)),
        Block::Heading(value) => node(
            text(value.clone())
                .font_size(size + 2.0)
                .semibold()
                .foreground(rgba(th.c.text))
                .wrap(true)
                .max_size(width, 100_000.0)
                .pad_logical(0.0, 6.0, 0.0, 0.0),
        ),
        Block::Item { marker, text: item } => node(
            HStack::new(10.0)
                .push(
                    text(marker.clone())
                        .font_size(size)
                        .line_height(th.t.line + 0.1)
                        .foreground(rgba(th.c.text_tertiary)),
                )
                .push(body(item, th.c.text).max_size(width - 24.0, 100_000.0)),
        ),
        Block::Quote(value) => node(
            HStack::new(12.0)
                .push(
                    box_view()
                        .size(2.0, 22.0)
                        .background(rgba(th.c.stroke_strong)),
                )
                .push(body(value, th.c.text_secondary).max_size(width - 16.0, 100_000.0)),
        ),
        Block::Code { language, code } => {
            let mut column = VStack::new(8.0);
            if !language.is_empty() {
                column = column.push(
                    text(language.clone())
                        .font_size(th.t.micro)
                        .foreground(rgba(th.c.text_quaternary))
                        .mono(),
                );
            }
            node(
                column
                    .push(
                        text(if code.is_empty() {
                            " ".into()
                        } else {
                            code.clone()
                        })
                        .font_size(th.t.meta + 0.5)
                        .mono()
                        .line_height(1.5)
                        .foreground(rgba(th.c.text))
                        .wrap(true)
                        .max_size(width - 28.0, 100_000.0),
                    )
                    .width(width)
                    .pad(14.0)
                    .rounded(th.r.surface)
                    .background(rgba(th.c.code))
                    .border(1.0, rgba(th.c.hairline)),
            )
        }
    }
}

/// `reveal` is the newest message's 0..1 entry progress; 1.0 for settled messages. The message
/// fades in and slides up a few pixels (a shrinking top margin), matching the Electron reply.
fn message_view(message: &Message, reveal: f32, width: f32, th: Theme) -> ViewNode {
    let slide = (1.0 - reveal) * 8.0;
    match message {
        Message::User(body) => {
            let bubble = container(
                text(body.clone())
                    .font_size(th.t.chat)
                    .line_height(th.t.line)
                    .foreground(rgba(th.c.text))
                    .wrap(true)
                    .max_size(width * 0.8, 100_000.0),
            )
            .pad_xy(14.0, 10.0)
            .rounded(th.r.surface + 4.0)
            .background(rgba(th.c.user_bubble))
            .border(1.0, rgba(th.c.user_bubble_stroke))
            .a11y_label(format!("You: {body}"));
            node(
                HStack::new(0.0)
                    .push(bubble)
                    .width(width)
                    .justify_content(MainJustify::End)
                    .margin_xy(0.0, slide)
                    .opacity(reveal),
            )
        }
        Message::Assistant(body) => {
            let mut column = VStack::new(12.0);
            for block in parse(body) {
                column = column.push(block_view(&block, width, th));
            }
            node(
                column
                    .width(width)
                    .margin_xy(0.0, slide)
                    .opacity(reveal)
                    .a11y_label(format!("Hermes: {body}")),
            )
        }
        Message::Tool(call) => node(
            tool_card::card(call, width, th)
                .margin_xy(0.0, slide)
                .opacity(reveal),
        ),
    }
}

/// The row under a running turn: a brand pixel and what the agent is doing.
fn working(activity: &str, th: Theme) -> impl View {
    let label = if activity.is_empty() {
        "Working…".to_owned()
    } else {
        activity.to_owned()
    };
    // The brand pixel breathes while the agent works (the Electron live-status glyph's role).
    let beat = 0.5 + anim::pulse(1.2) * 0.5;
    HStack::new(10.0)
        .push(
            box_view()
                .size(8.0, 8.0)
                .rounded(2.0)
                .background(rgba(th.c.brand_ink))
                .opacity(beat),
        )
        .push(
            text(label.clone())
                .font_size(th.t.body)
                .foreground(rgba(th.c.text_tertiary)),
        )
        .align_items(CrossAlign::Center)
        .a11y_label(label)
}

fn suggestion(
    glyph: &'static str,
    prompt: &'static str,
    width: f32,
    th: Theme,
    state: AppState,
) -> impl View {
    HStack::new(12.0)
        .push(icon(glyph, 16.0).foreground(rgba(th.c.brand_ink)))
        .push(
            text(prompt)
                .font_size(th.t.body)
                .foreground(rgba(th.c.text)),
        )
        .push(spacer())
        .push(icon("arrow-right", 14.0).foreground(rgba(th.c.text_quaternary)))
        .align_items(CrossAlign::Center)
        .width(width)
        .height(46.0)
        .pad_xy(16.0, 0.0)
        .rounded(th.r.floating)
        .background(rgba(th.c.card))
        .hover_background(rgba(th.c.control_hover))
        .role(SemanticsRoleTag::Button)
        .a11y_label(prompt)
        .on_click(move || state.send(prompt))
}

/// No model yet: offer to run one on this machine in one click.
fn setup_offer(state: AppState, width: f32, th: Theme) -> impl View {
    let running_setup = state.jobs.get().iter().any(|j| j.is_active());
    let mut card = VStack::new(10.0)
        .push(
            HStack::new(10.0)
                .push(icon("cpu", 18.0).foreground(rgba(th.c.brand_ink)))
                .push(
                    text("Run a model on this Mac")
                        .font_size(th.t.body + 1.0)
                        .semibold()
                        .foreground(rgba(th.c.text)),
                )
                .align_items(CrossAlign::Center),
        )
        .push(
            text(
                "Hermes downloads the engine and a model that fits this machine, then starts \
                 it for you. Nothing to install by hand.",
            )
            .font_size(th.t.body - 1.0)
            .foreground(rgba(th.c.text_secondary))
            .wrap(true)
            .max_size(width - 40.0, 200.0),
        );
    let actions = if running_setup {
        HStack::new(10.0).push(
            text("Setting up… progress is under Local Models.")
                .font_size(th.t.meta)
                .foreground(rgba(th.c.text_tertiary)),
        )
    } else {
        HStack::new(10.0)
            .push(btn(
                "Set up automatically",
                Variant::Primary,
                th,
                move || {
                    write(Write::Quickstart);
                    state.destination.set(Destination::LocalModels);
                },
            ))
            .push(btn("Choose an engine", Variant::Ghost, th, move || {
                state.destination.set(Destination::LocalModels);
            }))
            .push(btn("Use a provider", Variant::Ghost, th, move || {
                state.destination.set(Destination::Models);
            }))
    };
    card = card.push(actions);
    card.width(width)
        .pad(20.0)
        .rounded(th.r.floating)
        .background(rgba(th.c.card))
        .border(1.0, rgba(th.c.hairline))
}

fn welcome(state: AppState, model_ready: bool, width: f32, th: Theme) -> impl View {
    let mut column = VStack::new(18.0)
        .push(box_view().size(1.0, 40.0))
        .push(display("What should we work on?", th.t.display_lg, th));
    if model_ready {
        let mut list = VStack::new(8.0);
        for (glyph, prompt) in SUGGESTIONS {
            list = list.push(suggestion(glyph, prompt, width, th, state));
        }
        column = column
            .push(
                text("Ask anything, or start from one of these.")
                    .font_size(th.t.body)
                    .foreground(rgba(th.c.text_secondary)),
            )
            .push(list);
    } else {
        column = column.push(setup_offer(state, width, th));
    }
    column.width(width)
}

#[must_use]
pub fn transcript(
    chat: &ChatState,
    state: AppState,
    width: f32,
    height: f32,
    th: Theme,
) -> impl View {
    let column = column_width(width, th);
    let model_ready = !state.catalog.get().model.is_empty();
    let reveal = newest_reveal(chat.messages.len());
    let mut list = VStack::new(22.0);
    if chat.messages.is_empty() && !chat.busy {
        list = list.push(welcome(state, model_ready, column, th));
    }
    let last = chat.messages.len().saturating_sub(1);
    for (index, message) in chat.messages.iter().enumerate() {
        // Only the newest message animates in; the rest are settled.
        let r = if index == last { reveal } else { 1.0 };
        list = list.push(message_view(message, r, column, th));
    }
    let waiting = chat.busy
        && chat
            .messages
            .last()
            .is_none_or(|m| m.is_user() || m.text().is_empty());
    if waiting || (chat.busy && !chat.activity.is_empty()) {
        list = list.push(working(&chat.activity, th));
    }
    let centered = HStack::new(0.0)
        .push(list.width(column).pad_xy(0.0, 20.0))
        .width(width)
        .justify_content(MainJustify::Center);
    // The scroll view measures its content; the declared extent is only a floor.
    scroll_view(width, height, height)
        .push(centered)
        .scroll_id(TRANSCRIPT)
        .background(rgba(th.c.stage.alpha(0.0)))
}
