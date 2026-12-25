//! The horizontal tab strip across the top of the chat stage: one chip per open conversation
//! (title, active highlight, per-tab close ×) followed by a + new-tab button. Click a chip to
//! switch, click × to close, + to open a new chat. Matches the Electron desktop, which always
//! shows the strip so the + is reachable.

use astra::prelude::*;

use crate::app::AppState;
use crate::design::Theme;
use crate::ui::{icon_btn, node, rgba};

use super::title;

/// Height of the strip, including its own vertical padding. The stage reserves this above the
/// transcript.
pub const HEIGHT: f32 = 40.0;

/// Widest a single chip grows before its title ellipses.
const CHIP_WIDTH: f32 = 180.0;

/// One tab chip: the conversation title plus a nested close control. The chip body switches to the
/// tab; the × closes it without also firing the switch (the same nested-clickable pattern the
/// session list row uses for its ⋯ button).
fn chip(state: AppState, index: usize, title: String, active: bool, th: Theme) -> impl View {
    let close_label = format!("Close {title}");
    node(
        HStack::new(6.0)
            .push(
                text(title.clone())
                    .font_size(th.t.body - 0.5)
                    .foreground(rgba(if active {
                        th.c.text
                    } else {
                        th.c.text_secondary
                    }))
                    .max_lines(1)
                    .ellipsis()
                    .max_size(CHIP_WIDTH - 44.0, 20.0),
            )
            .push(
                container(icon("close", 12.0).foreground(rgba(th.c.text_tertiary)))
                    .size(20.0, 20.0)
                    .align_items(CrossAlign::Center)
                    .justify_content(MainJustify::Center)
                    .rounded(th.r.control)
                    .hover_background(rgba(th.c.control_hover))
                    .role(SemanticsRoleTag::Button)
                    .a11y_label(close_label)
                    .on_click(move || state.close_tab(index)),
            )
            .align_items(CrossAlign::Center)
            .height(28.0)
            .pad_xy(10.0, 0.0)
            .rounded(th.r.surface)
            .background(rgba(if active {
                th.c.row_selected
            } else {
                th.c.row_hover.alpha(0.0)
            }))
            .hover_background(rgba(if active {
                th.c.row_selected
            } else {
                th.c.row_hover
            }))
            .selected(active)
            .role(SemanticsRoleTag::ListItem)
            .a11y_label(title)
            .on_click(move || state.select_tab(index)),
    )
}

/// The tab strip: a chip per open conversation and a trailing + new-tab button.
#[must_use]
pub fn tab_strip(state: AppState, width: f32, th: Theme) -> impl View {
    let tabs = state.tabs.get();
    let sessions = state.sessions.get();
    let active = state.active.get();
    let mut strip = HStack::new(6.0);
    for (index, tab) in tabs.iter().enumerate() {
        strip = strip.push(chip(
            state,
            index,
            title(tab, &sessions),
            index == active,
            th,
        ));
    }
    strip
        .push(icon_btn("plus", "New chat", 28.0, th, move || {
            state.new_chat();
        }))
        .align_items(CrossAlign::Center)
        .width(width)
        .height(HEIGHT)
        .pad_xy(20.0, 0.0)
}
