//! Settings area — profiles, appearance, and app configuration. Placeholder until ported.

use astra::prelude::*;

use crate::features::area_heading;
use crate::theme::Palette;

pub const AREA_LABEL: &str = "Settings";

#[must_use]
pub fn view(palette: Palette) -> impl View {
    VStack::new(16.0)
        .push(area_heading(
            AREA_LABEL,
            "Profiles, appearance, and application preferences.",
            palette,
        ))
        .fill_max_size()
}
