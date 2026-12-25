//! The application shell: the persistent chrome around the active feature view.
//!
//! Layout is a horizontal split — the fixed-width [`sidebar`] rail on the left, the active
//! feature view filling the rest. The shell owns the navigation selection as a reactive signal;
//! clicking a sidebar row updates it and the content area swaps to the matching feature view.

pub mod nav;
pub mod sidebar;

use astra::prelude::*;

use crate::shell::nav::Destination;
use crate::shell::sidebar::{sidebar, Status};
use crate::theme::Palette;

/// Map a sidebar action id back to its [`Destination`], or `None` if it is not a nav action.
/// Reserved for deep-link / command-palette routing (action id → destination); the live sidebar
/// navigates through `on_select` closures directly.
#[allow(dead_code)]
#[must_use]
pub fn destination_for_action(action: &str) -> Option<Destination> {
    Destination::ALL
        .into_iter()
        .find(|d| d.action_id() == action)
}

/// Build the shell for a given `current` destination and `palette`, rendering `content` (the
/// active feature view) in the content area. `on_select` fires when a sidebar row is clicked.
///
/// A pure function of its inputs so it is directly testable with `TestScene`; the live app wires
/// the reactive selection signal into `on_select` in [`crate::app`].
#[must_use]
pub fn shell(
    current: Destination,
    palette: Palette,
    status: &Status,
    on_select: impl Fn(Destination) + 'static,
    content: impl View,
) -> impl View {
    HStack::new(0.0)
        .push(sidebar(current, palette, status, on_select))
        .push(
            container(content)
                .fill_max_size()
                .background(palette.surface_bg)
                .pad(24.0),
        )
        .fill_max_size()
        .background(palette.window_bg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;

    #[test]
    fn maps_every_nav_action_id_back_to_its_destination() {
        for dest in Destination::ALL {
            assert_eq!(destination_for_action(dest.action_id()), Some(dest));
        }
        assert_eq!(destination_for_action("not.a.nav.action"), None);
    }

    #[test]
    fn shell_renders_sidebar_and_content_together() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let picked: Rc<RefCell<Option<Destination>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&picked);
        let mut scene = TestScene::new(Constraints {
            max_width: 1000.0,
            max_height: 700.0,
        });
        let frame = scene.render(shell(
            Destination::Chat,
            Palette::dark(),
            &Status::default(),
            move |d| *sink.borrow_mut() = Some(d),
            text("CONTENT-MARKER"),
        ));
        // The content view is present…
        assert!(
            frame.semantics.iter().any(|n| n.label == "CONTENT-MARKER"),
            "content view should be mounted in the shell"
        );
        // …and the nav rows are live inside the shell.
        assert!(scene.click_label_action(Destination::Settings.label()));
        assert_eq!(*picked.borrow(), Some(Destination::Settings));
    }
}
