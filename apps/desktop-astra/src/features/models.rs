//! Pick the main model from the providers the backend has configured.

use astra::prelude::*;

use crate::app::AppState;
use crate::features::area_heading;
use crate::theme::Palette;

pub const AREA_LABEL: &str = "Models";

#[must_use]
pub fn view(state: AppState, width: f32, height: f32, palette: Palette) -> impl View {
    let catalog = state.catalog.get();
    let mut column = VStack::new(4.0);
    let mut rows = 0;
    for provider in &catalog.providers {
        rows += 1;
        column = column.push(
            text(provider.name.clone())
                .font_size(13.0)
                .semibold()
                .foreground(palette.text_muted)
                .height(30.0),
        );
        for model in &provider.models {
            rows += 1;
            let selected = catalog.provider == provider.slug && &catalog.model == model;
            let (slug, name) = (provider.slug.clone(), model.clone());
            let id = format!("{slug}/{name}");
            column = column.push(
                HStack::new(0.0)
                    .push(text(model.clone()).font_size(14.0).foreground(if selected {
                        palette.accent
                    } else {
                        palette.text
                    }))
                    .width(width - 24.0)
                    .height(34.0)
                    .pad_xy(12.0, 8.0)
                    .rounded(8.0)
                    .background(if selected {
                        palette.selected_bg
                    } else {
                        palette.surface_bg
                    })
                    .selected(selected)
                    .role(SemanticsRoleTag::ListItem)
                    .a11y_label(id)
                    .on_click(move || state.choose_model(slug.clone(), name.clone())),
            );
        }
    }
    let hint = if catalog.providers.is_empty() {
        "No providers are configured. Run `hermes model` in a terminal, or use Local Models."
            .to_owned()
    } else {
        "Choosing a model starts a new chat with it.".to_owned()
    };
    let list_height = (height - 100.0).max(160.0);
    VStack::new(12.0)
        .push(area_heading(AREA_LABEL, &hint, palette))
        .push(
            scroll_view(
                width,
                list_height,
                (rows as f32 * 38.0 + 16.0).max(list_height),
            )
            .push(column.pad(4.0))
            .scroll_id("models.list"),
        )
}
