//! The chat list panel: a header with New chat, then saved conversations grouped by recency.

use std::time::{SystemTime, UNIX_EPOCH};

use astra::prelude::*;

use crate::api::model::SessionSummary;
use crate::app::{write, AppState};
use crate::design::Theme;
use crate::ui::{display, icon_btn, keycap, node, rgba};

// The flat recency sidebar below (`panel`, and the recency grouping it alone uses: `DAY`,
// `group`, `now`) is kept compiled and tested after the agents/devices tree
// (`agent_tree::panel`) became the default sidebar. The tree reuses `row` and `session_menu`
// from this module; the recency panel is retained for reference and its `group` test, so these
// items are intentionally dead until/unless the flat list is offered again.
const DAY: f64 = 86_400.0;

/// The recency group a session falls in, for `now` (unix seconds).
#[allow(dead_code)]
#[must_use]
pub fn group(last_active: Option<f64>, now: f64) -> &'static str {
    match last_active.map(|t| now - t) {
        Some(age) if age < DAY => "Today",
        Some(age) if age < 2.0 * DAY => "Yesterday",
        Some(age) if age < 7.0 * DAY => "This week",
        _ => "Older",
    }
}

#[allow(dead_code)]
fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Field id for the inline rename of session `id`.
pub fn rename_field(id: &str) -> String {
    format!("chat.rename.{id}")
}

/// A chat row: the session title with a ⋯ menu button, selected when active. Clicking opens the
/// session (no duplicate tab); right-clicking (or the ⋯) opens the context menu, so
/// rename/delete/pin work. Shared with the agents tree (`agent_tree`), which passes a `depth` to
/// indent the leaf under its agent and a leading `message` icon. `depth` 0 is the flat list.
pub(crate) fn row(
    session: &SessionSummary,
    selected: bool,
    renaming: bool,
    depth: f32,
    width: f32,
    th: Theme,
    state: AppState,
) -> impl View {
    let indent = depth * 16.0;
    let (id, title) = (session.id.clone(), session.display_title());
    if renaming {
        // Inline rename: a field pre-filled with the title; Enter commits, a click away cancels.
        let field_id = rename_field(&id);
        let commit_id = id.clone();
        return node(
            text_field(title.clone())
                .field_id(&field_id)
                .width(width)
                .height(32.0)
                .text_size(th.t.body - 0.5)
                .foreground(rgba(th.c.text))
                .background(rgba(th.c.field))
                .rounded(th.r.surface)
                .border(1.0, rgba(th.c.brand))
                .a11y_label("Rename chat")
                .on_text_submit(move |value| state.commit_rename(commit_id.clone(), value)),
        );
    }
    let menu_id = id.clone();
    let open_id = id.clone();
    let mut inner = HStack::new(8.0);
    // Chat leaves in the tree carry a message icon; the flat list (depth 0) does not.
    if depth > 0.0 {
        inner = inner.push(icon("message", 14.0).foreground(rgba(if selected {
            th.c.brand_ink
        } else {
            th.c.text_tertiary
        })));
    }
    node(
        inner
            .push(
                text(title.clone())
                    .font_size(th.t.body - 0.5)
                    .foreground(rgba(if selected {
                        th.c.text
                    } else {
                        th.c.text_secondary
                    }))
                    .max_lines(1)
                    .ellipsis()
                    .max_size(width - indent - 60.0, 20.0),
            )
            .push(spacer())
            // The ⋯ opens the same menu as a right-click; a plain affordance for people who do
            // not think to right-click. It stops the row's open-on-click from also firing.
            .push(
                container(icon("menu", 14.0).foreground(rgba(th.c.text_tertiary)))
                    .size(24.0, 24.0)
                    .align_items(CrossAlign::Center)
                    .justify_content(MainJustify::Center)
                    .rounded(th.r.control)
                    .hover_background(rgba(th.c.control_hover))
                    .role(SemanticsRoleTag::Button)
                    .a11y_label(format!("Options for {title}"))
                    .on_click({
                        let menu_id = menu_id.clone();
                        move || state.open_session_menu(menu_id.clone())
                    }),
            )
            .align_items(CrossAlign::Center)
            .width(width - indent)
            .height(32.0)
            .pad_logical(indent + 10.0, 0.0, 10.0, 0.0)
            .rounded(th.r.surface)
            .background(rgba(if selected {
                th.c.row_selected
            } else {
                th.c.row_hover.alpha(0.0)
            }))
            .hover_background(rgba(if selected {
                th.c.row_selected
            } else {
                th.c.row_hover
            }))
            .selected(selected)
            .role(SemanticsRoleTag::ListItem)
            .a11y_label(title)
            .on_click(move || state.open_session(open_id.clone()))
            .on_right_click(move || state.open_session_menu(id.clone())),
    )
}

