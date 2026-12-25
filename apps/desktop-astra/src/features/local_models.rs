//! Local Models area — the managed local inference runtime pane (engine, backend, staged models).
//! Placeholder until ported; this is where the pluggable inference-engine work surfaces in the UI.

use astra::prelude::*;

use crate::features::area_heading;
use crate::theme::Palette;

pub const AREA_LABEL: &str = "Local Models";

#[must_use]
pub fn view(palette: Palette) -> impl View {
    VStack::new(16.0)
        .push(area_heading(
            AREA_LABEL,
            "Run models on this machine with the managed local runtime.",
            palette,
        ))
        .fill_max_size()
}
