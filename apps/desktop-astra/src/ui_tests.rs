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

#[test]
fn local_models_controls_send_backend_writes() {
    let mut ui = Ui::new(Destination::LocalModels);
    ui.state.local.set(Some(Rc::new(LocalModelsStatus {
        runtime_installed: true,
        engine: Some("llamacpp".into()),
        available_engines: vec![EngineInfo {
            name: "llamacpp".into(),
            label: "llamacpp".into(),
        }],
        ..LocalModelsStatus::default()
    })));
    ui.click("Start server");
    assert_eq!(ui.writes.try_recv(), Ok(Write::Server { start: true }));
    ui.click("llamacpp");
    assert_eq!(
        ui.writes.try_recv(),
        Ok(Write::SetEngine("llamacpp".into()))
    );
}

#[test]
fn settings_switch_toggles_the_theme() {
    let mut ui = Ui::new(Destination::Settings);
    ui.click("Dark theme");
    assert_eq!(ui.state.mode.get(), crate::theme::Mode::Light);
}
