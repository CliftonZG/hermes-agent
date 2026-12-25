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
        let count = match provider.models.len() {
            1 => "1 model".to_owned(),
            n => format!("{n} models"),
        };
        column = column.push(
            HStack::new(8.0)
                .push(
                    text(provider.name.clone())
                        .font_size(13.0)
                        .semibold()
                        .foreground(palette.text),
                )
                .push(text(count).font_size(12.0).foreground(palette.text_muted))
                .align_items(CrossAlign::Center)
                .height(30.0)
                .pad_xy(4.0, 6.0),
        );
        for model in &provider.models {
            rows += 1;
            let selected = catalog.provider == provider.slug && &catalog.model == model;
            let (slug, name) = (provider.slug.clone(), model.clone());
            let id = format!("{slug}/{name}");
            let mut row = HStack::new(10.0).push(text(model.clone()).font_size(14.0).foreground(
                if selected {
                    palette.accent
                } else {
                    palette.text
                },
            ));
            if selected {
                row = row
                    .push(spacer())
                    .push(icon("check", 14.0).foreground(palette.accent));
            }
            column = column.push(
                row.align_items(CrossAlign::Center)
                    .width(width - 24.0)
                    .height(36.0)
                    .pad_xy(12.0, 8.0)
                    .rounded(8.0)
                    .background(if selected {
                        palette.selected_bg
                    } else {
                        palette.surface_bg
                    })
                    .border(
                        1.0,
                        if selected {
                            palette.accent
                        } else {
                            palette.border
                        },
                    )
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
            // Measured from layout; `rows` only sets a floor for the first frame.
            scroll_view(width, list_height, (rows as f32 * 40.0).max(list_height))
                .push(column.pad(4.0))
                .scroll_id("models.list"),
        )
}
