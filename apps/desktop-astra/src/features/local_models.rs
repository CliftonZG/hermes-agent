//! The managed local runtime: which engine runs it (llama.cpp or mirai uzu), whether it is
//! running, what it is doing, and the downloaded models it can serve.

use astra::prelude::*;
use astra::widgets::current_field_value;

use crate::api::model::{EngineInfo, Job, LocalModelsStatus};
use crate::api::rest::Write;
use crate::app::{write, AppState};
use crate::features::area_heading;
use crate::theme::Palette;
use crate::ui::{action_button, badge, banner, card, card_title, progress, status_dot, Tone};

pub const AREA_LABEL: &str = "Local Models";

/// Text field holding the model a single-model engine should load.
pub const ENGINE_MODEL_FIELD: &str = "local.engine_model";

/// What a single-model engine loads when nothing is configured or typed.
pub const DEFAULT_UZU_MODEL: &str = "trymirai/Qwen3.5-0.8B-M";

fn describe(engine: &EngineInfo) -> &'static str {
    match engine.name.as_str() {
        "llamacpp" => "Runs downloaded GGUF models on NVIDIA, AMD, Intel, Apple GPUs or the CPU.",
        "uzu" => {
            "Mirai's engine for Apple Silicon. Loads one model, downloading it on first start."
        }
        _ => "A local inference engine.",
    }
}

/// The model to start a single-model engine with: what is typed, else what is configured.
fn chosen_model(engine: &EngineInfo) -> String {
    current_field_value(ENGINE_MODEL_FIELD)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .or_else(|| engine.model.clone())
        .unwrap_or_else(|| DEFAULT_UZU_MODEL.to_owned())
}

fn switch_request(engine: &EngineInfo, start: bool) -> Write {
    Write::SetEngine {
        engine: engine.name.clone(),
        model: engine.single_model.then(|| chosen_model(engine)),
        start,
    }
}

fn server_card(status: &LocalModelsStatus, width: f32, palette: Palette) -> impl View {
    let selected = status.selected_engine();
    let single_model = selected.is_some_and(|e| e.single_model);
    let (tone, line) = if status.server_running {
        let engine = status.serving_engine_label().unwrap_or("Local server");
        let model = status
            .serving_model
            .clone()
            .or_else(|| status.active_model_id.clone())
            .map(|m| format!(" · {m}"))
            .unwrap_or_default();
        (Tone::Good, format!("Running {engine}{model}"))
    } else {
        (Tone::Neutral, status.readiness_label().to_owned())
    };
    let mut column = VStack::new(12.0)
        .push(card_title(
            "Local server",
            Some("Hermes starts it on demand and routes the Local provider to it."),
            palette,
        ))
        .push(
            HStack::new(8.0)
                .push(status_dot(tone, palette))
                .push(text(line.clone()).font_size(13.0).foreground(palette.text))
                .align_items(CrossAlign::Center)
                .a11y_label(line),
        );
    if let Some(url) = &status.server_base_url {
        column = column.push(
            text(format!("Endpoint {url}"))
                .font_size(12.0)
                .mono()
                .foreground(palette.text_muted),
        );
    }
    let mut buttons = HStack::new(8.0);
    if status.server_running {
        buttons = buttons.push(action_button("Stop server", false, || {
            write(Write::Server { start: false });
        }));
    } else if single_model {
        if let Some(engine) = selected.filter(|e| e.installed).cloned() {
            buttons = buttons.push(action_button("Start server", true, move || {
                write(switch_request(&engine, true));
            }));
        }
    } else if status.runtime_installed {
        buttons = buttons.push(action_button("Start server", true, || {
            write(Write::Server { start: true });
        }));
    } else {
        buttons = buttons.push(action_button("Install runtime", true, || {
            write(Write::InstallRuntime);
        }));
    }
    if !single_model && status.models.is_empty() {
        buttons = buttons.push(action_button(
            "Quickstart",
            !status.runtime_installed,
            || {
                write(Write::Quickstart);
            },
        ));
    }
    card(column.push(buttons), width, palette)
}

