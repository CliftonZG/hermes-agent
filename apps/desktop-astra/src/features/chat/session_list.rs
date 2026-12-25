//! The conversation sidebar: a selectable, scrollable list of session summaries.
//!
//! Ported from the Electron chat session list. Each row shows the session title (and an unread dot
//! / pin marker); the active session is highlighted and marked `aria-selected`. Clicking a row
//! reports its id through `on_select`.

use std::rc::Rc;

use astra::prelude::*;

use crate::api::model::SessionSummary;
use crate::theme::Palette;

/// Fixed width of the session sidebar, in logical pixels.
pub const SESSION_LIST_WIDTH: f32 = 260.0;
/// Approximate per-row height, used to size the scroll content.
const APPROX_ROW_HEIGHT: f32 = 48.0;

/// Build the session list. `active` is the currently open session id (if any); `on_select` fires
/// with a session id when its row is clicked.
#[must_use]
pub fn session_list(
    sessions: &[SessionSummary],
    active: Option<&str>,
    height: f32,
    palette: Palette,
    on_select: impl Fn(String) + 'static,
) -> impl View {
    let on_select: Rc<dyn Fn(String)> = Rc::new(on_select);
    let content_h = (sessions.len() as f32 * APPROX_ROW_HEIGHT).max(height);
    let mut list =
        scroll_view(SESSION_LIST_WIDTH, height, content_h).scroll_id("chat.session_list");

    if sessions.is_empty() {
        list = list.push(
            text("No conversations yet.")
                .font_size(13.0)
                .foreground(palette.text_muted)
                .pad(14.0),
        );
        return list
            .width(SESSION_LIST_WIDTH)
            .background(palette.sidebar_bg);
    }

    let mut col = VStack::new(2.0);
    for session in sessions {
        let is_active = active == Some(session.id.as_str());
        col = col.push(session_row(
            session,
            is_active,
            palette,
            Rc::clone(&on_select),
        ));
    }
    list.push(col.pad(8.0))
        .width(SESSION_LIST_WIDTH)
        .background(palette.sidebar_bg)
}

/// One session row: title, with an unread dot and a pin marker when set. Selectable and clickable.
fn session_row(
    session: &SessionSummary,
    active: bool,
    palette: Palette,
    on_select: Rc<dyn Fn(String)>,
) -> impl View {
    let fg = if active { palette.accent } else { palette.text };
    let bg = if active {
        palette.selected_bg
    } else {
        palette.sidebar_bg
    };
    let id = session.id.clone();

    let mut row = HStack::new(8.0);
    if session.unread {
        row = row.push(dot(7.0).background(palette.accent));
    }
    row = row.push(
        text(session.display_title())
            .font_size(13.0)
            .foreground(fg)
            .max_lines(1)
            .ellipsis(),
    );
    if session.pinned {
        row = row.push(text("pin").font_size(10.0).foreground(palette.text_muted));
    }

    row.align_items(CrossAlign::Center)
        .fill_width()
        .pad_xy(12.0, 10.0)
        .rounded(8.0)
        .background(bg)
        .selected(active)
        .role(SemanticsRoleTag::ListItem)
        .a11y_label(session.display_title())
        .on_click(move || on_select(id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;
    use std::cell::RefCell;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: SESSION_LIST_WIDTH,
            max_height: 500.0,
        })
    }

    fn sessions() -> Vec<SessionSummary> {
        vec![
            SessionSummary {
                id: "a".into(),
                title: Some("Deploy plan".into()),
                preview: None,
                message_count: 5,
                pinned: true,
                unread: false,
                last_active: 2,
            },
            SessionSummary {
                id: "b".into(),
                title: Some("Bug triage".into()),
                preview: None,
                message_count: 2,
                pinned: false,
                unread: true,
                last_active: 1,
            },
        ]
    }

    #[test]
    fn empty_list_shows_a_hint() {
        let mut s = scene();
        let frame = s.render(session_list(&[], None, 500.0, Palette::dark(), |_| {}));
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label.contains("No conversations")));
    }

    #[test]
    fn renders_a_row_per_session_with_titles() {
        let list = sessions();
        let mut s = scene();
        let frame = s.render(session_list(&list, None, 500.0, Palette::dark(), |_| {}));
        assert!(frame.semantics.iter().any(|n| n.label == "Deploy plan"));
        assert!(frame.semantics.iter().any(|n| n.label == "Bug triage"));
    }

    #[test]
    fn the_active_session_is_marked_selected() {
        let list = sessions();
        let mut s = scene();
        let frame = s.render(session_list(
            &list,
            Some("b"),
            500.0,
            Palette::dark(),
            |_| {},
        ));
        let active = frame
            .get_by_label("Bug triage")
            .expect("active session should expose a semantic node");
        assert_eq!(active.state.selected, Some(true));
        let other = frame
            .get_by_label("Deploy plan")
            .expect("other session node");
        assert_ne!(
            other.state.selected,
            Some(true),
            "only the active row is selected"
        );
    }

    #[test]
    fn clicking_a_row_reports_its_session_id() {
        let picked: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&picked);
        let list = sessions();
        let mut s = scene();
        s.render_with(move || {
            let sink = Rc::clone(&sink);
            session_list(&list, None, 500.0, Palette::dark(), move |id| {
                *sink.borrow_mut() = Some(id)
            })
        });
        assert!(s.click_label_action("Deploy plan"));
        assert_eq!(picked.borrow().as_deref(), Some("a"));
    }
}
