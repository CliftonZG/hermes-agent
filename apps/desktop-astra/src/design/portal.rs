//! "Hermes Portal": the Electron desktop's redesign language, ported from
//! `apps/desktop/src/app/redesign/tokens/` (raw.css, color.css, type.css, shape.css, space.css)
//! and `apps/desktop/DESIGN.md`.
//!
//! One navy family layered canvas → panels → stage → cards, one brand blue (#0000F2) for primary
//! actions, Oswald Light for names and titles over Mona Sans, radius by role. CSS `color-mix`
//! values are flattened here to the colors they produce over their usual surface.

use super::tokens::{Colors, FontFiles, Radii, Rgba, Space, TypeScale};
use super::{Accent, BuiltinFonts, DesignSystem};

const WHITE: Rgba = Rgba::rgb(0xf2, 0xf2, 0xf2);
const PURE_WHITE: Rgba = Rgba::rgb(0xff, 0xff, 0xff);
const BLACK: Rgba = Rgba::rgb(0, 0, 0);
const BLUE: Rgba = Rgba::rgb(0x00, 0x00, 0xf2);
const BLUE_INK_DARK: Rgba = Rgba::rgb(0x85, 0x85, 0xff);
const DANGER: Rgba = Rgba::rgb(0xa2, 0x2a, 0x20);

/// Dark mode ink: the foreground (#f2f2f2) at an alpha.
const fn ink_dark(alpha: f32) -> Rgba {
    WHITE.alpha(alpha)
}

/// Light mode ink: the foreground (#171719) at an alpha.
const fn ink_light(alpha: f32) -> Rgba {
    Rgba::rgb(0x17, 0x17, 0x19).alpha(alpha)
}

fn dark() -> Colors {
    let composer = Rgba::rgb(0x1a, 0x1a, 0x31);
    Colors {
        canvas: Rgba::rgb(0x0a, 0x0a, 0x1a),
        sidebar: Rgba::rgb(0x0d, 0x0d, 0x20),
        stage: Rgba::rgb(0x10, 0x10, 0x26),
        card: Rgba::rgb(0x17, 0x17, 0x30),
        elevated: Rgba::rgb(0x0d, 0x0d, 0x1e),
        composer,
        field: ink_dark(0.04),
        control: ink_dark(0.05),
        control_hover: ink_dark(0.08),
        control_pressed: ink_dark(0.10),
        row_hover: ink_dark(0.07),
        row_selected: ink_dark(0.10),
        brand: BLUE,
        brand_hover: BLUE.mix(WHITE, 0.14),
        on_brand: WHITE,
        brand_ink: BLUE_INK_DARK,
        brand_tint: BLUE.alpha(0.25),
        text: WHITE,
        text_secondary: ink_dark(0.70),
        text_tertiary: ink_dark(0.64),
        text_quaternary: ink_dark(0.60),
        hairline: ink_dark(0.10),
        stroke_control: ink_dark(0.18),
        stroke_field: ink_dark(0.24),
        stroke_strong: ink_dark(0.28),
        online: Rgba::rgb(0x00, 0xf2, 0x79).alpha(0.6),
        pending: Rgba::rgb(0xf2, 0x79, 0x00),
        attention: Rgba::rgb(0xf2, 0xc2, 0x30),
        error: Rgba::rgb(0xcc, 0x8a, 0x84),
        danger: DANGER,
        on_danger: PURE_WHITE,
        danger_tint: DANGER.alpha(0.08),
        danger_stroke: DANGER.alpha(0.5),
        danger_text: Rgba::rgb(0xff, 0x73, 0x73),
        badge_ok_fill: Rgba::rgb(0x00, 0x7a, 0x3d),
        badge_ok_ink: PURE_WHITE,
        badge_warn_fill: Rgba::rgb(0x5c, 0x3b, 0x00),
        badge_warn_ink: Rgba::rgb(0xf2, 0xc2, 0x30),
        badge_error_fill: Rgba::rgb(0xb4, 0x23, 0x18),
        badge_error_ink: PURE_WHITE,
        badge_neutral_fill: Rgba::rgb(0x2b, 0x2b, 0x3d),
        badge_neutral_ink: Rgba::rgb(0xe8, 0xe8, 0xf0),
        user_bubble: Rgba::rgb(0x1c, 0x1c, 0x38),
        user_bubble_stroke: ink_dark(0.08),
        code: Rgba::rgb(0x0a, 0x0a, 0x1c),
        cta: ink_dark(0.90),
        on_cta: composer,
        keycap: ink_dark(0.04),
        keycap_stroke: ink_dark(0.14),
        rail_ink: ink_dark(0.60),
        rail_ink_selected: WHITE,
        rail_fill_hover: ink_dark(0.07),
        rail_fill_selected: ink_dark(0.10),
        shadow: BLACK.alpha(0.5),
    }
}

