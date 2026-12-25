//! Headless checks of what each pane shows and which requests its controls send.

use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver};

use astra::prelude::*;
use astra::testing::{SceneSnapshot, TestScene};

use crate::api::gateway::{Ask, Command, Event};
use crate::api::model::{EngineInfo, LocalModelsStatus, ModelCatalog, Provider};
use crate::api::rest::Write;
use crate::app::{connect_outbox, root_view, AppState, Outbox};
use crate::shell::nav::Destination;

struct Ui {
    state: AppState,
    scene: TestScene,
    commands: Receiver<Command>,
    writes: Receiver<Write>,
}

impl Ui {
    fn new(destination: Destination) -> Self {
        let (commands_tx, commands) = channel();
        let (writes_tx, writes) = channel();
        connect_outbox(Outbox {
            commands: commands_tx,
            writes: writes_tx,
        });
        let state = AppState::new();
        state.destination.set(destination);
        let scene = TestScene::new(Constraints {
            max_width: 1180.0,
            max_height: 760.0,
        });
        Self {
            state,
            scene,
            commands,
            writes,
        }
    }

    fn frame(&mut self) -> SceneSnapshot {
        let state = self.state;
        self.scene
            .render_with(move || root_view(state, (1180.0, 760.0)))
    }

    fn click(&mut self, label: &str) {
        self.frame();
        assert!(
            self.scene.click_label_action(label),
            "nothing to click for {label}"
        );
    }
}

#[test]
fn send_submits_the_typed_text_and_becomes_stop() {
    let mut ui = Ui::new(Destination::Chat);
    ui.frame();
    ui.scene
        .set_field_value(crate::features::chat::composer::FIELD, "hello");
    ui.click("Send");
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Submit {
            text: "hello".into()
        })
    );
    ui.click("Stop");
    assert_eq!(ui.commands.try_recv(), Ok(Command::Interrupt));
}

#[test]
fn an_approval_card_sends_the_chosen_answer() {
    let mut ui = Ui::new(Destination::Chat);
    let result = serde_json::json!({"choice": "once"});
    ui.state.apply_event(Event::Ask(Ask {
        id: "srq-1".into(),
        title: "Approval needed".into(),
        detail: "rm -r build".into(),
        options: vec![("Allow once".into(), result.clone())],
    }));
    ui.click("Allow once");
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Respond {
            id: "srq-1".into(),
            result
        })
    );
    assert!(ui.state.chat.get().ask.is_none());
}

#[test]
fn choosing_a_model_saves_it_and_starts_a_new_chat() {
    let mut ui = Ui::new(Destination::Models);
    ui.state.catalog.set(Rc::new(ModelCatalog {
        providers: vec![Provider {
            slug: "p".into(),
            name: "P".into(),
            models: vec!["m".into()],
        }],
        ..ModelCatalog::default()
    }));
    ui.click("p/m");
    assert_eq!(
        ui.writes.try_recv(),
        Ok(Write::SetModel {
            provider: "p".into(),
            model: "m".into()
        })
    );
    assert_eq!(ui.commands.try_recv(), Ok(Command::NewChat));
    assert_eq!(ui.state.destination.get(), Destination::Models);
}

fn engines(uzu_installed: bool) -> Vec<EngineInfo> {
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
            installed: uzu_installed,
            install_hint: (!uzu_installed)
                .then(|| "Install it with `brew install --cask mirai`.".into()),
            single_model: true,
            model: Some("trymirai/Qwen3.5-0.8B-M".into()),
        },
    ]
}

fn local(engine: &str, running: bool, uzu_installed: bool) -> Option<Rc<LocalModelsStatus>> {
    Some(Rc::new(LocalModelsStatus {
        runtime_installed: true,
        server_running: running,
        engine: Some(engine.into()),
        serving_engine: running.then(|| engine.into()),
        available_engines: engines(uzu_installed),
        ..LocalModelsStatus::default()
    }))
}

#[test]
fn local_models_controls_send_backend_writes() {
    let mut ui = Ui::new(Destination::LocalModels);
    ui.state.local.set(local("llamacpp", false, true));
    ui.click("Start server");
    assert_eq!(ui.writes.try_recv(), Ok(Write::Server { start: true }));
    ui.click("llama.cpp");
    assert_eq!(
        ui.writes.try_recv(),
        Ok(Write::SetEngine {
            engine: "llamacpp".into(),
            model: None,
            start: false
        })
    );
}

#[test]
fn choosing_uzu_sends_its_configured_model_and_restarts_a_running_server() {
    let mut ui = Ui::new(Destination::LocalModels);
    ui.state.local.set(local("llamacpp", true, true));
    ui.click("mirai uzu");
    assert_eq!(
        ui.writes.try_recv(),
        Ok(Write::SetEngine {
            engine: "uzu".into(),
            model: Some("trymirai/Qwen3.5-0.8B-M".into()),
            start: true
        })
    );
}

