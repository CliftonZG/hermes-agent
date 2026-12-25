//! Saved conversations, newest first, with a New chat button.

use astra::prelude::*;

use crate::api::model::SessionSummary;
use crate::app::AppState;
use crate::theme::Palette;

pub const WIDTH: f32 = 220.0;
const ROW_HEIGHT: f32 = 40.0;

#[must_use]
pub fn session_list(
    sessions: &[SessionSummary],
    active: Option<&str>,
    height: f32,
    palette: Palette,
    state: AppState,
) -> impl View {
    let list_height = (height - 48.0).max(80.0);
    let mut column = VStack::new(2.0);
    for session in sessions {
        let selected = active == Some(session.id.as_str());
        let (id, title) = (session.id.clone(), session.display_title());
        let short: String = title.chars().take(28).collect();
        column = column.push(
            HStack::new(0.0)
                .push(text(short).font_size(13.0).foreground(if selected {
                    palette.accent
                } else {
                    palette.text
                }))
                .width(WIDTH - 12.0)
                .height(ROW_HEIGHT - 2.0)
                .pad_xy(10.0, 10.0)
                .rounded(8.0)
                .background(if selected {
                    palette.selected_bg
                } else {
                    palette.sidebar_bg
                })
                .selected(selected)
                .role(SemanticsRoleTag::ListItem)
                .a11y_label(title)
                .on_click(move || state.open_session(id.clone())),
        );
    }
    let content = (sessions.len() as f32 * ROW_HEIGHT + 12.0).max(list_height);
    VStack::new(8.0)
        .push(
            button("New chat")
                .a11y_label("New chat")
                .on_click(move || state.new_chat()),
        )
        .push(
            scroll_view(WIDTH, list_height, content)
                .push(column.pad(6.0))
                .scroll_id("chat.sessions")
                .background(palette.sidebar_bg),
        )
        .width(WIDTH)
}