fn light() -> Colors {
    let text = Rgba::rgb(0x17, 0x17, 0x19);
    let composer = Rgba::rgb(0xfd, 0xfd, 0xfd);
    Colors {
        canvas: Rgba::rgb(0xed, 0xed, 0xed),
        sidebar: Rgba::rgb(0xfb, 0xfb, 0xfb),
        stage: Rgba::rgb(0xf6, 0xf6, 0xf7),
        card: BLACK.alpha(0.05),
        elevated: PURE_WHITE,
        composer,
        field: ink_light(0.02),
        control: ink_light(0.03),
        control_hover: ink_light(0.05),
        control_pressed: ink_light(0.08),
        row_hover: ink_light(0.07),
        row_selected: ink_light(0.10),
        brand: BLUE,
        brand_hover: BLUE.mix(text, 0.14),
        on_brand: WHITE,
        brand_ink: BLUE,
        brand_tint: BLUE.alpha(0.12),
        text,
        text_secondary: ink_light(0.80),
        text_tertiary: ink_light(0.72),
        text_quaternary: ink_light(0.64),
        hairline: ink_light(0.10),
        stroke_control: ink_light(0.26),
        stroke_field: ink_light(0.32),
        stroke_strong: ink_light(0.28),
        online: Rgba::rgb(0x0f, 0x6d, 0x4a),
        pending: Rgba::rgb(0xa9, 0x55, 0x00),
        attention: Rgba::rgb(0x8a, 0x4b, 0x00),
        error: DANGER,
        danger: DANGER,
        on_danger: PURE_WHITE,
        danger_tint: DANGER.alpha(0.08),
        danger_stroke: DANGER.alpha(0.5),
        danger_text: DANGER,
        badge_ok_fill: Rgba::rgb(0xe6, 0xf4, 0xec),
        badge_ok_ink: Rgba::rgb(0x00, 0x7a, 0x3d),
        badge_warn_fill: Rgba::rgb(0xff, 0xf4, 0xe0),
        badge_warn_ink: Rgba::rgb(0x8a, 0x4b, 0x00),
        badge_error_fill: Rgba::rgb(0xfd, 0xec, 0xec),
        badge_error_ink: Rgba::rgb(0xb4, 0x23, 0x18),
        badge_neutral_fill: Rgba::rgb(0xec, 0xec, 0xef),
        badge_neutral_ink: Rgba::rgb(0x3f, 0x3f, 0x46),
        user_bubble: Rgba::rgb(0xe9, 0xe9, 0xec),
        user_bubble_stroke: Rgba::rgb(0xd8, 0xd8, 0xd8),
        code: Rgba::rgb(0xf0, 0xf0, 0xf3),
        cta: ink_light(0.90),
        on_cta: composer,
        keycap: ink_light(0.04),
        keycap_stroke: ink_light(0.14),
        rail_ink: ink_light(0.60),
        rail_ink_selected: text,
        rail_fill_hover: ink_light(0.07),
        rail_fill_selected: ink_light(0.10),
        shadow: BLACK.alpha(0.08),
    }
}

