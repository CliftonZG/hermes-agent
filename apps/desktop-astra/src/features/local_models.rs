//! The managed local runtime: set it up, start or stop it, pick a downloaded model and the engine.

use astra::prelude::*;

use crate::api::rest::Write;
use crate::app::{write, AppState};
use crate::features::area_heading;
use crate::theme::Palette;

pub const AREA_LABEL: &str = "Local Models";

fn action(label: &'static str, request: Write) -> impl View {
    button(label)
        .a11y_label(label)
        .on_click(move || write(request.clone()))
}

fn row(label: String, selected: bool, width: f32, palette: Palette, request: Write) -> impl View {
    HStack::new(0.0)
        .push(text(label.clone()).font_size(13.0).foreground(if selected {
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
            palette.hover_bg
        })
        .selected(selected)
        .role(SemanticsRoleTag::ListItem)
        .a11y_label(label)
        .on_click(move || write(request.clone()))
}

#[must_use]
pub fn view(state: AppState, width: f32, height: f32, palette: Palette) -> impl View {
    let heading = area_heading(
        AREA_LABEL,
        "Run models on this machine with the managed local runtime.",
        palette,
    );
    let mut column = VStack::new(8.0);
    let muted = |value: String| {
        text(value)
            .font_size(13.0)
            .foreground(palette.text_muted)
            .height(22.0)
    };
    if let Some(notice) = state.notice.get() {
        column = column.push(
            text(notice)
                .font_size(13.0)
                .foreground(palette.danger)
                .wrap(true)
                .width(width - 24.0),
        );
    }
    let mut rows = 4;
    if let Some(status) = state.local.get() {
        let engine = status
            .runtime_backend
            .clone()
            .unwrap_or_else(|| "none".into());
        column = column.push(muted(format!(
            "{} · backend {engine} · build {}",
            status.readiness_label(),
            status.tag
        )));
        if let Some(url) = &status.server_base_url {
            column = column.push(muted(format!("Endpoint {url}")));
        }
        let mut buttons = HStack::new(8.0);
        if status.models.is_empty() {
            buttons = buttons.push(action("Quickstart", Write::Quickstart));
        }
        if !status.runtime_installed {
            buttons = buttons.push(action("Install runtime", Write::InstallRuntime));
        } else if status.server_running {
            buttons = buttons.push(action("Stop server", Write::Server { start: false }));
        } else {
            buttons = buttons.push(action("Start server", Write::Server { start: true }));
        }
        column = column.push(buttons);

        for job in state.jobs.get().iter().filter(|j| j.status != "done") {
            rows += 1;
            let progress = job
                .percent
                .map_or_else(String::new, |p| format!(" {p:.0}%"));
            let detail = job.error.as_deref().unwrap_or(&job.phase);
            column = column.push(muted(format!(
                "{} {}{progress} {detail}",
                job.kind, job.status
            )));
        }

        column = column.push(muted("Downloaded models".into()));
        if status.models.is_empty() {
            column = column.push(muted(
                "None yet. Quickstart downloads a recommended one.".into(),
            ));
        }
        for model in &status.models {
            rows += 1;
            let active = status.active_model_id.as_deref() == Some(model.id.as_str());
            column = column.push(row(
                format!("{}  ({})", model.id, model.size_label),
                active,
                width,
                palette,
                Write::Activate(model.id.clone()),
            ));
        }

        column = column.push(muted("Inference engine".into()));
        for engine in &status.available_engines {
            rows += 1;
            column = column.push(row(
                engine.label.clone(),
                status.engine.as_deref() == Some(engine.name.as_str()),
                width,
                palette,
                Write::SetEngine(engine.name.clone()),
            ));
        }
    } else {
        column = column.push(muted("Waiting for the backend…".into()));
    }
    let list_height = (height - 80.0).max(160.0);
    VStack::new(12.0).push(heading).push(
        scroll_view(
            width,
            list_height,
            (rows as f32 * 42.0 + 120.0).max(list_height),
        )
        .push(column.pad(4.0))
        .scroll_id("local.pane"),
    )
}
