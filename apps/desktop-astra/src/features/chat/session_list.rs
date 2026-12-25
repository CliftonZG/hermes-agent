//! Saved conversations, newest first, with a New chat button.

use astra::prelude::*;

use crate::api::model::SessionSummary;
use crate::app::AppState;
use crate::theme::Palette;

pub const WIDTH: f32 = 230.0;
const ROW_HEIGHT: f32 = 44.0;

fn row(session: &SessionSummary, selected: bool, palette: Palette, state: AppState) -> impl View {
    let (id, title) = (session.id.clone(), session.display_title());
    let count = match session.message_count {
        0 => String::new(),
        1 => "1 message".to_owned(),
        n => format!("{n} messages"),
    };
    VStack::new(2.0)
        .push(
            text(title.clone())
                .font_size(13.0)
                .foreground(palette.text)
                .semibold()
                .max_lines(1)
                .ellipsis()
                .max_size(WIDTH - 36.0, 20.0),
        )
        .push(text(count).font_size(11.0).foreground(palette.text_muted))
        .width(WIDTH - 12.0)
        .height(ROW_HEIGHT - 4.0)
        .pad_xy(12.0, 6.0)
        .rounded(8.0)
        .background(if selected {
            palette.selected_bg
        } else {
            palette.sidebar_bg
        })
        .selected(selected)
        .role(SemanticsRoleTag::ListItem)
        .a11y_label(title)
        .on_click(move || state.open_session(id.clone()))
}

#[must_use]
pub fn session_list(
    sessions: &[SessionSummary],
    active: Option<&str>,
    height: f32,
    palette: Palette,
    state: AppState,
) -> impl View {
    let list_height = (height - 56.0).max(80.0);
    let mut column = VStack::new(4.0);
    if sessions.is_empty() {
        column = column.push(
            text("Conversations you have appear here.")
                .font_size(12.0)
                .foreground(palette.text_muted)
                .wrap(true)
                .max_size(WIDTH - 24.0, 200.0)
                .pad(8.0),
        );
    }
    for session in sessions {
        column = column.push(row(
            session,
            active == Some(session.id.as_str()),
            palette,
            state,
        ));
    }
    VStack::new(10.0)
        .push(
            button("+  New chat")
                .style(ButtonStyle::Primary)
                .a11y_label("New chat")
                .on_click(move || state.new_chat())
                .width(WIDTH),
        )
        .push(
            scroll_view(WIDTH, list_height, list_height)
                .push(column.pad(6.0))
                .scroll_id("chat.sessions")
                .background(palette.sidebar_bg),
        )
        .width(WIDTH)
}