/// The accents "Make it yours" offers: `(name, fill, ink on it, brand ink on light, on dark)`.
#[must_use]
pub fn accents() -> Vec<Accent> {
    let navy = Rgba::rgb(0x0b, 0x0b, 0x24);
    let a = |name: &str, fill, on, light, dark| Accent {
        name: name.into(),
        fill,
        on,
        ink_light: light,
        ink_dark: dark,
    };
    vec![
        a("blue", BLUE, WHITE, BLUE, BLUE_INK_DARK),
        a(
            "violet",
            Rgba::rgb(0x6d, 0x28, 0xd9),
            WHITE,
            Rgba::rgb(0x6d, 0x28, 0xd9),
            Rgba::rgb(0xb7, 0x9c, 0xff),
        ),
        a(
            "pink",
            Rgba::rgb(0xb0, 0x12, 0x4f),
            WHITE,
            Rgba::rgb(0xb0, 0x12, 0x4f),
            Rgba::rgb(0xff, 0x80, 0xb0),
        ),
        a(
            "red",
            Rgba::rgb(0xc4, 0x0d, 0x0d),
            WHITE,
            Rgba::rgb(0xb0, 0x0c, 0x0c),
            Rgba::rgb(0xff, 0x80, 0x80),
        ),
        a(
            "orange",
            Rgba::rgb(0xa3, 0x3f, 0x00),
            WHITE,
            Rgba::rgb(0xa3, 0x3f, 0x00),
            Rgba::rgb(0xff, 0x9a, 0x52),
        ),
        a(
            "yellow",
            Rgba::rgb(0xf2, 0xf2, 0x00),
            navy,
            Rgba::rgb(0x66, 0x60, 0x00),
            Rgba::rgb(0xf2, 0xf2, 0x00),
        ),
        a(
            "green",
            Rgba::rgb(0x00, 0xf2, 0x79),
            navy,
            Rgba::rgb(0x08, 0x6b, 0x36),
            Rgba::rgb(0x3f, 0xd6, 0x8a),
        ),
        a(
            "cyan",
            Rgba::rgb(0x00, 0xf2, 0xf2),
            navy,
            Rgba::rgb(0x00, 0x69, 0x6b),
            Rgba::rgb(0x00, 0xf2, 0xf2),
        ),
    ]
}

#[must_use]
pub fn system() -> DesignSystem {
    DesignSystem {
        name: "hermes-portal".into(),
        label: "Hermes Portal".into(),
        description:
            "The Hermes desktop's own language: navy layers, one brand blue, Oswald titles.".into(),
        dark: dark(),
        light: light(),
        type_scale: TypeScale {
            display_xl: 40.0,
            display_lg: 30.0,
            display_sm: 20.0,
            section: 14.0,
            body: 14.0,
            chat: 15.5,
            composer: 15.0,
            meta: 12.0,
            micro: 11.0,
            line: 1.5,
            display_face: true,
        },
        radii: Radii {
            chip: 2.0,
            control: 3.0,
            card: 4.0,
            surface: 6.0,
            floating: 8.0,
            panel: 9.0,
            composer: 12.0,
            frame: 15.0,
            round: 999.0,
        },
        space: Space {
            rail: 72.0,
            rail_button: 40.0,
            rail_glyph: 20.0,
            panel: 296.0,
            frame_inset: 6.0,
            conversation: 760.0,
            page: 760.0,
            page_inset: 32.0,
            page_top: 40.0,
            rhythm: 24.0,
            row: 36.0,
            control: 36.0,
        },
        accents: accents(),
        fonts: FontFiles::default(),
        builtin_fonts: Some(BuiltinFonts {
            sans: include_bytes!("../../../desktop/src/fonts/MonaSans.ttf"),
            sans_weights: [500.0, 600.0, 700.0],
            display: include_bytes!("../../../desktop/src/fonts/Oswald.ttf"),
            display_weight: 300.0,
        }),
    }
}
