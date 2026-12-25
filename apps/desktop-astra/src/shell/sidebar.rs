//! The left navigation rail.
//!
//! Renders one row per [`Destination`], highlighting the active one. Selection is reported through
//! an `on_select` callback the shell supplies (which updates its reactive nav signal). The sidebar
//! is otherwise a pure function of (current selection, palette).

use std::rc::Rc;

use astra::prelude::*;

use crate::shell::nav::Destination;
use crate::theme::Palette;

/// Fixed width of the navigation rail, in logical pixels.
pub const SIDEBAR_WIDTH: f32 = 220.0;

/// Build the sidebar for `current` selection under `palette`. `on_select` fires with the clicked
/// destination. The active row gets the selected background and accent text and is marked
/// `selected(true)` (surfaced as aria-selected after the astra-ui semantics fix).
#[must_use]
pub fn sidebar(
    current: Destination,
    palette: Palette,
    on_select: impl Fn(Destination) + 'static,
) -> impl View {
    let on_select: Rc<dyn Fn(Destination)> = Rc::new(on_select);
    let mut rail = VStack::new(4.0);

    rail = rail.push(
        text("Hermes")
            .font_size(18.0)
            .bold()
            .foreground(palette.text)
            .pad_xy(14.0, 16.0),
    );

    for dest in Destination::ALL {
        rail = rail.push(nav_row(
            dest,
            dest == current,
            palette,
            Rc::clone(&on_select),
        ));
    }

    rail.fill_height()
        .width(SIDEBAR_WIDTH)
        .background(palette.sidebar_bg)
        .pad(8.0)
}

/// One sidebar row: glyph + label, selectable and clickable.
fn nav_row(
    dest: Destination,
    active: bool,
    palette: Palette,
    on_select: Rc<dyn Fn(Destination)>,
) -> impl View {
    let fg = if active { palette.accent } else { palette.text };
    let bg = if active {
        palette.selected_bg
    } else {
        palette.sidebar_bg
    };

    HStack::new(10.0)
        .push(
            text(dest.glyph())
                .font_size(14.0)
                .semibold()
                .foreground(fg)
                .width(18.0),
        )
        .push(text(dest.label()).font_size(14.0).foreground(fg))
        .align_items(CrossAlign::Center)
        .fill_width()
        .pad_xy(12.0, 10.0)
        .rounded(8.0)
        .background(bg)
        .selected(active)
        .role(SemanticsRoleTag::Button)
        .a11y_label(dest.label())
        .on_click(move || on_select(dest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;
    use std::cell::RefCell;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: SIDEBAR_WIDTH,
            max_height: 600.0,
        })
    }

    #[test]
    fn renders_a_hit_target_for_every_destination() {
        let mut s = scene();
        let frame = s.render(sidebar(Destination::Chat, Palette::dark(), |_| {}));
        assert!(
            frame.hit_targets.len() >= Destination::ALL.len(),
            "expected at least {} nav hit targets, got {}",
            Destination::ALL.len(),
            frame.hit_targets.len()
        );
    }

    #[test]
    fn clicking_a_row_reports_its_destination() {
        let picked: Rc<RefCell<Option<Destination>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&picked);
        let mut s = scene();
        s.render(sidebar(Destination::Chat, Palette::dark(), move |d| {
            *sink.borrow_mut() = Some(d)
        }));
        assert!(
            s.click_label_action(Destination::Models.label()),
            "the Models row's on_click handler should run"
        );
        assert_eq!(*picked.borrow(), Some(Destination::Models));
    }

    #[test]
    fn the_active_row_is_marked_selected_for_accessibility() {
        let mut s = scene();
        let frame = s.render(sidebar(Destination::Settings, Palette::dark(), |_| {}));
        let node = frame
            .get_by_label(Destination::Settings.label())
            .expect("the active destination should expose a semantic node by label");
        assert_eq!(
            node.state.selected,
            Some(true),
            "the active nav row should report aria-selected=true"
        );
    }
}
