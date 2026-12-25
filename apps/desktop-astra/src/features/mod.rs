//! Feature areas. One module per top-level [`crate::shell::nav::Destination`].
//!
//! Each area exposes the views the app binds to its state (e.g. `local_models::status_view`,
//! `chat::conversation_view`, `models::models_view`, `settings::settings_view`). The app's
//! `content_for` dispatcher in [`crate::app`] routes the active destination to the matching
//! data-bound view.

pub mod chat;
pub mod local_models;
pub mod models;
pub mod settings;

use astra::prelude::*;

use crate::theme::Palette;

/// Shared heading used by every area. Keeps a consistent, testable `label` so area tests can
/// assert which view is mounted.
#[must_use]
pub(crate) fn area_heading(title: &str, subtitle: &str, palette: Palette) -> impl View {
    VStack::new(6.0)
        .push(text(title).font_size(24.0).bold().foreground(palette.text))
        .push(
            text(subtitle)
                .font_size(14.0)
                .foreground(palette.text_muted),
        )
}
