//! The component kit: one primitive per concern (button, badge, row, card, banner, field,
//! progress, page header, empty state), styled only from the [`Theme`]. Views compose these and
//! never restate a color, radius or size, so a different design system restyles everything.

use astra::prelude::*;
use astra::widgets::ViewNode;

use crate::design::{Rgba, Theme};

/// The tone of a dot, badge or banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Good,
    Busy,
    Bad,
    Brand,
}

impl Tone {
    #[must_use]
    pub fn ink(self, th: Theme) -> [f32; 4] {
        match self {
            Tone::Neutral => th.c.text_quaternary.0,
            Tone::Good => th.c.online.0,
            Tone::Busy => th.c.pending.0,
            Tone::Bad => th.c.danger_text.0,
            Tone::Brand => th.c.brand_ink.0,
        }
    }
}

/// `c` as the `[f32; 4]` astra modifiers take.
#[must_use]
pub const fn rgba(c: Rgba) -> [f32; 4] {
    c.0
}

/// Converts any view into a node, for heterogeneous children.
pub fn node(view: impl View) -> ViewNode {
    let mut next = 0;
    view.into_node(&mut next)
}

// ── text ────────────────────────────────────────────────────────────────────────────────────

/// A title in the display face (Oswald Light in Hermes Portal).
#[must_use]
pub fn display(value: impl Into<String>, size: f32, th: Theme) -> ViewNode {
    if th.t.display_face {
        node(
            text(value)
                .font_size(size)
                .foreground(rgba(th.c.text))
                .font_family("display"),
        )
    } else {
        node(
            text(value)
                .font_size(size)
                .semibold()
                .foreground(rgba(th.c.text)),
        )
    }
}

/// A section label above grouped rows.
#[must_use]
pub fn section_label(value: impl Into<String>, th: Theme) -> impl View {
    text(value)
        .font_size(th.t.section)
        .semibold()
        .foreground(rgba(th.c.text_secondary))
        .pad_xy(2.0, 0.0)
}

/// A labeled group: the section label sits close to its card, sections sit apart.
#[must_use]
pub fn section(label: &str, body: impl View + 'static, th: Theme) -> impl View {
    VStack::new(10.0)
        .push(section_label(label.to_owned(), th))
        .push(body)
}

// ── controls ────────────────────────────────────────────────────────────────────────────────

/// Button looks. One component; pick a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Primary,
    Secondary,
    Ghost,
    Outline,
}

/// A text button. `label` is also its accessible name.
#[must_use]
pub fn btn(label: &str, variant: Variant, th: Theme, on_click: impl Fn() + 'static) -> impl View {
    let (fill, hover, ink, stroke) = match variant {
        Variant::Primary => (th.c.brand, th.c.brand_hover, th.c.on_brand, None),
        Variant::Secondary => (th.c.control, th.c.control_hover, th.c.text, None),
        Variant::Ghost => (
            th.c.control.alpha(0.0),
            th.c.control_hover,
            th.c.text_secondary,
            None,
        ),
        Variant::Outline => (
            th.c.control.alpha(0.0),
            th.c.control_hover,
            th.c.text,
            Some(th.c.stroke_control),
        ),
    };
    // The button hugs its label (no fixed width), so the label is centered by construction;
    // vertical centering now comes from the font's real metrics (astra-text).
    let b = HStack::new(0.0)
        .push(
            text(label.to_owned())
                .font_size(th.t.body - 1.0)
                .medium()
                .foreground(rgba(ink)),
        )
        .align_items(CrossAlign::Center)
        .height(th.s.control - 4.0)
        .pad_xy(14.0, 0.0)
        .rounded(th.r.control)
        .background(rgba(fill))
        .hover_background(rgba(hover));
    if let Some(stroke) = stroke {
        return node(
            b.border(1.0, rgba(stroke))
                .role(SemanticsRoleTag::Button)
                .a11y_label(label)
                .on_click(on_click),
        );
    }
    node(
        b.role(SemanticsRoleTag::Button)
            .a11y_label(label)
            .on_click(on_click),
    )
}

/// A square icon button with an accessible name.
#[must_use]
pub fn icon_btn(
    glyph: &str,
    label: &str,
    size: f32,
    th: Theme,
    on_click: impl Fn() + 'static,
) -> impl View {
    HStack::new(0.0)
        .push(icon(glyph, size * 0.45).foreground(rgba(th.c.text_secondary)))
        .size(size, size)
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .rounded(th.r.control + 1.0)
        .background(rgba(th.c.control.alpha(0.0)))
        .hover_background(rgba(th.c.control_hover))
        .role(SemanticsRoleTag::Button)
        .a11y_label(label)
        .on_click(on_click)
}

/// A short status pill.
#[must_use]
pub fn badge(label: impl Into<String>, tone: Tone, th: Theme) -> impl View {
    let (fill, ink) = match tone {
        Tone::Good => (th.c.badge_ok_fill, th.c.badge_ok_ink),
        Tone::Busy => (th.c.badge_warn_fill, th.c.badge_warn_ink),
        Tone::Bad => (th.c.badge_error_fill, th.c.badge_error_ink),
        Tone::Brand => (th.c.brand_tint, th.c.brand_ink),
        Tone::Neutral => (th.c.badge_neutral_fill, th.c.badge_neutral_ink),
    };
    text(label)
        .font_size(th.t.micro)
        .medium()
        .foreground(rgba(ink))
        .pad_xy(7.0, 2.0)
        .rounded(th.r.chip)
        .background(rgba(fill))
}

