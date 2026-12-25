//! Hermes design tokens, mapped onto Astra's palette.
//!
//! The Electron app carries a large CSS design system (`src/themes/`). This module ports the
//! subset the native UI needs as a flat, typed palette so views reference named roles
//! (`palette().sidebar_bg`) instead of raw colors. Astra's [`ThemeTokens`] holds only
//! background/surface/foreground/accent; everything else lives here and is passed explicitly.
//!
//! Colors are stored as `[f32; 4]` RGBA because that is what Astra's `.background()`,
//! `.foreground()`, and `.border()` modifiers take.

use astra::prelude::{Color, ThemeTokens};

/// Hermes' signature accent (`#0053fd`), used for primary actions and selection.
pub const HERMES_BLUE: [f32; 4] = [
    0x00 as f32 / 255.0,
    0x53 as f32 / 255.0,
    0xfd as f32 / 255.0,
    1.0,
];

/// A named Hermes color palette for one theme mode. Fields are the UI roles the shell and
/// feature views paint with; add a role here rather than hardcoding a color in a view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Window background behind everything.
    pub window_bg: [f32; 4],
    /// Left navigation rail background.
    pub sidebar_bg: [f32; 4],
    /// Raised surface (cards, the content pane, composer).
    pub surface_bg: [f32; 4],
    /// Hover/selection wash on a nav item or list row.
    pub hover_bg: [f32; 4],
    /// Selected nav item / active row background.
    pub selected_bg: [f32; 4],
    /// Primary text.
    pub text: [f32; 4],
    /// Secondary / muted text (timestamps, captions).
    pub text_muted: [f32; 4],
    /// Hairline borders and dividers.
    pub border: [f32; 4],
    /// Accent (primary buttons, focus ring, selection bar).
    pub accent: [f32; 4],
    /// Positive / success (connected, ready).
    pub success: [f32; 4],
    /// Warning (degraded, loading).
    pub warning: [f32; 4],
    /// Danger / error (disconnected, destructive).
    pub danger: [f32; 4],
}

impl Palette {
    /// The dark palette — Hermes ships dark-first.
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            window_bg: [0.055, 0.063, 0.078, 1.0],
            sidebar_bg: [0.082, 0.090, 0.110, 1.0],
            surface_bg: [0.110, 0.122, 0.145, 1.0],
            hover_bg: [0.160, 0.176, 0.204, 1.0],
            selected_bg: [0.180, 0.235, 0.345, 1.0],
            text: [0.925, 0.937, 0.957, 1.0],
            text_muted: [0.584, 0.616, 0.667, 1.0],
            border: [0.200, 0.220, 0.255, 1.0],
            accent: HERMES_BLUE,
            success: [0.180, 0.627, 0.263, 1.0],
            warning: [1.000, 0.416, 0.000, 1.0],
            danger: [1.000, 0.027, 0.227, 1.0],
        }
    }

    /// The light palette.
    #[must_use]
    pub const fn light() -> Self {
        Self {
            window_bg: [0.965, 0.969, 0.976, 1.0],
            sidebar_bg: [0.925, 0.933, 0.945, 1.0],
            surface_bg: [1.000, 1.000, 1.000, 1.0],
            hover_bg: [0.898, 0.914, 0.941, 1.0],
            selected_bg: [0.804, 0.863, 0.976, 1.0],
            text: [0.102, 0.122, 0.149, 1.0],
            text_muted: [0.400, 0.435, 0.478, 1.0],
            border: [0.851, 0.867, 0.890, 1.0],
            accent: HERMES_BLUE,
            success: [0.133, 0.545, 0.200, 1.0],
            warning: [0.800, 0.333, 0.000, 1.0],
            danger: [0.820, 0.020, 0.180, 1.0],
        }
    }

    /// Astra's coarse theme tokens derived from this palette, for `AstraApp::new`.
    ///
    /// Not yet wired into the binary: `run_app` currently takes only a `dark_mode` bool, so the
    /// full token mapping is consumed once the app constructs its own `AstraApp` (theme-switching
    /// increment). Covered by tests meanwhile.
    #[allow(dead_code)]
    #[must_use]
    pub fn to_tokens(self) -> ThemeTokens {
        let c = |a: [f32; 4]| Color::rgba(a[0], a[1], a[2], a[3]);
        let mut tokens = if self.window_bg[0] < 0.5 {
            ThemeTokens::dark()
        } else {
            ThemeTokens::light()
        };
        tokens.background = c(self.window_bg);
        tokens.surface = c(self.surface_bg);
        tokens.foreground = c(self.text);
        tokens.accent = c(self.accent);
        tokens
    }
}

/// Which theme mode the app is in. `Light` is selectable in tests and by the theme-switching
/// increment; the binary currently boots dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Mode {
    Dark,
    Light,
}

impl Mode {
    /// The palette for this mode.
    #[must_use]
    pub const fn palette(self) -> Palette {
        match self {
            Mode::Dark => Palette::dark(),
            Mode::Light => Palette::light(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_differ_on_every_surface_role() {
        let d = Palette::dark();
        let l = Palette::light();
        assert_ne!(d.window_bg, l.window_bg);
        assert_ne!(d.sidebar_bg, l.sidebar_bg);
        assert_ne!(d.surface_bg, l.surface_bg);
        assert_ne!(d.text, l.text);
    }

    #[test]
    fn accent_is_hermes_blue_in_both_modes() {
        assert_eq!(Palette::dark().accent, HERMES_BLUE);
        assert_eq!(Palette::light().accent, HERMES_BLUE);
    }

    #[test]
    fn tokens_track_the_palette_mode() {
        let dark = Palette::dark().to_tokens();
        assert!(
            dark.background.r < 0.5,
            "dark window background should be dark"
        );
        let light = Palette::light().to_tokens();
        assert!(
            light.background.r > 0.5,
            "light window background should be light"
        );
    }

    #[test]
    fn mode_selects_the_matching_palette() {
        assert_eq!(Mode::Dark.palette(), Palette::dark());
        assert_eq!(Mode::Light.palette(), Palette::light());
    }
}
