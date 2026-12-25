//! Renders the main screens to PNG on the CPU, for reviewing the UI without a display.
//!
//! `cargo test screenshots -- --ignored` writes `screenshots/*.png` (2x scale). Text uses the
//! system fonts astra-text finds; icons are GPU-only and do not appear in these images.

use std::path::PathBuf;
use std::rc::Rc;

use astra::prelude::Constraints;
use astra::testing::TestScene;
use astra_render_software::RgbaCanvas;
use astra_text::{FontStyle, TextEngine};

use crate::api::gateway::{Ask, Event, ToolCall};
use crate::api::model::{
    EngineInfo, GatewayConnection, GatewayConnections, Job, LocalModelsStatus, ModelCatalog,
    Provider, SessionSummary, SidebarSessions, SidebarSlice, StagedModel,
};
use crate::app::{root_view, AppState};
use crate::design::{FontSlot, Mode};
use crate::shell::nav::Destination;

const SIZE: (f32, f32) = (1280.0, 820.0);
const SCALE: f32 = 2.0;

fn shoot(name: &str, state: AppState) {
    let mut scene = TestScene::new(Constraints {
        max_width: SIZE.0,
        max_height: SIZE.1,
    });
    let th = state.theme();
    scene.host.set_theme(th.to_tokens());
    // Bind the design system's fonts on both engines, as the app does at launch.
    let mut engine = TextEngine::new();
    for (slot, bytes, weight) in state.appearance.get().system().font_bindings() {
        let style = match slot {
            FontSlot::Sans => FontStyle::Sans,
            FontSlot::SansMedium => FontStyle::SansMedium,
            FontSlot::SansBold => FontStyle::SansBold,
            FontSlot::Display => FontStyle::Display,
        };
        scene
            .host
            .text_engine
            .register_font(style, bytes.clone(), weight);
        engine.register_font(style, bytes, weight);
    }
    let build = move || root_view(state, SIZE);
    scene.render_with(build);
    // A second frame applies scroll requests against measured content.
    let frame = scene.render_with(build);
    let bg = th.c.canvas.0.map(|c: f32| (c * 255.0).round() as u8);
    let mut canvas = RgbaCanvas::new((SIZE.0 * SCALE) as u32, (SIZE.1 * SCALE) as u32, bg);
    canvas.render_with_text(&frame.display_list, SCALE, &mut engine, FontStyle::Sans);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("screenshots");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.png")), canvas.to_png().unwrap()).unwrap();
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn engines() -> Vec<EngineInfo> {
    vec![
        EngineInfo {
            name: "llamacpp".into(),
            label: "llama.cpp".into(),
            installed: true,
            ..EngineInfo::default()
        },
        EngineInfo {
            name: "uzu".into(),
            label: "mirai uzu".into(),
            installed: true,
            single_model: true,
            model: Some("trymirai/Qwen3.5-0.8B-M".into()),
            ..EngineInfo::default()
        },
    ]
}

fn connected(mode: Mode) -> AppState {
    let state = AppState::new();
    state.set_mode(mode);
    state.apply_event(Event::Connected);
    state.sessions.set(Rc::new(vec![
        SessionSummary {
            id: "s1".into(),
            title: Some("Plan the release notes".into()),
            message_count: 6,
            last_active: Some(now()),
            ..SessionSummary::default()
        },
        SessionSummary {
            id: "s2".into(),
            title: Some("Why is the build slow?".into()),
            message_count: 2,
            last_active: Some(now() - 3.0 * 86_400.0),
            ..SessionSummary::default()
        },
    ]));
    // The agents/devices tree: a primary local device plus one saved remote device, and sidebar
    // recents tagged with 2-3 profile handles (each agent holding a couple of chats).
    state.connections.set(Rc::new(GatewayConnections {
        version: Some(3),
        primary: Some("local-1".into()),
        connections: vec![
            GatewayConnection {
                id: "local-1".into(),
                label: "My Mac".into(),
                url: "http://127.0.0.1:8873".into(),
                kind: "local".into(),
                ..GatewayConnection::default()
            },
            GatewayConnection {
                id: "remote-1".into(),
                label: "RTX 5090 PC".into(),
                url: "https://rig.example".into(),
                kind: "remote".into(),
                ..GatewayConnection::default()
            },
        ],
    }));
    let tagged = |id: &str, title: &str, profile: &str, age_days: f64| SessionSummary {
        id: id.into(),
        title: Some(title.into()),
        message_count: 4,
        last_active: Some(now() - age_days * 86_400.0),
        profile: Some(profile.into()),
        ..SessionSummary::default()
    };
    state.sidebar.set(Rc::new(SidebarSessions {
        recents: SidebarSlice {
            sessions: vec![
                tagged("s1", "Plan the release notes", "Hermes", 0.0),
                tagged("t1", "Draft the launch tweet", "Hermes", 0.1),
                tagged("t2", "Triage inbox", "henrybot", 0.2),
                tagged("t3", "Summarise the standup", "henrybot", 1.0),
                tagged("t4", "Review the RFC", "claudey", 2.0),
            ],
        },
    }));
    state.catalog.set(Rc::new(ModelCatalog {
        providers: vec![
            Provider {
                slug: "llamacpp".into(),
                name: "Local".into(),
                models: vec!["trymirai/Qwen3.5-0.8B-M".into()],
            },
            Provider {
                slug: "custom".into(),
                name: "Custom endpoint".into(),
                models: vec!["qwen2.5-0.5b".into(), "llama-3.1-8b".into()],
            },
        ],
        provider: "llamacpp".into(),
        model: "trymirai/Qwen3.5-0.8B-M".into(),
    }));
    state.local.set(Some(Rc::new(LocalModelsStatus {
        enabled: true,
        runtime_installed: true,
        server_running: true,
        server_base_url: Some("http://127.0.0.1:18434/v1".into()),
        engine: Some("uzu".into()),
        serving_engine: Some("uzu".into()),
        serving_model: Some("trymirai/Qwen3.5-0.8B-M".into()),
        available_engines: engines(),
        models: vec![StagedModel {
            id: "Qwen3-4B-Q4_K_M".into(),
            size_label: "2.5 GB".into(),
        }],
        ..LocalModelsStatus::default()
    })));
    state
}

fn reply(state: AppState) {
    state.open_session("s1".into());
    state.apply_event(Event::Opened {
        stored_id: "s1".into(),
        messages: vec![],
    });
    state.send("Draft release notes for the uzu engine support");
    state.apply_event(Event::ReplyStarted);
    state.apply_event(Event::Delta(
        "## Release notes\nHermes can now run local models with **mirai uzu** on Apple Silicon.\n\n\
         - Pick the engine under Local Models\n- Switching restarts a running server\n\n\
         To try it from a terminal:\n```sh\nhermes serve --port 0\n```\n\
         > uzu loads one model at a time."
            .into(),
    ));
    state.apply_event(Event::ReplyDone {
        text: String::new(),
        failed: false,
    });
}

#[test]
#[ignore = "writes PNG files; run with --ignored"]
fn screenshots() {
    let state = AppState::new();
    state.apply_event(Event::Setup(
        "Downloading uv for aarch64-apple-darwin".into(),
    ));
    state.apply_event(Event::Setup(
        "Installing Hermes and the Python it needs (first launch only)".into(),
    ));
    state.apply_event(Event::Setup("Resolved 214 packages in 12ms".into()));
    shoot("setup", state);

    let state = connected(Mode::Dark);
    shoot("chat-empty", state);

    // The agents/devices tree sidebar (dark). The local device and its agents are expanded by
    // default, so the PNG shows the device node, agent nodes, and chat leaves (with the
    // cpu/globe/user/message/chevron glyphs). Force a remote device's placeholder open too.
    let state = connected(Mode::Dark);
    crate::features::chat::agent_tree::expand_for_screenshot("dev:remote-1");
    shoot("agents-tree", state);

    let state = connected(Mode::Dark);
    state.menu_session.set(Some("s1".into()));
    shoot("chat-menu", state);

    let state = connected(Mode::Dark);
    state.catalog.set(Rc::new(ModelCatalog::default()));
    shoot("chat-no-model", state);

    let state = connected(Mode::Dark);
    reply(state);
    shoot("chat-reply", state);

    // Two conversations open as tabs, so the strip shows 2+ chips (the × and + icons are GPU-only
    // and do not render here; the tab titles and chip boxes do).
    let state = connected(Mode::Dark);
    state.open_session("s1".into());
    state.apply_event(Event::Opened {
        stored_id: "s1".into(),
        messages: vec![],
    });
    state.open_session("s2".into());
    state.apply_event(Event::Opened {
        stored_id: "s2".into(),
        messages: vec![],
    });
    shoot("chat-tabs", state);

    let state = connected(Mode::Dark);
    state.open_session("s1".into());
    state.apply_event(Event::Opened {
        stored_id: "s1".into(),
        messages: vec![],
    });
    state.send("Fix the failing build");
    state.apply_event(Event::ReplyStarted);
    state.apply_event(Event::Delta(
        "Let me reproduce it and look at the error.".into(),
    ));
    state.apply_event(Event::ToolComplete(ToolCall {
        id: "a".into(),
        name: "bash".into(),
        context: "cargo build".into(),
        result: "error[E0432]: unresolved import `crate::theme`\n  --> src/screenshots.rs:20:12\nerror: could not compile `hermes-desktop-astra`".into(),
        error: Some(true),
            args: String::new(),
    }));
    state.apply_event(Event::Delta(
        "The theme module moved. I'll fix the import.".into(),
    ));
    state.apply_event(Event::ToolComplete(ToolCall {
        id: "b".into(),
        name: "edit_file".into(),
        context: "src/screenshots.rs".into(),
        result: "Applied 1 change to src/screenshots.rs".into(),
        error: Some(false),
        args: "{\n  \"path\": \"src/screenshots.rs\",\n  \"find\": \"use crate::theme::Mode;\",\n  \"replace\": \"use crate::design::Mode;\"\n}".into(),
    }));
    crate::features::chat::tool_card::expand_for_screenshot("b");
    state.apply_event(Event::ToolStart(ToolCall {
        id: "c".into(),
        name: "bash".into(),
        context: "cargo build".into(),
        ..ToolCall::default()
    }));
    shoot("chat-tools", state);

    let state = connected(Mode::Light);
    reply(state);
    shoot("chat-reply-light", state);

    let state = connected(Mode::Dark);
    state.send("Delete the build directory");
    state.apply_event(Event::Ask(Ask {
        id: "srq-1".into(),
        title: "Approval needed".into(),
        detail: "Hermes wants to run: rm -r build".into(),
        options: vec![
            ("Allow once".into(), serde_json::json!({"choice": "once"})),
            ("Deny".into(), serde_json::json!({"choice": "deny"})),
        ],
    }));
    shoot("chat-approval", state);

    let state = connected(Mode::Dark);
    state.destination.set(Destination::LocalModels);
    state.jobs.set(Rc::new(vec![Job {
        job_id: "j1".into(),
        kind: "engine-switch".into(),
        target: "mirai uzu".into(),
        status: "running".into(),
        phase: "starting-server".into(),
        detail:
            "Starting mirai uzu with trymirai/Qwen3.5-0.8B-M (a first start downloads the model)"
                .into(),
        percent: Some(40.0),
        error: None,
    }]));
    shoot("local-models-uzu", state);

    let state = connected(Mode::Light);
    state.destination.set(Destination::LocalModels);
    let mut local = (*state.local.get().unwrap()).clone();
    local.engine = Some("llamacpp".into());
    local.serving_engine = Some("llamacpp".into());
    local.serving_model = None;
    local.active_model_id = Some("Qwen3-4B-Q4_K_M".into());
    local.loaded_models = [("Qwen3-4B-Q4_K_M".to_owned(), "loaded".to_owned())].into();
    state.local.set(Some(Rc::new(local)));
    shoot("local-models-llamacpp-light", state);

    let state = connected(Mode::Dark);
    state.destination.set(Destination::Models);
    shoot("models", state);

    let state = connected(Mode::Dark);
    state.destination.set(Destination::Settings);
    shoot("settings", state);

    let state = connected(Mode::Dark);
    state.set_design_system("classic".into());
    reply(state);
    shoot("classic-chat-reply", state);
}
