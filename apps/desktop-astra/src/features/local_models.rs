//! Local models: the server, what it is doing, which engine runs it (llama.cpp or mirai uzu) and
//! the downloaded models. Every action runs in the app; none sends the person to a terminal.

use astra::prelude::*;
use astra::widgets::{current_field_value, ViewNode};

use crate::api::model::{EngineInfo, Job, LocalModelsStatus};
use crate::api::rest::Write;
use crate::app::{write, AppState};
use crate::design::Theme;
use crate::ui::{
    badge, banner, bar, btn, card, card_row, field, hairline, node, page_header, rgba, section,
    status_dot, Tone, Variant,
};

pub const AREA_LABEL: &str = "Local Models";

/// Text field holding the model a single-model engine should load.
pub const ENGINE_MODEL_FIELD: &str = "local.engine_model";

/// What a single-model engine loads when nothing is configured or typed.
pub const DEFAULT_UZU_MODEL: &str = "trymirai/Qwen3.5-0.8B-M";

fn describe(engine: &EngineInfo) -> &'static str {
    match engine.name.as_str() {
        "llamacpp" => "Runs downloaded GGUF models on any GPU or the CPU.",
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

/// Pick `engine` through app state (optimistic selection + the write).
fn pick_engine(state: AppState, engine: &EngineInfo, start: bool) {
    state.select_engine(
        engine.name.clone(),
        engine.single_model.then(|| chosen_model(engine)),
        start,
    );
}

fn server_card(state: AppState, status: &LocalModelsStatus, width: f32, th: Theme) -> impl View {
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
    let action: Option<ViewNode> = if status.server_running {
        Some(node(btn("Stop server", Variant::Secondary, th, || {
            write(Write::Server { start: false });
        })))
    } else if single_model {
        selected.filter(|e| e.installed).cloned().map(|engine| {
            node(btn("Start server", Variant::Primary, th, move || {
                pick_engine(state, &engine, true);
            }))
        })
    } else if status.runtime_installed {
        Some(node(btn("Start server", Variant::Primary, th, || {
            write(Write::Server { start: true });
        })))
    } else {
        Some(node(btn("Install runtime", Variant::Primary, th, || {
            write(Write::InstallRuntime);
        })))
    };
    let status_line = HStack::new(8.0)
        .push(status_dot(tone, th))
        .push(
            text(line.clone())
                .font_size(th.t.body)
                .medium()
                .foreground(rgba(th.c.text)),
        )
        .align_items(CrossAlign::Center)
        .a11y_label(line);
    let mut rows = VStack::new(0.0).push(
        HStack::new(12.0)
            .push(
                VStack::new(4.0).push(status_line).push(
                    text("Hermes starts it when a local model is needed and routes the Local provider to it.")
                        .font_size(th.t.meta)
                        .foreground(rgba(th.c.text_tertiary))
                        .wrap(true)
                        .max_size(width - 220.0, 100.0),
                ),
            )
            .push(spacer())
            .push(action.unwrap_or_else(|| node(box_view().size(1.0, 1.0))))
            .align_items(CrossAlign::Center)
            .width(width - 32.0)
            .pad_xy(0.0, 16.0),
    );
    if let Some(url) = &status.server_base_url {
        rows = rows.push(hairline(width - 32.0, th)).push(card_row(
            "Endpoint",
            None,
            Some(node(
                text(url.clone())
                    .font_size(th.t.meta)
                    .mono()
                    .foreground(rgba(th.c.text_tertiary)),
            )),
            width,
            th,
        ));
    }
    card(rows, width, th)
}

fn engine_row(
    state: AppState,
    engine: &EngineInfo,
    status: &LocalModelsStatus,
    width: f32,
    th: Theme,
) -> impl View {
    let selected = status.engine.as_deref() == Some(engine.name.as_str());
    let name = engine.display_name().to_owned();
    let (label, tone) = if engine.installed {
        ("Installed", Tone::Good)
    } else {
        ("Not installed", Tone::Neutral)
    };
    let radio = if selected {
        node(
            HStack::new(0.0)
                .push(dot(8.0).background(rgba(th.c.on_brand)))
                .size(18.0, 18.0)
                .align_items(CrossAlign::Center)
                .justify_content(MainJustify::Center)
                .rounded(th.r.round)
                .background(rgba(th.c.brand)),
        )
    } else {
        node(
            box_view()
                .size(18.0, 18.0)
                .rounded(th.r.round)
                .background(rgba(th.c.field))
                .border(1.5, rgba(th.c.stroke_control)),
        )
    };
    let mut detail = VStack::new(4.0)
        .push(
            HStack::new(8.0)
                .push(
                    text(name.clone())
                        .font_size(th.t.body)
                        .medium()
                        .foreground(rgba(th.c.text)),
                )
                .push(badge(label, tone, th))
                .align_items(CrossAlign::Center),
        )
        .push(
            text(describe(engine))
                .font_size(th.t.meta)
                .foreground(rgba(th.c.text_tertiary))
                .wrap(true)
                .max_size(width - 240.0, 200.0),
        );
    if let Some(hint) = engine.install_hint.as_deref().filter(|_| !engine.installed) {
        detail = detail.push(
            text(hint.to_owned())
                .font_size(th.t.meta)
                .foreground(rgba(th.c.pending))
                .wrap(true)
                .max_size(width - 240.0, 200.0),
        );
    }
    let trailing: ViewNode = if !engine.installed && engine.single_model && engine.can_install {
        let name = engine.name.clone();
        node(btn(
            &format!("Install {}", engine.display_name()),
            Variant::Outline,
            th,
            move || {
                write(Write::InstallEngine(name.clone()));
            },
        ))
    } else if selected {
        node(badge("In use", Tone::Brand, th))
    } else {
        node(box_view().size(1.0, 1.0))
    };
    let engine = engine.clone();
    let running = status.server_running;
    HStack::new(14.0)
        .push(radio)
        .push(detail)
        .push(spacer())
        .push(trailing)
        .align_items(CrossAlign::Center)
        .width(width - 32.0)
        .pad_xy(0.0, 14.0)
        .hover_background(rgba(th.c.row_hover))
        .selected(selected)
        .role(SemanticsRoleTag::ListItem)
        .a11y_label(name)
        .on_click(move || pick_engine(state, &engine, running))
}

fn model_picker(state: AppState, engine: &EngineInfo, width: f32, th: Theme) -> impl View {
    let placeholder = engine
        .model
        .clone()
        .unwrap_or_else(|| DEFAULT_UZU_MODEL.to_owned());
    let start = engine.clone();
    let submit = engine.clone();
    let label = format!("Start {}", engine.display_name());
    VStack::new(8.0)
        .push(
            text("Model")
                .font_size(th.t.body)
                .medium()
                .foreground(rgba(th.c.text)),
        )
        .push(
            text("A Mirai repository id such as trymirai/Qwen3.5-0.8B-M, or a model folder.")
                .font_size(th.t.meta)
                .foreground(rgba(th.c.text_tertiary)),
        )
        .push(
            HStack::new(10.0)
                .push(
                    field(
                        ENGINE_MODEL_FIELD,
                        &placeholder,
                        "Engine model",
                        width - 210.0,
                        th,
                    )
                    .on_text_submit(move |_| pick_engine(state, &submit, true)),
                )
                .push(btn(&label, Variant::Primary, th, move || {
                    pick_engine(state, &start, true);
                }))
                .align_items(CrossAlign::Center),
        )
        .width(width - 32.0)
        .pad_xy(0.0, 14.0)
}

fn engine_card(state: AppState, status: &LocalModelsStatus, width: f32, th: Theme) -> impl View {
    let mut rows = VStack::new(0.0);
    for (index, engine) in status.available_engines.iter().enumerate() {
        if index > 0 {
            rows = rows.push(hairline(width - 32.0, th));
        }
        rows = rows.push(engine_row(state, engine, status, width, th));
    }
    if let Some(engine) = status
        .selected_engine()
        .filter(|e| e.single_model && e.installed)
    {
        rows = rows
            .push(hairline(width - 32.0, th))
            .push(model_picker(state, engine, width, th));
    }
    card(rows, width, th)
}

fn jobs_card(jobs: &[Job], width: f32, th: Theme) -> impl View {
    let mut rows = VStack::new(0.0);
    for (index, job) in jobs.iter().enumerate() {
        if index > 0 {
            rows = rows.push(hairline(width - 32.0, th));
        }
        let detail = if let Some(error) = &job.error {
            error.clone()
        } else if job.detail.is_empty() {
            job.phase.replace('-', " ")
        } else {
            job.detail.clone()
        };
        let mut column = VStack::new(6.0).push(
            HStack::new(8.0)
                .push(status_dot(
                    if job.error.is_some() {
                        Tone::Bad
                    } else {
                        Tone::Busy
                    },
                    th,
                ))
                .push(
                    text(job.headline())
                        .font_size(th.t.body)
                        .medium()
                        .foreground(rgba(th.c.text)),
                )
                .push(spacer())
                .push(
                    text(job.percent.map(|p| format!("{p:.0}%")).unwrap_or_default())
                        .font_size(th.t.meta)
                        .foreground(rgba(th.c.text_tertiary)),
                )
                .align_items(CrossAlign::Center)
                .width(width - 32.0),
        );
        column = column.push(
            text(detail.clone())
                .font_size(th.t.meta)
                .foreground(rgba(if job.error.is_some() {
                    th.c.danger_text
                } else {
                    th.c.text_tertiary
                }))
                .wrap(true)
                .max_size(width - 32.0, 200.0),
        );
        if let Some(p) = job.percent.filter(|_| job.error.is_none()) {
            column = column.push(bar(p / 100.0, width - 32.0, th));
        }
        rows = rows.push(
            column
                .pad_xy(0.0, 14.0)
                .a11y_label(format!("{} — {detail}", job.headline())),
        );
    }
    card(rows, width, th)
}

fn models_card(status: &LocalModelsStatus, width: f32, th: Theme) -> impl View {
    let mut rows = VStack::new(0.0);
    if status.models.is_empty() {
        rows = rows.push(card_row(
            "No models downloaded yet",
            Some("Quickstart picks one that fits this machine, downloads it and makes it the default."),
            Some(node(btn("Quickstart", Variant::Primary, th, || {
                write(Write::Quickstart);
            }))),
            width,
            th,
        ));
    }
    for (index, model) in status.models.iter().enumerate() {
        if index > 0 {
            rows = rows.push(hairline(width - 32.0, th));
        }
        let active = status.active_model_id.as_deref() == Some(model.id.as_str());
        let loaded = status.loaded_models.contains_key(&model.id);
        let id = model.id.clone();
        let mut badges = HStack::new(6.0);
        if loaded {
            badges = badges.push(badge("In memory", Tone::Good, th));
        }
        if active {
            badges = badges.push(badge("Default", Tone::Brand, th));
        }
        rows = rows.push(
            HStack::new(10.0)
                .push(
                    VStack::new(3.0)
                        .push(
                            text(model.id.clone())
                                .font_size(th.t.body)
                                .medium()
                                .foreground(rgba(th.c.text)),
                        )
                        .push(
                            text(model.size_label.clone())
                                .font_size(th.t.meta)
                                .foreground(rgba(th.c.text_tertiary)),
                        ),
                )
                .push(spacer())
                .push(badges)
                .align_items(CrossAlign::Center)
                .width(width - 32.0)
                .pad_xy(0.0, 12.0)
                .selected(active)
                .role(SemanticsRoleTag::ListItem)
                .a11y_label(model.id.clone())
                .on_click(move || write(Write::Activate(id.clone()))),
        );
    }
    card(rows, width, th)
}

#[must_use]
pub fn view(state: AppState, frame: (f32, f32), th: Theme) -> impl View {
    let (width, height) = frame;
    let column = (width - 2.0 * th.s.page_inset).min(th.s.page);
    let mut page = VStack::new(th.s.rhythm).push(page_header(
        AREA_LABEL,
        "Run models on this machine. Hermes installs, starts and stops the engine for you.",
        column,
        th,
    ));
    if let Some(notice) = state.notice.get() {
        let tone = if notice.ok { Tone::Good } else { Tone::Bad };
        page = page.push(banner(notice.text, tone, column, th));
    }
    if let Some(status) = state.local.get() {
        if status.restart_pending() {
            page = page.push(banner(
                format!(
                    "The server is still running {}. Start it again to switch.",
                    status
                        .serving_engine_label()
                        .unwrap_or("the previous engine")
                ),
                Tone::Busy,
                column,
                th,
            ));
        }
        page = page.push(server_card(state, &status, column, th));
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
            page = page.push(section("Activity", jobs_card(&jobs, column, th), th));
        }
        page = page.push(section(
            "Inference engine",
            engine_card(state, &status, column, th),
            th,
        ));
        if !status.selected_engine().is_some_and(|e| e.single_model) {
            page = page.push(section(
                "Downloaded models",
                models_card(&status, column, th),
                th,
            ));
        }
    } else {
        page = page.push(
            text("Waiting for Hermes…")
                .font_size(th.t.body)
                .foreground(rgba(th.c.text_tertiary)),
        );
    }
    scroll_view(width, height, height)
        .push(
            HStack::new(0.0)
                .push(page.width(column).pad_xy(0.0, th.s.page_top))
                .width(width)
                .justify_content(MainJustify::Center),
        )
        .scroll_id("local.pane")
        .background(rgba(th.c.stage.alpha(0.0)))
}