#[must_use]
pub fn status_dot(tone: Tone, th: Theme) -> impl View {
    dot(8.0).background(tone.ink(th))
}

/// A keyboard hint.
#[must_use]
pub fn keycap(label: &str, th: Theme) -> impl View {
    text(label.to_owned())
        .font_size(th.t.micro)
        .foreground(rgba(th.c.text_quaternary))
        .pad_xy(5.0, 1.0)
        .rounded(th.r.chip + 1.0)
        .background(rgba(th.c.keycap))
        .border(1.0, rgba(th.c.keycap_stroke))
}

/// A single-line text field with the field look.
#[must_use]
pub fn field(id: &str, placeholder: &str, label: &str, width: f32, th: Theme) -> impl View {
    text_field(placeholder.to_owned())
        .field_id(id)
        .width(width)
        .height(th.s.control)
        .foreground(rgba(th.c.text))
        .background(rgba(th.c.field))
        .rounded(th.r.control)
        .border(1.0, rgba(th.c.stroke_field))
        .a11y_label(label)
}

/// A thin determinate bar.
#[must_use]
pub fn bar(fraction: f32, width: f32, th: Theme) -> impl View {
    let filled = (fraction.clamp(0.0, 1.0) * width).max(4.0);
    ZStack::new()
        .push(
            box_view()
                .size(width, 4.0)
                .rounded(2.0)
                .background(rgba(th.c.hairline)),
        )
        .push(
            box_view()
                .size(filled, 4.0)
                .rounded(2.0)
                .background(rgba(th.c.brand_ink)),
        )
        .size(width, 4.0)
}

// ── surfaces ────────────────────────────────────────────────────────────────────────────────

/// A group of rows on the stage. Rows inside are separated by [`hairline`], not more boxes.
#[must_use]
pub fn card(body: impl View + 'static, width: f32, th: Theme) -> impl View {
    container(body)
        .width(width)
        .pad_xy(16.0, 4.0)
        .rounded(th.r.card + 4.0)
        .background(rgba(th.c.card))
}

/// One label/description/action row inside a [`card`].
#[must_use]
pub fn card_row(
    title: &str,
    description: Option<&str>,
    trailing: Option<ViewNode>,
    width: f32,
    th: Theme,
) -> impl View {
    let text_width = (width - 32.0 - if trailing.is_some() { 180.0 } else { 0.0 }).max(160.0);
    let mut left = VStack::new(3.0).push(
        text(title.to_owned())
            .font_size(th.t.body)
            .medium()
            .foreground(rgba(th.c.text)),
    );
    if let Some(description) = description {
        left = left.push(
            text(description.to_owned())
                .font_size(th.t.meta)
                .foreground(rgba(th.c.text_tertiary))
                .wrap(true)
                .max_size(text_width, 400.0),
        );
    }
    let mut row = HStack::new(12.0).push(left).push(spacer());
    if let Some(trailing) = trailing {
        row = row.push(trailing);
    }
    row.align_items(CrossAlign::Center)
        .width(width - 32.0)
        .pad_xy(0.0, 14.0)
}

#[must_use]
pub fn hairline(width: f32, th: Theme) -> impl View {
    box_view()
        .size(width, 1.0)
        .rounded(0.0)
        .background(rgba(th.c.hairline))
}

/// A full-width message strip: errors, warnings, "restart needed".
#[must_use]
pub fn banner(message: impl Into<String>, tone: Tone, width: f32, th: Theme) -> impl View {
    let message = message.into();
    let (fill, stroke) = match tone {
        Tone::Bad => (th.c.danger_tint, th.c.danger_stroke),
        Tone::Busy => (th.c.pending.alpha(0.10), th.c.pending.alpha(0.45)),
        Tone::Good => (th.c.online.alpha(0.10), th.c.online.alpha(0.45)),
        Tone::Brand | Tone::Neutral => (th.c.brand_tint.alpha(0.10), th.c.brand_ink.alpha(0.45)),
    };
    HStack::new(10.0)
        .push(status_dot(tone, th))
        .push(
            text(message.clone())
                .font_size(th.t.body - 1.0)
                .foreground(rgba(th.c.text))
                .wrap(true)
                .max_size((width - 60.0).max(80.0), 10_000.0),
        )
        .align_items(CrossAlign::Center)
        .width(width)
        .pad_xy(14.0, 10.0)
        .rounded(th.r.card + 2.0)
        .background(rgba(fill))
        .border(1.0, rgba(stroke))
        .role(SemanticsRoleTag::Text)
        .a11y_label(message)
}

/// A page's title block: display title and its one-line description.
#[must_use]
pub fn page_header(title: &str, description: &str, width: f32, th: Theme) -> impl View {
    VStack::new(8.0)
        .push(display(title, th.t.display_xl, th))
        .push(
            text(description.to_owned())
                .font_size(th.t.body)
                .foreground(rgba(th.c.text_secondary))
                .wrap(true)
                .max_size(width, 200.0),
        )
        .a11y_label(title)
}