fn engine_row(
    engine: &EngineInfo,
    status: &LocalModelsStatus,
    width: f32,
    palette: Palette,
) -> impl View {
    let selected = status.engine.as_deref() == Some(engine.name.as_str());
    let name = engine.display_name().to_owned();
    let indicator = if selected {
        dot(12.0).background(palette.accent)
    } else {
        dot(12.0).background(palette.border)
    };
    let (label, tone) = if engine.installed {
        ("Installed", Tone::Good)
    } else {
        ("Not installed", Tone::Neutral)
    };
    let mut detail = VStack::new(4.0)
        .push(
            HStack::new(8.0)
                .push(
                    text(name.clone())
                        .font_size(14.0)
                        .semibold()
                        .foreground(palette.text),
                )
                .push(badge(label, tone, palette))
                .align_items(CrossAlign::Center),
        )
        .push(
            text(describe(engine))
                .font_size(12.0)
                .foreground(palette.text_muted)
                .wrap(true)
                .max_size(width - 90.0, 200.0),
        );
    if let Some(hint) = engine.install_hint.as_deref().filter(|_| !engine.installed) {
        detail = detail.push(
            text(hint.to_owned())
                .font_size(12.0)
                .foreground(palette.warning)
                .wrap(true)
                .max_size(width - 90.0, 200.0),
        );
    }
    let request = switch_request(engine, status.server_running);
    HStack::new(12.0)
        .push(indicator)
        .push(detail)
        .align_items(CrossAlign::Start)
        .width(width - 32.0)
        .pad(12.0)
        .rounded(10.0)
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
        .a11y_label(name)
        .on_click(move || write(request.clone()))
}

fn model_picker(engine: &EngineInfo, width: f32, palette: Palette) -> impl View {
    let placeholder = engine
        .model
        .clone()
        .unwrap_or_else(|| DEFAULT_UZU_MODEL.to_owned());
    let start = engine.clone();
    let label = format!("Start {}", engine.display_name());
    VStack::new(8.0)
        .push(
            text("Model (a Mirai repo id such as trymirai/Qwen3.5-0.8B-M, or a local folder)")
                .font_size(12.0)
                .foreground(palette.text_muted)
                .wrap(true)
                .max_size(width - 32.0, 100.0),
        )
        .push(
            HStack::new(8.0)
                .push(
                    text_field(placeholder)
                        .field_id(ENGINE_MODEL_FIELD)
                        .width((width - 200.0).max(200.0))
                        .height(38.0)
                        .foreground(palette.text)
                        .background(palette.window_bg)
                        .rounded(8.0)
                        .a11y_label("Engine model")
                        .on_text_submit({
                            let engine = engine.clone();
                            move |_| write(switch_request(&engine, true))
                        }),
                )
                .push(action_button(&label, true, move || {
                    write(switch_request(&start, true));
                }))
                .align_items(CrossAlign::Center),
        )
}

fn engine_card(status: &LocalModelsStatus, width: f32, palette: Palette) -> impl View {
    let mut column = VStack::new(10.0).push(card_title(
        "Inference engine",
        Some("The program that runs local models. Switching restarts a running server."),
        palette,
    ));
    for engine in &status.available_engines {
        column = column.push(engine_row(engine, status, width, palette));
    }
    if let Some(engine) = status
        .selected_engine()
        .filter(|e| e.single_model && e.installed)
    {
        column = column.push(model_picker(engine, width, palette));
    }
    card(column, width, palette)
}

