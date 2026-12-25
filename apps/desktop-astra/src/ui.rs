//! Small shared building blocks so every pane uses the same cards, badges, banners and buttons.

use astra::prelude::*;

use crate::theme::Palette;

/// The tone of a status dot, badge or banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Good,
    Busy,
    Bad,
}

impl Tone {
    #[must_use]
    pub fn color(self, palette: Palette) -> [f32; 4] {
        match self {
            Tone::Neutral => palette.text_muted,
            Tone::Good => palette.success,
            Tone::Busy => palette.warning,
            Tone::Bad => palette.danger,
        }
    }
}

/// `color` at `alpha`, for tinted washes behind badges and banners.
#[must_use]
pub fn tint(color: [f32; 4], alpha: f32) -> [f32; 4] {
    [color[0], color[1], color[2], alpha]
}

#[must_use]
pub fn status_dot(tone: Tone, palette: Palette) -> impl View {
    dot(8.0).background(tone.color(palette))
}

/// A short pill such as "Installed" or "Running".
#[must_use]
pub fn badge(label: impl Into<String>, tone: Tone, palette: Palette) -> impl View {
    let color = tone.color(palette);
    text(label)
        .font_size(11.0)
        .semibold()
        .foreground(color)
        .pad_xy(8.0, 3.0)
        .rounded(999.0)
        .background(tint(color, 0.14))
}

/// A raised surface grouping related controls.
#[must_use]
pub fn card(body: impl View + 'static, width: f32, palette: Palette) -> impl View {
    container(body)
        .width(width)
        .pad(16.0)
        .rounded(12.0)
        .background(palette.surface_bg)
        .border(1.0, palette.border)
}

/// A card title with an optional one-line explanation under it.
#[must_use]
pub fn card_title(title: &str, subtitle: Option<&str>, palette: Palette) -> impl View {
    let mut column = VStack::new(4.0).push(
        text(title)
            .font_size(15.0)
            .semibold()
            .foreground(palette.text),
    );
    if let Some(subtitle) = subtitle {
        column = column.push(
            text(subtitle)
                .font_size(12.0)
                .foreground(palette.text_muted),
        );
    }
    column
}

/// A full-width message strip: errors, warnings, "restart needed".
#[must_use]
pub fn banner(message: impl Into<String>, tone: Tone, width: f32, palette: Palette) -> impl View {
    let color = tone.color(palette);
    let message = message.into();
    HStack::new(10.0)
        .push(dot(8.0).background(color))
        .push(
            text(message.clone())
                .font_size(13.0)
                .foreground(palette.text)
                .wrap(true)
                .max_size((width - 60.0).max(80.0), 10_000.0),
        )
        .align_items(CrossAlign::Center)
        .width(width)
        .pad_xy(14.0, 10.0)
        .rounded(10.0)
        .background(tint(color, 0.12))
        .border(1.0, tint(color, 0.45))
        .role(SemanticsRoleTag::Text)
        .a11y_label(message)
}

/// A labeled button that does `on_click`. `primary` gets the accent fill.
#[must_use]
pub fn action_button(label: &str, primary: bool, on_click: impl Fn() + 'static) -> impl View {
    button(label)
        .style(if primary {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Secondary
        })
        .a11y_label(label)
        .on_click(on_click)
}

/// A determinate bar with its caption, for jobs.
#[must_use]
pub fn progress(caption: String, fraction: Option<f32>, width: f32, palette: Palette) -> impl View {
    let mut column = VStack::new(6.0).push(
        text(caption.clone())
            .font_size(12.0)
            .foreground(palette.text_muted)
            .wrap(true)
            .max_size(width, 10_000.0),
    );
    if let Some(fraction) = fraction {
        column = column.push(
            progress_bar(fraction.clamp(0.0, 1.0))
                .width(width)
                .height(6.0),
        );
    }
    column.a11y_label(caption)
}
