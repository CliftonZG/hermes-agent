//! Settings area — profiles, appearance, and app configuration.
//!
//! Ported incrementally from the Electron settings surface. This increment lands the Appearance
//! section with a working Dark/Light theme toggle bound to the app's theme mode, plus the pane
//! scaffold (sectioned layout) the remaining settings groups will slot into.

use astra::prelude::*;

use crate::features::area_heading;
use crate::theme::{Mode, Palette};

pub const AREA_LABEL: &str = "Settings";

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
            theme_row(mode, on_toggle_theme),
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

/// The theme toggle row. The `switch` widget renders its own track AND the "Dark theme" label, so
/// it stands alone — an explicit width gives its track + label room to paint (a zero/!fixed width
/// collapses the control, which is why it was invisible in a real frame).
fn theme_row(mode: Mode, on_toggle_theme: impl Fn() + 'static) -> impl View {
    let is_dark = matches!(mode, Mode::Dark);
    HStack::new(0.0)
        .push(
            switch("Dark theme", is_dark)
                .a11y_label("Dark theme")
                .on_click(on_toggle_theme)
                .width(200.0)
                .height(28.0),
        )
        .fill_width()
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

    #[test]
    fn toggling_keeps_the_label_full_contrast_across_reconciles() {
        use astra::render::DrawCommand;
        use std::cell::Cell;
        use std::rc::Rc;

        // Mirror the live toggle path: a mode signal drives the palette AND the applied theme, and
        // the switch toggles the signal. Then reconcile (not remount) and assert the label color
        // tracks the new theme instead of going stale (the "label turns gray on toggle" report).
        let dark = Rc::new(Cell::new(true));
        let d = Rc::clone(&dark);
        let mut s = TestScene::new(Constraints {
            max_width: 700.,
            max_height: 200.,
        });

        let build = move || {
            let mode = if d.get() { Mode::Dark } else { Mode::Light };
            let palette = mode.palette();
            let d2 = Rc::clone(&d);
            settings_view(mode, palette, move || d2.set(!d2.get()))
        };

        // Frame 1: dark. Apply the dark theme as the live app does before building.
        s.host.set_theme(Palette::dark().to_tokens());
        s.render_with(build.clone());

        // Toggle via the switch (flips the signal to light).
        assert!(s.click_label_action("Dark theme"));

        // Frame 2: the live app applies the now-current mode's theme, then rebuilds.
        s.host.set_theme(Palette::light().to_tokens());
        let frame = s.render_with(build);

        let label = frame.display_list.commands.iter().find_map(|c| match c {
            DrawCommand::AlignedTextRun { text, color, .. } if text == "Dark theme" => Some(*color),
            _ => None,
        });
        let label = label.expect("label should paint");
        let expected = Palette::light().text;
        assert!(
            (label.r - expected[0]).abs() < 0.02 && (label.g - expected[1]).abs() < 0.02,
            "after toggling, the label color {label:?} should match the light theme text {expected:?}, not a stale value"
        );
    }

    #[test]
    fn the_theme_switch_actually_paints() {
        // Regression: the switch was present in the semantics tree but collapsed to zero size, so
        // it painted nothing (caught only by eye on a real GPU frame). Assert the rendered frame
        // emits draw commands and that the switch's hit target has a non-zero size.
        let mut s = scene();
        let frame = s.render(settings_view(Mode::Dark, Palette::dark(), || {}));
        assert!(
            !frame.display_list.commands.is_empty(),
            "the settings frame should paint something"
        );
        let switch_target = frame
            .hit_targets
            .iter()
            .find(|t| t.action.is_some())
            .expect("the switch should have a hit target");
        assert!(
            switch_target.rect.width >= 40.0 && switch_target.rect.height >= 20.0,
            "the switch must be laid out large enough to render its 42x22 track, got {:?}",
            switch_target.rect
        );
    }
}
