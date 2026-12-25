//! Models area — model picker and provider catalog. Placeholder until ported.

use astra::prelude::*;

use crate::features::area_heading;
use crate::theme::Palette;

pub const AREA_LABEL: &str = "Models";

#[must_use]
pub fn view(palette: Palette) -> impl View {
    VStack::new(16.0)
        .push(area_heading(
            AREA_LABEL,
            "Choose and configure the models your agent uses.",
            palette,
        ))
        .fill_max_size()
}
