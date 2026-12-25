//! The token vocabulary every design system fills in, and every view reads.
//!
//! Views never hold a color literal or a magic size: they read a role from [`Theme`]. A design
//! system is one value of these types, built in Rust (`portal.rs`, `classic.rs`) or loaded from a
//! JSON file with the same field names (see `README.md` in this folder).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// An RGBA color, written as `#rrggbb` or `#rrggbbaa` in JSON.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba(pub [f32; 4]);

impl Rgba {
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0])
    }

    /// `#rrggbb` / `#rrggbbaa`.
    pub fn parse(hex: &str) -> Result<Self, String> {
        let digits = hex.trim().trim_start_matches('#');
        let byte = |i: usize| {
            u8::from_str_radix(digits.get(i..i + 2).unwrap_or("zz"), 16)
                .map_err(|_| format!("{hex:?} is not a #rrggbb or #rrggbbaa color"))
        };
        match digits.len() {
            6 | 8 => {
                let a = if digits.len() == 8 { byte(6)? } else { 255 };
                Ok(Self([
                    f32::from(byte(0)?) / 255.0,
                    f32::from(byte(2)?) / 255.0,
                    f32::from(byte(4)?) / 255.0,
                    f32::from(a) / 255.0,
                ]))
            }
            _ => Err(format!("{hex:?} is not a #rrggbb or #rrggbbaa color")),
        }
    }

    /// This color at `alpha` (CSS `color-mix(in srgb, c a%, transparent)`).
    #[must_use]
    pub const fn alpha(self, alpha: f32) -> Self {
        let [r, g, b, _] = self.0;
        Self([r, g, b, alpha])
    }

    /// `self` mixed toward `other` by `t` (0 = self, 1 = other), opaque.
    #[must_use]
    pub fn mix(self, other: Self, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Self([
            m(self.0[0], other.0[0]),
            m(self.0[1], other.0[1]),
            m(self.0[2], other.0[2]),
            m(self.0[3], other.0[3]),
        ])
    }

    fn hex(self) -> String {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let [r, g, b, a] = self.0;
        if c(a) == 255 {
            format!("#{:02x}{:02x}{:02x}", c(r), c(g), c(b))
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", c(r), c(g), c(b), c(a))
        }
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Color roles: what a color is for, never which hue it is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Colors {
    /// The window behind everything (rail and title band).
    pub canvas: Rgba,
    /// The chat list panel.
    pub sidebar: Rgba,
    /// The workspace frame the conversation and pages sit on.
    pub stage: Rgba,
    /// Grouped rows and settings cards on the stage.
    pub card: Rgba,
    /// Menus, popovers, dialogs: opaque.
    pub elevated: Rgba,
    /// The composer card.
    pub composer: Rgba,
    /// Text entry fill.
    pub field: Rgba,
    /// Secondary controls: rest, hover, pressed.
    pub control: Rgba,
    pub control_hover: Rgba,
    pub control_pressed: Rgba,
    /// List rows.
    pub row_hover: Rgba,
    pub row_selected: Rgba,
    /// The one brand gesture: primary fills, toggles, checked states.
    pub brand: Rgba,
    pub brand_hover: Rgba,
    /// Ink on a brand fill.
    pub on_brand: Rgba,
    /// Thin brand marks on the surfaces: links, rings, counts, the selected icon.
    pub brand_ink: Rgba,
    /// A tinted brand wash: selected chips and the info banner.
    pub brand_tint: Rgba,
    /// Text inks, strongest to quietest.
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub text_tertiary: Rgba,
    pub text_quaternary: Rgba,
    /// Strokes.
    pub hairline: Rgba,
    pub stroke_control: Rgba,
    pub stroke_field: Rgba,
    pub stroke_strong: Rgba,
    /// Status inks.
    pub online: Rgba,
    pub pending: Rgba,
    pub attention: Rgba,
    pub error: Rgba,
    /// Danger family.
    pub danger: Rgba,
    pub on_danger: Rgba,
    pub danger_tint: Rgba,
    pub danger_stroke: Rgba,
    pub danger_text: Rgba,
    /// Badges: fill and ink per tone.
    pub badge_ok_fill: Rgba,
    pub badge_ok_ink: Rgba,
    pub badge_warn_fill: Rgba,
    pub badge_warn_ink: Rgba,
    pub badge_error_fill: Rgba,
    pub badge_error_ink: Rgba,
    pub badge_neutral_fill: Rgba,
    pub badge_neutral_ink: Rgba,
    /// The person's own messages.
    pub user_bubble: Rgba,
    pub user_bubble_stroke: Rgba,
    /// Code fences and logs.
    pub code: Rgba,
    /// The composer's send button.
    pub cta: Rgba,
    pub on_cta: Rgba,
    /// Keyboard hint caps.
    pub keycap: Rgba,
    pub keycap_stroke: Rgba,
    /// The navigation rail's glyphs and their fills.
    pub rail_ink: Rgba,
    pub rail_ink_selected: Rgba,
    pub rail_fill_hover: Rgba,
    pub rail_fill_selected: Rgba,
    /// Drop shadow ink for floating surfaces.
    pub shadow: Rgba,
}

/// The type scale in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TypeScale {
    /// Page titles (display face).
    pub display_xl: f32,
    /// Empty-state headlines (display face).
    pub display_lg: f32,
    /// Panel and dialog titles (display face).
    pub display_sm: f32,
    /// Section headings inside a page.
    pub section: f32,
    /// Body and UI text.
    pub body: f32,
    /// Conversation text (Electron's 110% chat size).
    pub chat: f32,
    /// Composer input.
    pub composer: f32,
    /// Secondary lines, captions, row meta.
    pub meta: f32,
    /// Keycaps and tiny labels.
    pub micro: f32,
    /// Line height as a multiple of the size.
    pub line: f32,
    /// Whether display text should use the display face (a design system may not ship one).
    pub display_face: bool,
}

/// Corner radii by role.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Radii {
    pub chip: f32,
    pub control: f32,
    pub card: f32,
    pub surface: f32,
    pub floating: f32,
    pub panel: f32,
    pub composer: f32,
    pub frame: f32,
    pub round: f32,
}

/// Layout metrics.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Space {
    /// Width of the icon rail at the window edge.
    pub rail: f32,
    /// Rail button and glyph sizes.
    pub rail_button: f32,
    pub rail_glyph: f32,
    /// Width of the chat list panel.
    pub panel: f32,
    /// Gap between the window edge and the workspace frame.
    pub frame_inset: f32,
    /// Max width of the conversation column and of page bodies.
    pub conversation: f32,
    pub page: f32,
    /// Page side padding and top.
    pub page_inset: f32,
    pub page_top: f32,
    /// Vertical rhythm between page sections.
    pub rhythm: f32,
    /// Standard row and control heights.
    pub row: f32,
    pub control: f32,
}

/// Font files for a design system. Paths are read at startup; `None` keeps the system face.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FontFiles {
    /// A sans for body text. A variable font is rendered at `sans_weights` (regular, medium, bold).
    pub sans: Option<String>,
    pub sans_weights: Option<[f32; 3]>,
    /// A display face for titles, at `display_weight`.
    pub display: Option<String>,
    pub display_weight: Option<f32>,
}