fn jobs_card(jobs: &[Job], width: f32, palette: Palette) -> impl View {
    let mut column = VStack::new(12.0).push(card_title("Activity", None, palette));
    for job in jobs {
        if let Some(error) = &job.error {
            column = column.push(banner(
                format!("{} failed: {error}", job.headline()),
                Tone::Bad,
                width - 32.0,
                palette,
            ));
            continue;
        }
        let detail = if job.detail.is_empty() {
            job.phase.replace('-', " ")
        } else {
            job.detail.clone()
        };
        let percent = job
            .percent
            .map(|p| format!(" · {p:.0}%"))
            .unwrap_or_default();
        column = column.push(progress(
            format!("{} — {detail}{percent}", job.headline()),
            job.percent.map(|p| p / 100.0),
            width - 32.0,
            palette,
        ));
    }
    card(column, width, palette)
}

fn models_card(status: &LocalModelsStatus, width: f32, palette: Palette) -> impl View {
    let mut column = VStack::new(8.0).push(card_title(
        "Downloaded models",
        Some("Click one to make it the default for new chats."),
        palette,
    ));
    if status.models.is_empty() {
        column = column.push(
            text("None yet. Quickstart downloads one that fits this machine.")
                .font_size(13.0)
                .foreground(palette.text_muted),
        );
    }
    for model in &status.models {
        let active = status.active_model_id.as_deref() == Some(model.id.as_str());
        let loaded = status.loaded_models.contains_key(&model.id);
        let id = model.id.clone();
        let mut row = HStack::new(10.0)
            .push(
                text(model.id.clone())
                    .font_size(13.0)
                    .foreground(if active { palette.accent } else { palette.text }),
            )
            .push(
                text(model.size_label.clone())
                    .font_size(12.0)
                    .foreground(palette.text_muted),
            )
            .push(spacer());
        if loaded {
            row = row.push(badge("In memory", Tone::Good, palette));
        }
        if active {
            row = row.push(badge("Default", Tone::Neutral, palette));
        }
        column = column.push(
            row.align_items(CrossAlign::Center)
                .width(width - 32.0)
                .height(38.0)
                .pad_xy(12.0, 8.0)
                .rounded(8.0)
                .background(if active {
                    palette.selected_bg
                } else {
                    palette.hover_bg
                })
                .selected(active)
                .role(SemanticsRoleTag::ListItem)
                .a11y_label(model.id.clone())
                .on_click(move || write(Write::Activate(id.clone()))),
        );
    }
    card(column, width, palette)
}

#[must_use]
pub fn view(state: AppState, width: f32, height: f32, palette: Palette) -> impl View {
    let card_width = (width - 24.0).min(760.0);
    let mut column = VStack::new(16.0);
    if let Some(notice) = state.notice.get() {
        column = column.push(banner(notice, Tone::Bad, card_width, palette));
    }
    if let Some(status) = state.local.get() {
        if status.restart_pending() {
            column = column.push(banner(
                format!(
                    "The server is still running {}. Start it again to switch.",
                    status
                        .serving_engine_label()
                        .unwrap_or("the previous engine")
                ),
                Tone::Busy,
                card_width,
                palette,
            ));
        }
        column = column.push(server_card(&status, card_width, palette));
        // Running jobs, plus the last few failures so an error stays readable.
        let all = state.jobs.get();
        let mut jobs: Vec<Job> = all.iter().filter(|j| j.is_active()).cloned().collect();
        jobs.extend(
            all.iter()
                .rev()
                .filter(|j| !j.is_active() && j.error.is_some())
                .take(2)
                .cloned(),
        );
        if !jobs.is_empty() {
            column = column.push(jobs_card(&jobs, card_width, palette));
        }
        column = column.push(engine_card(&status, card_width, palette));
        if !status.selected_engine().is_some_and(|e| e.single_model) {
            column = column.push(models_card(&status, card_width, palette));
        }
    } else {
        column = column.push(
            text("Waiting for the backend…")
                .font_size(13.0)
                .foreground(palette.text_muted),
        );
    }
    let list_height = (height - 80.0).max(160.0);
    VStack::new(12.0)
        .push(area_heading(
            AREA_LABEL,
            "Run models on this machine with the managed local runtime.",
            palette,
        ))
        .push(
            scroll_view(width, list_height, list_height)
                .push(column.pad(4.0))
                .scroll_id("local.pane"),
        )
}
