//! The left navigation rail.
//!
//! The brand, one row per [`Destination`] with its icon and shortcut, and a status block at the
//! bottom showing whether the backend is up and what the local runtime is doing. Selection is
//! reported through an `on_select` callback the shell supplies; the sidebar is otherwise a pure
//! function of its inputs.

use std::rc::Rc;

use astra::prelude::*;

use crate::shell::nav::Destination;
use crate::theme::Palette;
use crate::ui::{status_dot, Tone};

/// Fixed width of the navigation rail, in logical pixels.
pub const SIDEBAR_WIDTH: f32 = 220.0;

/// What the status block at the bottom of the rail says.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub tone: Tone,
    pub headline: String,
    pub detail: String,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            tone: Tone::Busy,
            headline: "Starting…".into(),
            detail: String::new(),
        }
    }
}

/// Build the sidebar for `current` selection under `palette`. `on_select` fires with the clicked
/// destination. The active row gets the selected background and accent text and is marked
/// `selected(true)` (surfaced as aria-selected).
#[must_use]
pub fn sidebar(
    current: Destination,
    palette: Palette,
    status: &Status,
    on_select: impl Fn(Destination) + 'static,
) -> impl View {
    let on_select: Rc<dyn Fn(Destination)> = Rc::new(on_select);
    let mut rail = VStack::new(4.0);

    rail = rail.push(
        HStack::new(10.0)
            .push(icon("sparkles", 18.0).foreground(palette.accent))
            .push(
                text("Hermes")
                    .font_size(18.0)
                    .bold()
                    .foreground(palette.text),
            )
            .align_items(CrossAlign::Center)
            .pad_xy(12.0, 16.0),
    );

    for dest in Destination::ALL {
        rail = rail.push(nav_row(
            dest,
            dest == current,
            palette,
            Rc::clone(&on_select),
        ));
    }

    rail.push(spacer())
        .push(status_block(status, palette))
        .fill_height()
        .width(SIDEBAR_WIDTH)
        .background(palette.sidebar_bg)
        .pad(8.0)
}

fn status_block(status: &Status, palette: Palette) -> impl View {
    let mut column = VStack::new(4.0).push(
        HStack::new(8.0)
            .push(status_dot(status.tone, palette))
            .push(
                text(status.headline.clone())
                    .font_size(12.0)
                    .semibold()
                    .foreground(palette.text),
            )
            .align_items(CrossAlign::Center),
    );
    if !status.detail.is_empty() {
        column = column.push(
            text(status.detail.clone())
                .font_size(11.0)
                .foreground(palette.text_muted)
                .wrap(true)
                .max_size(SIDEBAR_WIDTH - 40.0, 60.0),
        );
    }
    column
        .width(SIDEBAR_WIDTH - 16.0)
        .pad(12.0)
        .rounded(10.0)
        .background(palette.surface_bg)
        .a11y_label(format!("{} {}", status.headline, status.detail))
}

/// One sidebar row: icon, label and shortcut; selectable and clickable.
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
        .push(icon(dest.icon(), 16.0).foreground(fg))
        .push(text(dest.label()).font_size(14.0).foreground(fg))
        .push(spacer())
        .push(
            text(dest.shortcut())
                .font_size(11.0)
                .foreground(palette.text_muted),
        )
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
        let frame = s.render(sidebar(
            Destination::Chat,
            Palette::dark(),
            &Status::default(),
            |_| {},
        ));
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
        s.render(sidebar(
            Destination::Chat,
            Palette::dark(),
            &Status::default(),
            move |d| *sink.borrow_mut() = Some(d),
        ));
        assert!(
            s.click_label_action(Destination::Models.label()),
            "the Models row's on_click handler should run"
        );
        assert_eq!(*picked.borrow(), Some(Destination::Models));
    }

    #[test]
    fn the_active_row_is_marked_selected_for_accessibility() {
        let mut s = scene();
        let frame = s.render(sidebar(
            Destination::Settings,
            Palette::dark(),
            &Status::default(),
            |_| {},
        ));
        let node = frame
            .get_by_label(Destination::Settings.label())
            .expect("the active destination should expose a semantic node by label");
        assert_eq!(
            node.state.selected,
            Some(true),
            "the active nav row should report aria-selected=true"
        );
    }

    #[test]
    fn the_status_block_reads_out_the_runtime_state() {
        let mut s = scene();
        let status = Status {
            tone: Tone::Good,
            headline: "Local server running".into(),
            detail: "mirai uzu".into(),
        };
        let frame = s.render(sidebar(Destination::Chat, Palette::dark(), &status, |_| {}));
        assert!(frame
            .get_by_label("Local server running mirai uzu")
            .is_some());
    }
}