#[test]
fn a_typed_model_starts_uzu_with_that_model() {
    let mut ui = Ui::new(Destination::LocalModels);
    ui.state.local.set(local("uzu", false, true));
    ui.frame();
    ui.scene.set_field_value(
        crate::features::local_models::ENGINE_MODEL_FIELD,
        "trymirai/Llama-3.2-1B-Instruct",
    );
    ui.click("Start mirai uzu");
    assert_eq!(
        ui.writes.try_recv(),
        Ok(Write::SetEngine {
            engine: "uzu".into(),
            model: Some("trymirai/Llama-3.2-1B-Instruct".into()),
            start: true
        })
    );
}

#[test]
fn a_missing_uzu_explains_how_to_install_it_and_offers_no_start() {
    let mut ui = Ui::new(Destination::LocalModels);
    ui.state.local.set(local("uzu", false, false));
    let frame = ui.frame();
    let labels: Vec<_> = frame.semantics.iter().map(|n| n.label.as_str()).collect();
    assert!(
        labels.iter().any(|l| l.contains("Engine not installed")),
        "{labels:?}"
    );
    assert!(!ui.scene.click_label_action("Start server"));
    assert!(!ui.scene.click_label_action("Start mirai uzu"));
}

#[test]
fn a_server_still_on_the_old_engine_says_a_restart_is_needed() {
    let mut ui = Ui::new(Destination::LocalModels);
    ui.state.local.set(Some(Rc::new(LocalModelsStatus {
        server_running: true,
        engine: Some("uzu".into()),
        serving_engine: Some("llamacpp".into()),
        available_engines: engines(true),
        ..LocalModelsStatus::default()
    })));
    let frame = ui.frame();
    assert!(frame
        .semantics
        .iter()
        .any(|n| n.label.contains("still running llama.cpp")));
}

#[test]
fn the_sidebar_names_the_engine_that_is_serving() {
    let ui = Ui::new(Destination::Chat);
    ui.state.apply_event(Event::Connected);
    ui.state.local.set(Some(Rc::new(LocalModelsStatus {
        server_running: true,
        engine: Some("uzu".into()),
        serving_engine: Some("uzu".into()),
        serving_model: Some("trymirai/Qwen3.5-0.8B-M".into()),
        available_engines: engines(true),
        ..LocalModelsStatus::default()
    })));
    let status = crate::app::sidebar_status(ui.state);
    assert_eq!(status.headline, "mirai uzu running");
    assert_eq!(status.detail, "trymirai/Qwen3.5-0.8B-M");
}

#[test]
fn a_starter_prompt_sends_itself() {
    let mut ui = Ui::new(Destination::Chat);
    ui.state.apply_event(Event::Connected);
    ui.state.catalog.set(Rc::new(ModelCatalog {
        model: "qwen".into(),
        ..ModelCatalog::default()
    }));
    let prompt = crate::features::chat::transcript::SUGGESTIONS[0];
    ui.click(prompt);
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Submit {
            text: prompt.into()
        })
    );
    // The reply is pending: the typing indicator shows what the agent is doing until text streams.
    assert!(ui.frame().get_by_label("Sending…").is_some());
    ui.state.apply_event(Event::ReplyStarted);
    assert!(ui.frame().get_by_label("Thinking…").is_some());
    ui.state.apply_event(Event::Delta("Sure".into()));
    assert!(ui.frame().get_by_label("Thinking…").is_none());
}

#[test]
fn with_no_model_the_empty_chat_leads_to_local_setup() {
    let mut ui = Ui::new(Destination::Chat);
    ui.state.apply_event(Event::Connected);
    ui.click("Set up a local model");
    assert_eq!(ui.state.destination.get(), Destination::LocalModels);
}

#[test]
fn a_long_reply_scrolls_to_its_last_line() {
    let mut ui = Ui::new(Destination::Chat);
    ui.state.apply_event(Event::Connected);
    ui.state.send("hi");
    let long: String = (0..120)
        .map(|i| format!("Line {i} of a long answer.\n\n"))
        .collect();
    ui.state.apply_event(Event::Delta(long));
    ui.frame();
    ui.frame();
    let (_, y) = ui.scene.host.app().scroll_offset(crate::app::TRANSCRIPT);
    assert!(
        y > 2_000.0,
        "the transcript should follow the reply to its end, at {y}"
    );
}

#[test]
fn settings_switch_toggles_the_theme() {
    let mut ui = Ui::new(Destination::Settings);
    ui.click("Dark theme");
    assert_eq!(ui.state.mode.get(), crate::theme::Mode::Light);
}
