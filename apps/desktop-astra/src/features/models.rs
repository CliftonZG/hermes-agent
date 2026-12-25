//! Models: pick the main model from the providers the backend has configured.

use astra::prelude::*;

use crate::app::AppState;
use crate::design::Theme;
use crate::shell::nav::Destination;
use crate::ui::{btn, card, hairline, page_header, rgba, Variant};

pub const AREA_LABEL: &str = "Models";

#[must_use]
pub fn view(state: AppState, frame: (f32, f32), th: Theme) -> impl View {
    let (width, height) = frame;
    let column = (width - 2.0 * th.s.page_inset).min(th.s.page);
    let catalog = state.catalog.get();
    let mut page = VStack::new(th.s.rhythm).push(page_header(
        AREA_LABEL,
        "The model new chats use. Choosing one starts a new chat with it.",
        column,
        th,
    ));
    if catalog.providers.is_empty() {
        page = page.push(card(
            VStack::new(12.0)
                .push(
                    text("No providers yet")
                        .font_size(th.t.body)
                        .medium()
                        .foreground(rgba(th.c.text)),
                )
                .push(
                    text("Run a model on this machine, or add a provider in Hermes settings.")
                        .font_size(th.t.meta)
                        .foreground(rgba(th.c.text_tertiary)),
                )
                .push(btn(
                    "Set up a local model",
                    Variant::Primary,
                    th,
                    move || {
                        state.destination.set(Destination::LocalModels);
                    },
                ))
                .pad_xy(0.0, 16.0),
            column,
            th,
        ));
    }
    for provider in &catalog.providers {
        let count = match provider.models.len() {
            1 => "1 model".to_owned(),
            n => format!("{n} models"),
        };
        page = page.push(
            HStack::new(8.0)
                .push(
                    text(provider.name.clone())
                        .font_size(th.t.section)
                        .semibold()
                        .foreground(rgba(th.c.text_secondary)),
                )
                .push(
                    text(count)
                        .font_size(th.t.meta)
                        .foreground(rgba(th.c.text_quaternary)),
                )
                .align_items(CrossAlign::Center),
        );
        let mut rows = VStack::new(0.0);
        for (index, model) in provider.models.iter().enumerate() {
            if index > 0 {
                rows = rows.push(hairline(column - 32.0, th));
            }
            let selected = catalog.provider == provider.slug && &catalog.model == model;
            let (slug, name) = (provider.slug.clone(), model.clone());
            let mut row =
                HStack::new(10.0).push(text(model.clone()).font_size(th.t.body).foreground(rgba(
                    if selected {
                        th.c.text
                    } else {
                        th.c.text_secondary
                    },
                )));
            row = row.push(spacer());
            if selected {
                row = row.push(icon("check", 16.0).foreground(rgba(th.c.brand_ink)));
            }
            rows = rows.push(
                row.align_items(CrossAlign::Center)
                    .width(column - 32.0)
                    .height(44.0)
                    .selected(selected)
                    .role(SemanticsRoleTag::ListItem)
                    .a11y_label(format!("{slug}/{name}"))
                    .on_click(move || state.choose_model(slug.clone(), name.clone())),
            );
        }
        page = page.push(card(rows, column, th));
    }
    scroll_view(width, height, height)
        .push(
            HStack::new(0.0)
                .push(page.width(column).pad_xy(0.0, th.s.page_top))
                .width(width)
                .justify_content(MainJustify::Center),
        )
        .scroll_id("models.list")
        .background(rgba(th.c.stage.alpha(0.0)))
}