/// The right-click / ⋯ menu for a chat: rename, pin, delete. Shared with the agents tree
/// (`agent_tree`) so both sidebars drop the same menu under a chat and keep rename/pin/delete.
pub(crate) fn session_menu(
    session: &SessionSummary,
    width: f32,
    th: Theme,
    state: AppState,
) -> impl View {
    let id = session.id.clone();
    let title = session.display_title();
    let item = |label: &str, glyph: &str, danger: bool, on: Box<dyn Fn()>| {
        let ink = if danger { th.c.danger_text } else { th.c.text };
        HStack::new(10.0)
            .push(icon(glyph, 14.0).foreground(rgba(ink)))
            .push(
                text(label.to_owned())
                    .font_size(th.t.body - 0.5)
                    .foreground(rgba(ink)),
            )
            .align_items(CrossAlign::Center)
            .width(width - 12.0)
            .height(30.0)
            .pad_xy(10.0, 0.0)
            .rounded(th.r.control)
            .hover_background(rgba(th.c.row_hover))
            .role(SemanticsRoleTag::Button)
            .a11y_label(label.to_owned())
            .on_click(on)
    };
    let pinned = session.pinned;
    VStack::new(2.0)
        .push(item(
            "Rename",
            "edit",
            false,
            Box::new({
                let (id, state) = (id.clone(), state);
                move || state.begin_rename(id.clone())
            }),
        ))
        .push(item(
            if pinned { "Unpin" } else { "Pin" },
            "star",
            false,
            Box::new({
                let id = id.clone();
                move || {
                    // No optimistic update to `sessions`/`sidebar` here: a pin only shows after the
                    // next poll reconciles. This matches the pre-existing flat-list behaviour and
                    // is not a regression; delete/rename update local state because the tab/title
                    // must react instantly, whereas a pin only reorders on the next refresh.
                    write(crate::api::rest::Write::PinSession {
                        id: id.clone(),
                        pinned: !pinned,
                    });
                    state.close_session_menu();
                }
            }),
        ))
        .push(item(
            "Delete",
            "trash",
            true,
            Box::new({
                let id = id.clone();
                move || state.delete_session(id.clone())
            }),
        ))
        .width(width)
        .pad(4.0)
        .rounded(th.r.floating)
        .background(rgba(th.c.elevated))
        .border(1.0, rgba(th.c.hairline))
        .shadow(20.0, rgba(th.c.shadow))
        .a11y_label(format!("Options for {title}"))
}

#[allow(dead_code)]
#[must_use]
pub fn panel(state: AppState, height: f32, th: Theme) -> impl View {
    let sessions = state.sessions.get();
    let active = state.active_chat().session.clone();
    let inner = th.s.panel - 24.0;
    let header = HStack::new(8.0)
        .push(display("Chats", th.t.display_sm, th))
        .push(spacer())
        .push(icon_btn("plus", "Start a new chat", 30.0, th, move || {
            state.new_chat()
        }))
        .align_items(CrossAlign::Center)
        .width(inner);
    let new_chat = HStack::new(10.0)
        .push(icon("message", 14.0).foreground(rgba(th.c.text_secondary)))
        .push(
            text("New chat")
                .font_size(th.t.body - 0.5)
                .foreground(rgba(th.c.text)),
        )
        .push(spacer())
        .push(keycap("⌘N", th))
        .align_items(CrossAlign::Center)
        .width(inner)
        .height(34.0)
        .pad_xy(10.0, 0.0)
        .rounded(th.r.surface)
        .background(rgba(th.c.control))
        .hover_background(rgba(th.c.control_hover))
        .role(SemanticsRoleTag::Button)
        .a11y_label("New chat")
        .on_click(move || state.new_chat());

    let menu_for = state.menu_session.get();
    let renaming_for = state.renaming.get();
    let mut list = VStack::new(2.0);
    let now = now();
    let mut last_group = "";
    if sessions.is_empty() {
        list = list.push(
            text("Your conversations will appear here.")
                .font_size(th.t.meta)
                .foreground(rgba(th.c.text_tertiary))
                .wrap(true)
                .max_size(inner - 16.0, 200.0)
                .pad_xy(10.0, 8.0),
        );
    }
    for session in sessions.iter() {
        let g = group(session.last_active, now);
        if g != last_group {
            last_group = g;
            list = list.push(
                text(g)
                    .font_size(th.t.micro)
                    .medium()
                    .foreground(rgba(th.c.text_quaternary))
                    .pad_logical(10.0, 14.0, 0.0, 6.0),
            );
        }
        list = list.push(row(
            session,
            active.as_deref() == Some(session.id.as_str()),
            renaming_for.as_deref() == Some(session.id.as_str()),
            0.0,
            inner,
            th,
            state,
        ));
        // The context menu drops in under its row.
        if menu_for.as_deref() == Some(session.id.as_str()) {
            list = list.push(session_menu(session, inner, th, state));
        }
    }
    let list_height = (height - 120.0).max(80.0);
    VStack::new(12.0)
        .push(header)
        .push(new_chat)
        .push(
            scroll_view(inner, list_height, list_height)
                .push(list)
                .scroll_id("chat.sessions")
                .background(rgba(th.c.sidebar.alpha(0.0))),
        )
        .width(th.s.panel)
        .height(height)
        .pad_xy(12.0, 18.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_group_by_how_long_ago_they_were_active() {
        let now = 10.0 * DAY;
        assert_eq!(group(Some(now - 60.0), now), "Today");
        assert_eq!(group(Some(now - 1.5 * DAY), now), "Yesterday");
        assert_eq!(group(Some(now - 3.0 * DAY), now), "This week");
        assert_eq!(group(Some(now - 30.0 * DAY), now), "Older");
        assert_eq!(group(None, now), "Older");
    }
}
