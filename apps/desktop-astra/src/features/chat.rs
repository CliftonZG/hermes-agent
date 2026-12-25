//! Chat area — the core conversation screen. Placeholder header until the transcript, composer,
//! and session list are ported.

use astra::prelude::*;

use crate::features::area_heading;
use crate::theme::Palette;

/// Label the chat area root exposes, so tests can assert it is the mounted area.
pub const AREA_LABEL: &str = "Chat";

#[must_use]
pub fn view(palette: Palette) -> impl View {
    VStack::new(16.0)
        .push(area_heading(
            AREA_LABEL,
            "Conversations with your agent.",
            palette,
        ))
        .fill_max_size()
}
