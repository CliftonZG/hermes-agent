//! Settings area — profiles, appearance, and app configuration.
//!
//! Ported incrementally from the Electron settings surface. This increment lands the Appearance
//! section with a working Dark/Light theme toggle bound to the app's theme mode, plus the pane
//! scaffold (sectioned layout) the remaining settings groups will slot into.

use astra::prelude::*;

use crate::features::area_heading;
use crate::theme::{Mode, Palette};

pub const AREA_LABEL: &str = "Settings";

/// Stateless entry for the shell dispatcher (before the app binds its settings signals).
#[must_use]
pub fn view(palette: Palette) -> impl View {
    VStack::new(16.0)
        .push(area_heading(
            AREA_LABEL,
            "Profiles, appearance, and application preferences.",
            palette,
        ))
        .push(section(
            "Appearance",
            appearance_placeholder(palette),
            palette,
        ))
        .fill_max_size()
}

/// The live settings view. `mode` is the current theme mode; `on_toggle_theme` flips it.
#[must_use]
pub fn settings_view(
    mode: Mode,
    palette: Palette,
    on_toggle_theme: impl Fn() + 'static,
) -> impl View {
    VStack::new(16.0)
        .push(area_heading(
            AREA_LABEL,
            "Profiles, appearance, and application preferences.",
            palette,
        ))
        .push(section(
            "Appearance",
            theme_row(mode, palette, on_toggle_theme),
            palette,
        ))
        .fill_max_size()
}

/// A titled settings section card.
fn section(title: &str, body: impl View + 'static, palette: Palette) -> impl View {
    VStack::new(10.0)
        .push(
            text(title)
                .font_size(16.0)
                .semibold()
                .foreground(palette.text),
        )
        .push(body)
        .pad(16.0)
        .rounded(10.0)
        .background(palette.surface_bg)
        .border(1.0, palette.border)
}

/// The theme toggle row: a label and a switch reflecting dark mode.
fn theme_row(mode: Mode, palette: Palette, on_toggle_theme: impl Fn() + 'static) -> impl View {
    let is_dark = matches!(mode, Mode::Dark);
    HStack::new(12.0)
        .push(
            text("Theme")
                .font_size(14.0)
                .foreground(palette.text)
                .fill_width(),
        )
        .push(
            switch("Dark theme", is_dark)
                .a11y_label("Dark theme")
                .on_click(on_toggle_theme),
        )
        .align_items(CrossAlign::Center)
        .fill_width()
}

/// Placeholder body for the stateless `view` (no live mode to reflect).
fn appearance_placeholder(palette: Palette) -> impl View {
    text("Theme and accent settings.")
        .font_size(14.0)
        .foreground(palette.text_muted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: 800.0,
            max_height: 600.0,
        })
    }

    #[test]
    fn shows_the_appearance_section_with_a_theme_toggle() {
        let mut s = scene();
        let frame = s.render(settings_view(Mode::Dark, Palette::dark(), || {}));
        assert!(frame.semantics.iter().any(|n| n.label == "Settings"));
        assert!(
            frame.semantics.iter().any(|n| n.label == "Dark theme"),
            "appearance section should expose the Dark theme toggle"
        );
    }

    #[test]
    fn toggling_the_theme_switch_fires_the_callback() {
        let toggled = Rc::new(RefCell::new(0u32));
        let sink = Rc::clone(&toggled);
        let mut s = scene();
        s.render_with(move || {
            let sink = Rc::clone(&sink);
            settings_view(Mode::Dark, Palette::dark(), move || *sink.borrow_mut() += 1)
        });
        assert!(s.click_label_action("Dark theme"));
        assert_eq!(*toggled.borrow(), 1);
    }
}
