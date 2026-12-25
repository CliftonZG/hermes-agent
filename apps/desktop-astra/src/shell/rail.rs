//! The icon rail at the window edge: the Hermes mark, one button per destination, the theme
//! switch and a status dot. Pure function of its inputs; selection goes through `on_select`.

use std::rc::Rc;

use astra::prelude::*;

use crate::design::{Mode, Theme};
use crate::shell::nav::Destination;
use crate::ui::{node, rgba, status_dot, Tone};

/// What the status dot at the foot of the rail says.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub tone: Tone,
    pub label: String,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            tone: Tone::Busy,
            label: "Starting Hermes".into(),
        }
    }
}

fn mark(th: Theme) -> impl View {
    let letter = if th.t.display_face {
        node(
            text("H")
                .font_size(22.0)
                .foreground(rgba(th.c.on_brand))
                .font_family("display"),
        )
    } else {
        node(
            text("H")
                .font_size(18.0)
                .bold()
                .foreground(rgba(th.c.on_brand)),
        )
    };
    HStack::new(0.0)
        .push(letter)
        .size(36.0, 36.0)
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .rounded(th.r.panel)
        .background(rgba(th.c.brand))
        .a11y_label("Hermes")
}

fn item(
    dest: Destination,
    active: bool,
    th: Theme,
    on_select: Rc<dyn Fn(Destination)>,
) -> impl View {
    let ink = if active {
        th.c.rail_ink_selected
    } else {
        th.c.rail_ink
    };
    let tile = HStack::new(0.0)
        .push(icon(dest.icon(), th.s.rail_glyph).foreground(rgba(ink)))
        .size(th.s.rail_button, th.s.rail_button - 6.0)
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .rounded(th.r.panel)
        .background(rgba(if active {
            th.c.rail_fill_selected
        } else {
            th.c.rail_fill_hover.alpha(0.0)
        }))
        .hover_background(rgba(if active {
            th.c.rail_fill_selected
        } else {
            th.c.rail_fill_hover
        }));
    VStack::new(4.0)
        .push(tile)
        .push(text(dest.caption()).font_size(10.5).foreground(rgba(ink)))
        .align_items(CrossAlign::Center)
        .width(th.s.rail)
        .selected(active)
        .role(SemanticsRoleTag::Button)
        .a11y_label(dest.label())
        .on_click(move || on_select(dest))
}

#[must_use]
pub fn rail(
    current: Destination,
    th: Theme,
    status: &Status,
    on_select: impl Fn(Destination) + 'static,
    on_toggle_mode: impl Fn() + 'static,
) -> impl View {
    let on_select: Rc<dyn Fn(Destination)> = Rc::new(on_select);
    let mut column = VStack::new(14.0)
        .push(mark(th))
        .push(box_view().size(1.0, 6.0));
    for dest in Destination::ALL {
        column = column.push(item(dest, dest == current, th, Rc::clone(&on_select)));
    }
    let (glyph, label) = match th.mode {
        Mode::Dark => ("sun", "Switch to light mode"),
        Mode::Light => ("moon", "Switch to dark mode"),
    };
    column
        .push(spacer())
        .push(crate::ui::icon_btn(glyph, label, 34.0, th, on_toggle_mode))
        .push(
            HStack::new(0.0)
                .push(status_dot(status.tone, th))
                .size(20.0, 20.0)
                .align_items(CrossAlign::Center)
                .justify_content(MainJustify::Center)
                .role(SemanticsRoleTag::Text)
                .a11y_label(status.label.clone()),
        )
        .align_items(CrossAlign::Center)
        .width(th.s.rail)
        .fill_height()
        .pad_xy(0.0, 16.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;
    use std::cell::RefCell;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: 80.0,
            max_height: 700.0,
        })
    }

    #[test]
    fn every_destination_is_a_labeled_button_that_reports_itself() {
        let picked: Rc<RefCell<Option<Destination>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&picked);
        let mut s = scene();
        s.render(rail(
            Destination::Chat,
            Theme::portal_dark(),
            &Status::default(),
            move |d| *sink.borrow_mut() = Some(d),
            || {},
        ));
        for dest in Destination::ALL {
            assert!(s.click_label_action(dest.label()), "{dest:?}");
            assert_eq!(*picked.borrow(), Some(dest));
        }
    }

    #[test]
    fn the_active_destination_is_selected_for_accessibility() {
        let mut s = scene();
        let frame = s.render(rail(
            Destination::Settings,
            Theme::portal_dark(),
            &Status::default(),
            |_| {},
            || {},
        ));
        let node = frame.get_by_label("Settings").unwrap();
        assert_eq!(node.state.selected, Some(true));
        assert!(frame.get_by_label("Starting Hermes").is_some());
    }

    #[test]
    fn the_mode_button_offers_the_other_mode() {
        let flipped = Rc::new(RefCell::new(false));
        let sink = Rc::clone(&flipped);
        let mut s = scene();
        s.render(rail(
            Destination::Chat,
            Theme::portal_dark(),
            &Status::default(),
            |_| {},
            move || *sink.borrow_mut() = true,
        ));
        assert!(s.click_label_action("Switch to light mode"));
        assert!(*flipped.borrow());
    }
}
