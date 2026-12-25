//! The application shell, laid out like the Hermes desktop: the icon [`rail`] on the window
//! canvas, an optional panel (the chat list), and the workspace frame, a rounded stage inset from
//! the window edge that holds the active destination.

pub mod nav;
pub mod rail;

use astra::prelude::*;
use astra::widgets::ViewNode;

use crate::app::AppState;
use crate::design::Theme;
use crate::shell::nav::Destination;
use crate::shell::rail::{rail, Status};
use crate::ui::rgba;

/// Map a menu action id back to its [`Destination`], or `None` if it is not a nav action.
#[allow(dead_code)]
#[must_use]
pub fn destination_for_action(action: &str) -> Option<Destination> {
    Destination::ALL
        .into_iter()
        .find(|d| d.action_id() == action)
}

/// The inner size of the workspace frame for a window of `size`.
#[must_use]
pub fn frame_size(size: (f32, f32), with_panel: bool, th: Theme) -> (f32, f32) {
    let panel = if with_panel { th.s.panel } else { 0.0 };
    (
        (size.0 - th.s.rail - panel - th.s.frame_inset).max(360.0),
        (size.1 - 2.0 * th.s.frame_inset).max(320.0),
    )
}

#[must_use]
pub fn shell(
    state: AppState,
    current: Destination,
    th: Theme,
    status: &Status,
    panel: Option<ViewNode>,
    content: ViewNode,
    size: (f32, f32),
) -> impl View {
    let (fw, fh) = frame_size(size, panel.is_some(), th);
    let selected = state.destination;
    let mut row = HStack::new(0.0).push(rail(
        current,
        th,
        status,
        move |picked| selected.set(picked),
        move || state.toggle_theme(),
    ));
    if let Some(panel) = panel {
        row = row.push(panel);
    }
    row.push(
        container(content)
            .size(fw, fh)
            .rounded(th.r.frame)
            .background(rgba(th.c.stage))
            .border(1.0, rgba(th.c.hairline))
            .shadow(24.0, rgba(th.c.shadow.alpha(th.c.shadow.0[3] * 0.5))),
    )
    .align_items(CrossAlign::Center)
    .size(size.0, size.1)
    .background(rgba(th.c.canvas))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_every_nav_action_id_back_to_its_destination() {
        for dest in Destination::ALL {
            assert_eq!(destination_for_action(dest.action_id()), Some(dest));
        }
        assert_eq!(destination_for_action("not.a.nav.action"), None);
    }

    #[test]
    fn the_frame_fills_what_the_rail_and_panel_leave() {
        let th = Theme::portal_dark();
        let (w, h) = frame_size((1200.0, 800.0), true, th);
        assert_eq!(w, 1200.0 - th.s.rail - th.s.panel - th.s.frame_inset);
        assert_eq!(h, 800.0 - 2.0 * th.s.frame_inset);
    }
}
