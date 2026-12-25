//! Headless checks of what each screen shows and which requests its controls send.

use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver};

use astra::prelude::*;
use astra::testing::{SceneSnapshot, TestScene};

use crate::api::gateway::{Ask, Command, Event, Routed};
use crate::api::model::{
    EngineInfo, GatewayConnection, GatewayConnections, Job, LocalModelsStatus, ModelCatalog,
    Provider, SessionSummary, SidebarSessions, SidebarSlice,
};
use crate::api::rest::{Snapshot, Write};
use crate::app::{connect_outbox, rail_status, root_view, AppState, Outbox};
use crate::design::Mode;
use crate::features::chat::Message;
use crate::shell::nav::Destination;

const SIZE: (f32, f32) = (1280.0, 820.0);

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
            max_width: SIZE.0,
            max_height: SIZE.1,
        });
        Self {
            state,
            scene,
            commands,
            writes,
        }
    }

    /// Connected, with a model, as most screens are.
    fn connected(destination: Destination) -> Self {
        let ui = Self::new(destination);
        ui.state.apply_event(Event::Connected);
        ui.state.catalog.set(Rc::new(ModelCatalog {
            provider: "custom".into(),
            model: "qwen".into(),
            ..ModelCatalog::default()
        }));
        ui
    }

    fn frame(&mut self) -> SceneSnapshot {
        let state = self.state;
        self.scene.render_with(move || root_view(state, SIZE))
    }

    fn click(&mut self, label: &str) {
        self.frame();
        assert!(
            self.scene.click_label_action(label),
            "nothing to click for {label}"
        );
    }

    fn shows(&mut self, needle: &str) -> bool {
        self.frame()
            .semantics
            .iter()
            .any(|n| n.label.contains(needle))
    }

    fn shows_selected(&mut self, label: &str) -> bool {
        self.frame()
            .get_by_label(label)
            .is_some_and(|n| n.state.selected == Some(true))
    }

    fn right_click(&mut self, label: &str) {
        self.frame();
        assert!(
            self.scene.right_click_label_action(label),
            "nothing to right-click for {label}"
        );
    }
}

fn session(id: &str, title: &str) -> SessionSummary {
    SessionSummary {
        id: id.into(),
        title: Some(title.into()),
        message_count: 2,
        ..SessionSummary::default()
    }
}

/// A sidebar row tagged with its owning agent/profile handle.
fn session_in(id: &str, title: &str, profile: &str) -> SessionSummary {
    SessionSummary {
        profile: Some(profile.into()),
        ..session(id, title)
    }
}

/// A gateway registry with a primary local device and any extra connections.
fn connections(local_id: &str, extra: Vec<GatewayConnection>) -> GatewayConnections {
    let mut all = vec![GatewayConnection {
        id: local_id.into(),
        label: "My Mac".into(),
        url: "http://127.0.0.1:8873".into(),
        kind: "local".into(),
        ..GatewayConnection::default()
    }];
    all.extend(extra);
    GatewayConnections {
        version: Some(3),
        primary: Some(local_id.into()),
        connections: all,
    }
}

/// A remote (saved) device connection for the tree.
fn remote_device(id: &str, label: &str) -> GatewayConnection {
    GatewayConnection {
        id: id.into(),
        label: label.into(),
        url: "https://rig.example".into(),
        kind: "remote".into(),
        ..GatewayConnection::default()
    }
}

/// The sidebar payload (`recents`) from a set of sessions.
fn sidebar(sessions: Vec<SessionSummary>) -> SidebarSessions {
    SidebarSessions {
        recents: SidebarSlice { sessions },
    }
}

impl Ui {
    /// Seed both the flat session list (for tab titles/open) and the tree's sidebar + a primary
    /// local device, so the default agents/devices tree shows these chats under "This device".
    fn with_tree_sessions(&self, sessions: Vec<SessionSummary>) {
        self.state.sessions.set(Rc::new(sessions.clone()));
        self.state.sidebar.set(Rc::new(sidebar(sessions)));
        self.state
            .connections
            .set(Rc::new(connections("local-1", vec![])));
    }
}

fn engines(uzu_installed: bool) -> Vec<EngineInfo> {
    vec![
        EngineInfo {
            name: "llamacpp".into(),
            label: "llama.cpp".into(),
            installed: true,
            can_install: true,
            ..EngineInfo::default()
        },
        EngineInfo {
            name: "uzu".into(),
            label: "mirai uzu".into(),
            installed: uzu_installed,
            install_hint: (!uzu_installed).then(|| {
                "The mirai uzu engine isn't installed yet. Choose Install to add it.".into()
            }),
            can_install: true,
            single_model: true,
            model: Some("trymirai/Qwen3.5-0.8B-M".into()),
        },
    ]
}

fn local(engine: &str, running: bool, uzu_installed: bool) -> LocalModelsStatus {
    LocalModelsStatus {
        enabled: true,
        runtime_installed: true,
        server_running: running,
        engine: Some(engine.into()),
        serving_engine: running.then(|| engine.into()),
        available_engines: engines(uzu_installed),
        ..LocalModelsStatus::default()
    }
}

// ── chat ────────────────────────────────────────────────────────────────────────────────────

#[test]
fn send_submits_the_typed_text_and_becomes_stop() {
    let mut ui = Ui::connected(Destination::Chat);
    ui.frame();
    ui.scene
        .set_field_value(crate::features::chat::composer::FIELD, "hello");
    ui.click("Send");
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Submit {
            session: None,
            text: "hello".into()
        })
    );
    ui.click("Stop");
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Interrupt { session: None })
    );
}

#[test]
fn an_approval_card_sends_the_chosen_answer() {
    let mut ui = Ui::connected(Destination::Chat);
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
    assert!(ui.state.active_chat().ask.is_none());
}

#[test]
fn a_starter_prompt_sends_itself_and_shows_the_working_row() {
    let mut ui = Ui::connected(Destination::Chat);
    let (_, prompt) = crate::features::chat::transcript::SUGGESTIONS[0];
    ui.click(prompt);
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Submit {
            session: None,
            text: prompt.into()
        })
    );
    assert!(ui.frame().get_by_label("Sending…").is_some());
    ui.state.apply_event(Event::ReplyStarted);
    assert!(ui.frame().get_by_label("Thinking…").is_some());
    ui.state.apply_event(Event::Delta("Sure".into()));
    assert!(ui.frame().get_by_label("Thinking…").is_none());
}

#[test]
fn tool_calls_render_as_cards_in_the_transcript() {
    use crate::api::gateway::ToolCall;
    let mut ui = Ui::connected(Destination::Chat);
    ui.state.send("fix the build");
    ui.state.apply_event(Event::ReplyStarted);
    ui.state
        .apply_event(Event::Delta("Looking into it.".into()));
    ui.state.apply_event(Event::ToolStart(ToolCall {
        id: "t1".into(),
        name: "bash".into(),
        context: "cargo build".into(),
        ..ToolCall::default()
    }));
    // A running tool shows its card (running state in the a11y label).
    assert!(ui.shows("Bash cargo build (running)"));
    ui.state.apply_event(Event::ToolComplete(ToolCall {
        id: "t1".into(),
        name: "bash".into(),
        context: "cargo build".into(),
        result: "Compiling\nFinished".into(),
        error: Some(false),
        args: String::new(),
    }));
    // The same card is now complete and carries its result.
    assert!(ui.shows("Bash cargo build: Compiling"));
    // A failing tool reads as failed.
    ui.state.apply_event(Event::ToolComplete(ToolCall {
        id: "t2".into(),
        name: "web_search".into(),
        context: "rust async".into(),
        result: "network error".into(),
        error: Some(true),
        args: String::new(),
    }));
    assert!(ui.shows("Web search rust async: failed — network error"));
}

#[test]
fn a_tool_card_with_args_or_long_output_expands() {
    use crate::api::gateway::ToolCall;
    let long: String = (0..30).map(|i| format!("line {i}\n")).collect();
    let mut ui = Ui::connected(Destination::Chat);
    ui.state.send("read it");
    ui.state.apply_event(Event::ReplyStarted);
    ui.state.apply_event(Event::ToolComplete(ToolCall {
        id: "t1".into(),
        name: "read_file".into(),
        context: "src/main.rs".into(),
        result: long,
        error: Some(false),
        args: "{\n  \"path\": \"src/main.rs\"\n}".into(),
    }));
    // Collapsed: the card offers to show details and peeks the output.
    assert!(ui.shows("Show details"));
    assert!(ui.shows("more lines — click to expand"));
    // Expand it.
    ui.click("Show details");
    assert!(ui.shows("Hide details"));
    assert!(ui.shows("Arguments"), "args appear when expanded");
    assert!(
        !ui.shows("more lines — click to expand"),
        "the full output replaces the peek"
    );
    // Collapse again.
    ui.click("Hide details");
    assert!(ui.shows("Show details"));
}

#[test]
fn with_no_model_one_click_sets_up_a_local_model() {
    let mut ui = Ui::new(Destination::Chat);
    ui.state.apply_event(Event::Connected);
    ui.click("Set up automatically");
    assert_eq!(ui.writes.try_recv(), Ok(Write::Quickstart));
    assert_eq!(ui.state.destination.get(), Destination::LocalModels);
}

#[test]
fn the_model_chip_opens_the_model_picker() {
    let mut ui = Ui::connected(Destination::Chat);
    ui.click("Model: qwen");
    assert_eq!(ui.state.destination.get(), Destination::Models);
}

#[test]
fn a_long_reply_scrolls_to_its_last_line() {
    let mut ui = Ui::connected(Destination::Chat);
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

// ── the local model starts itself ───────────────────────────────────────────────────────────

fn local_default(ui: &Ui) {
    ui.state.catalog.set(Rc::new(ModelCatalog {
        provider: "llamacpp".into(),
        model: "Qwen3-4B".into(),
        ..ModelCatalog::default()
    }));
}

#[test]
fn a_message_to_a_stopped_local_model_starts_it_and_sends_once_it_is_up() {
    let ui = Ui::connected(Destination::Chat);
    local_default(&ui);
    ui.state.warm_done();
    ui.state.apply_snapshot(Snapshot {
        local: Some(local("llamacpp", false, false)),
        ..Snapshot::default()
    });
    ui.state.send("hello");
    assert_eq!(ui.writes.try_recv(), Ok(Write::Server { start: true }));
    assert!(
        ui.commands.try_recv().is_err(),
        "held until the server runs"
    );
    assert_eq!(ui.state.active_chat().activity, "Starting the local model…");

    ui.state.apply_snapshot(Snapshot {
        local: Some(local("llamacpp", true, false)),
        ..Snapshot::default()
    });
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Submit {
            session: None,
            text: "hello".into()
        })
    );
}

#[test]
fn a_local_default_warms_up_at_launch_once() {
    let ui = Ui::connected(Destination::Chat);
    local_default(&ui);
    let stopped = || Snapshot {
        local: Some(local("uzu", false, true)),
        ..Snapshot::default()
    };
    ui.state.apply_snapshot(stopped());
    assert_eq!(
        ui.writes.try_recv(),
        Ok(Write::SetEngine {
            engine: "uzu".into(),
            model: Some("trymirai/Qwen3.5-0.8B-M".into()),
            start: true
        })
    );
    ui.state.apply_snapshot(stopped());
    assert!(ui.writes.try_recv().is_err(), "only once");
}

// ── local models ────────────────────────────────────────────────────────────────────────────

#[test]
fn local_models_controls_send_backend_writes() {
    let mut ui = Ui::connected(Destination::LocalModels);
    ui.state
        .local
        .set(Some(Rc::new(local("llamacpp", false, true))));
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
fn choosing_uzu_sends_its_model_and_restarts_a_running_server() {
    let mut ui = Ui::connected(Destination::LocalModels);
    ui.state
        .local
        .set(Some(Rc::new(local("llamacpp", true, true))));
    ui.click("mirai uzu");
    assert_eq!(
        ui.writes.try_recv(),
        Ok(Write::SetEngine {
            engine: "uzu".into(),
            model: Some("trymirai/Qwen3.5-0.8B-M".into()),
            start: true
        })
    );
    // Shown as selected at once, before any snapshot confirms it, and it holds across a stale
    // snapshot that still reports the old engine (the write is still round-tripping / backend down).
    assert!(
        ui.shows_selected("mirai uzu"),
        "uzu should read selected immediately"
    );
    ui.state.apply_snapshot(Snapshot {
        local: Some(local("llamacpp", true, true)),
        ..Snapshot::default()
    });
    assert!(
        ui.shows_selected("mirai uzu"),
        "selection holds until the backend confirms"
    );
    ui.state.apply_snapshot(Snapshot {
        local: Some(local("uzu", true, true)),
        ..Snapshot::default()
    });
    assert!(ui.shows_selected("mirai uzu"));
}

#[test]
fn a_typed_model_starts_uzu_with_that_model() {
    let mut ui = Ui::connected(Destination::LocalModels);
    ui.state.local.set(Some(Rc::new(local("uzu", false, true))));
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
fn a_missing_uzu_is_installed_from_the_app() {
    let mut ui = Ui::connected(Destination::LocalModels);
    ui.state
        .local
        .set(Some(Rc::new(local("uzu", false, false))));
    assert!(ui.shows("Engine not installed"));
    assert!(!ui.scene.click_label_action("Start server"));
    ui.click("Install mirai uzu");
    assert_eq!(ui.writes.try_recv(), Ok(Write::InstallEngine("uzu".into())));
}

#[test]
fn a_server_still_on_the_old_engine_says_a_restart_is_needed() {
    let mut ui = Ui::connected(Destination::LocalModels);
    ui.state.local.set(Some(Rc::new(LocalModelsStatus {
        server_running: true,
        engine: Some("uzu".into()),
        serving_engine: Some("llamacpp".into()),
        available_engines: engines(true),
        ..LocalModelsStatus::default()
    })));
    assert!(ui.shows("still running llama.cpp"));
}

#[test]
fn jobs_show_their_progress_and_failures() {
    let mut ui = Ui::connected(Destination::LocalModels);
    ui.state.local.set(Some(Rc::new(local("uzu", false, true))));
    ui.state.jobs.set(Rc::new(vec![
        Job {
            kind: "engine-install".into(),
            target: "mirai uzu".into(),
            status: "running".into(),
            detail: "Downloading mirai".into(),
            percent: Some(30.0),
            ..Job::default()
        },
        Job {
            kind: "quickstart".into(),
            status: "error".into(),
            error: Some("disk full".into()),
            ..Job::default()
        },
    ]));
    assert!(ui.shows("Installing: mirai uzu — Downloading mirai"));
    assert!(ui.shows("Setting up — disk full"));
}

#[test]
fn the_rail_status_names_the_engine_that_is_serving() {
    let ui = Ui::connected(Destination::Chat);
    ui.state.local.set(Some(Rc::new(LocalModelsStatus {
        server_running: true,
        engine: Some("uzu".into()),
        serving_engine: Some("uzu".into()),
        available_engines: engines(true),
        ..LocalModelsStatus::default()
    })));
    assert_eq!(rail_status(ui.state).label, "mirai uzu running");
}

// ── models ──────────────────────────────────────────────────────────────────────────────────

#[test]
fn choosing_a_model_saves_it_and_starts_a_new_chat() {
    let mut ui = Ui::connected(Destination::Models);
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

// ── settings ────────────────────────────────────────────────────────────────────────────────

#[test]
fn appearance_switches_mode_design_system_and_accent() {
    let mut ui = Ui::connected(Destination::Settings);
    ui.click("Light");
    assert_eq!(ui.state.mode(), Mode::Light);
    ui.click("Accent violet");
    assert_eq!(ui.state.appearance.get().prefs.accent, "violet");
    let violet = ui.state.theme().c.brand;
    ui.click("Classic");
    assert_eq!(ui.state.appearance.get().system().name, "classic");
    assert_ne!(
        ui.state.theme().c.brand,
        violet,
        "the accent resets with the system"
    );
    assert!(ui.shows("fonts apply the next time Hermes starts"));
}

#[test]
fn the_rail_switches_mode() {
    let mut ui = Ui::connected(Destination::Chat);
    ui.click("Switch to light mode");
    assert_eq!(ui.state.mode(), Mode::Light);
}

// ── agents/devices tree ─────────────────────────────────────────────────────────────────────

#[test]
fn the_tree_shows_a_device_its_agents_and_their_chats() {
    crate::features::chat::agent_tree::reset_expansion();
    let mut ui = Ui::connected(Destination::Chat);
    ui.state.sessions.set(Rc::new(vec![
        session("s1", "Daily standup"),
        session("s2", "Debug the build"),
    ]));
    ui.state.sidebar.set(Rc::new(sidebar(vec![
        session_in("s1", "Daily standup", "Hermes"),
        session_in("s2", "Debug the build", "henrybot"),
    ])));
    ui.state.connections.set(Rc::new(connections(
        "local-1",
        vec![remote_device("remote-1", "RTX 5090 PC")],
    )));
    // The local device node, both agent nodes, and both chat titles appear (the local device and
    // its agents are expanded by default). The remote device is a sibling node.
    assert!(ui.shows("This device"), "the local device node shows");
    assert!(ui.shows("RTX 5090 PC"), "the remote device is a sibling");
    assert!(ui.shows("Hermes"), "the Hermes agent node shows");
    assert!(ui.shows("henrybot"), "the henrybot agent node shows");
    assert!(ui.shows("Daily standup"), "a chat under Hermes shows");
    assert!(ui.shows("Debug the build"), "a chat under henrybot shows");
}

#[test]
fn clicking_a_chat_leaf_in_the_tree_opens_it() {
    crate::features::chat::agent_tree::reset_expansion();
    let mut ui = Ui::connected(Destination::Chat);
    ui.with_tree_sessions(vec![
        session_in("s1", "Daily standup", "Hermes"),
        session_in("s2", "Debug the build", "henrybot"),
    ]);
    ui.click("Debug the build");
    // It opens as a tab (feature #2's open_session, no duplicate), and sends one Open command.
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Open {
            stored_id: "s2".into()
        })
    );
    assert_eq!(ui.state.active_chat().session.as_deref(), Some("s2"));
}

#[test]
fn collapsing_an_agent_hides_its_chats_and_expanding_shows_them() {
    crate::features::chat::agent_tree::reset_expansion();
    let mut ui = Ui::connected(Destination::Chat);
    // "henrybot" (not "Hermes", which collides with the rail's brand label) as the agent handle.
    ui.with_tree_sessions(vec![session_in("s1", "Daily standup", "henrybot")]);
    // Expanded by default: the chat is visible under its agent.
    assert!(ui.shows("Daily standup"));
    // Clicking the agent disclosure collapses it: the chat is hidden.
    ui.click("henrybot");
    assert!(!ui.shows("Daily standup"), "the chat hides when collapsed");
    // Clicking it again expands it: the chat is back.
    ui.click("henrybot");
    assert!(
        ui.shows("Daily standup"),
        "the chat shows when expanded again"
    );
}

#[test]
fn collapsing_the_device_hides_everything_under_it() {
    crate::features::chat::agent_tree::reset_expansion();
    let mut ui = Ui::connected(Destination::Chat);
    // "henrybot" avoids the rail's "Hermes" brand label collision.
    ui.with_tree_sessions(vec![session_in("s1", "Daily standup", "henrybot")]);
    assert!(ui.shows("henrybot"));
    assert!(ui.shows("Daily standup"));
    // Collapsing the device hides its agents and their chats.
    ui.click("This device");
    assert!(
        !ui.shows("henrybot"),
        "the agent hides when the device collapses"
    );
    assert!(!ui.shows("Daily standup"), "and so do its chats");
}

// ── chat list: open, menu, rename, delete ───────────────────────────────────────────────────

#[test]
fn reopening_the_same_chat_does_not_reload_it() {
    crate::features::chat::agent_tree::reset_expansion();
    let mut ui = Ui::connected(Destination::Chat);
    ui.with_tree_sessions(vec![session("s1", "First"), session("s2", "Second")]);
    ui.click("First");
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Open {
            stored_id: "s1".into()
        })
    );
    // The conversation loads.
    ui.state.apply_event(Event::Opened {
        stored_id: "s1".into(),
        messages: vec![],
    });
    ui.state.apply_event(Event::Delta("hello".into()));
    // Clicking the already-open chat is a no-op: no reload command, messages intact.
    ui.click("First");
    assert!(
        ui.commands.try_recv().is_err(),
        "re-opening the open chat must not reload it"
    );
    assert!(
        !ui.state.active_chat().messages.is_empty(),
        "its messages are kept"
    );
}

#[test]
fn right_click_opens_the_chat_menu_and_delete_removes_the_row() {
    crate::features::chat::agent_tree::reset_expansion();
    let mut ui = Ui::connected(Destination::Chat);
    ui.with_tree_sessions(vec![session("s1", "Keeper"), session("s2", "Doomed")]);
    ui.right_click("Doomed");
    assert!(ui.shows("Options for Doomed"), "the context menu opens");
    ui.click("Delete");
    assert_eq!(ui.writes.try_recv(), Ok(Write::DeleteSession("s2".into())));
    // Removed from the list at once.
    assert!(!ui.shows("Doomed"));
    assert!(ui.shows("Keeper"));
}

#[test]
fn the_options_button_also_opens_the_menu() {
    crate::features::chat::agent_tree::reset_expansion();
    let mut ui = Ui::connected(Destination::Chat);
    ui.with_tree_sessions(vec![session("s1", "Chat one")]);
    ui.click("Options for Chat one");
    assert!(ui.shows("Rename"));
    assert!(ui.shows("Delete"));
    // Opening the menu does not open the chat.
    assert!(ui.commands.try_recv().is_err());
}

#[test]
fn rename_commits_the_new_title() {
    crate::features::chat::agent_tree::reset_expansion();
    let mut ui = Ui::connected(Destination::Chat);
    ui.with_tree_sessions(vec![session("s1", "Old title")]);
    ui.right_click("Old title");
    ui.click("Rename");
    ui.frame();
    let field = crate::features::chat::session_list::rename_field("s1");
    ui.scene.set_field_value(&field, "Fresh title");
    ui.frame();
    // on_text_submit fires on Enter; drive it by focusing and pressing Enter via the field commit.
    ui.state.commit_rename("s1".into(), "Fresh title".into());
    assert_eq!(
        ui.writes.try_recv(),
        Ok(Write::RenameSession {
            id: "s1".into(),
            title: "Fresh title".into()
        })
    );
    assert!(ui.shows("Fresh title"));
}

#[test]
fn deleting_the_open_chat_falls_back_to_a_new_chat() {
    crate::features::chat::agent_tree::reset_expansion();
    let mut ui = Ui::connected(Destination::Chat);
    ui.with_tree_sessions(vec![session("s1", "Open one")]);
    ui.click("Open one");
    let _ = ui.commands.try_recv();
    ui.state.apply_event(Event::Opened {
        stored_id: "s1".into(),
        messages: vec![],
    });
    ui.state.delete_session("s1".into());
    assert_eq!(ui.writes.try_recv(), Ok(Write::DeleteSession("s1".into())));
    // The open session is forgotten (so a reconnect does not resume the deleted chat), then the
    // emptied last tab starts a fresh chat.
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Forget {
            stored_id: "s1".into()
        })
    );
    assert_eq!(ui.commands.try_recv(), Ok(Command::NewChat));
    assert!(ui.state.active_chat().session.is_none());
}

// ── tabs ────────────────────────────────────────────────────────────────────────────────────

/// A couple of saved conversations the tab tests can open.
fn two_sessions(ui: &Ui) {
    ui.state.sessions.set(Rc::new(vec![
        session("s1", "First"),
        session("s2", "Second"),
    ]));
}

/// Three saved conversations, for neighbour-selection tests.
fn three_sessions(ui: &Ui) {
    ui.state.sessions.set(Rc::new(vec![
        session("s1", "First"),
        session("s2", "Second"),
        session("s3", "Third"),
    ]));
}

#[test]
fn opening_two_sessions_yields_two_tabs_with_the_second_active() {
    let ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    // The first reuses the empty launch tab; the second opens a new tab and focuses it.
    ui.state.open_session("s1".into());
    ui.state.open_session("s2".into());
    assert_eq!(ui.state.tabs.get().len(), 2);
    assert_eq!(ui.state.active.get(), 1);
    assert_eq!(ui.state.active_chat().session.as_deref(), Some("s2"));
    assert_eq!(
        ui.state.tabs.get()[0].session.as_deref(),
        Some("s1"),
        "the first conversation stays in its own tab"
    );
}

#[test]
fn opening_an_already_open_session_focuses_its_tab() {
    let ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    ui.state.open_session("s1".into());
    ui.state.open_session("s2".into());
    // Drain the two Open commands those issued.
    let _ = ui.commands.try_recv();
    let _ = ui.commands.try_recv();
    // Re-opening the first focuses its existing tab: no duplicate, no reload.
    ui.state.open_session("s1".into());
    assert_eq!(ui.state.tabs.get().len(), 2, "no duplicate tab");
    assert_eq!(ui.state.active.get(), 0, "focus moves to the first tab");
    assert!(
        ui.commands.try_recv().is_err(),
        "focusing an open session sends no reload command"
    );
}

#[test]
fn new_chat_while_a_session_tab_is_open_adds_a_tab_and_keeps_the_old() {
    let ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    ui.state.open_session("s1".into());
    let _ = ui.commands.try_recv();
    ui.state.new_chat();
    assert_eq!(ui.commands.try_recv(), Ok(Command::NewChat));
    assert_eq!(ui.state.tabs.get().len(), 2);
    assert_eq!(ui.state.active.get(), 1);
    assert!(
        ui.state.active_chat().session.is_none(),
        "the new tab is an empty chat"
    );
    assert_eq!(
        ui.state.tabs.get()[0].session.as_deref(),
        Some("s1"),
        "the opened conversation is kept"
    );
}

#[test]
fn deleting_a_session_tab_closes_it_and_selects_a_neighbour() {
    let ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    ui.state.open_session("s1".into());
    ui.state.open_session("s2".into());
    let _ = ui.commands.try_recv();
    let _ = ui.commands.try_recv();
    // s2 is the active (right-most) tab; deleting it selects the neighbour on the left (s1).
    ui.state.delete_session("s2".into());
    assert_eq!(ui.writes.try_recv(), Ok(Write::DeleteSession("s2".into())));
    assert_eq!(ui.state.tabs.get().len(), 1);
    assert_eq!(ui.state.active.get(), 0);
    assert_eq!(ui.state.active_chat().session.as_deref(), Some("s1"));
    // The deleted tab's session is forgotten (stops its stream, keeps it off resume)...
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Forget {
            stored_id: "s2".into()
        })
    );
    // ...but closing one of several tabs does not start a new chat.
    assert!(ui.commands.try_recv().is_err());
}

#[test]
fn deleting_the_last_tab_leaves_one_empty_new_chat() {
    let ui = Ui::connected(Destination::Chat);
    ui.state
        .sessions
        .set(Rc::new(vec![session("s1", "Only one")]));
    ui.state.open_session("s1".into());
    let _ = ui.commands.try_recv();
    ui.state.delete_session("s1".into());
    assert_eq!(ui.writes.try_recv(), Ok(Write::DeleteSession("s1".into())));
    assert_eq!(ui.state.tabs.get().len(), 1, "exactly one tab remains");
    assert_eq!(ui.state.active.get(), 0);
    assert!(
        ui.state.active_chat().session.is_none(),
        "the remaining tab is an empty New chat"
    );
    // The deleted session is forgotten, then the emptied last tab starts a fresh chat.
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Forget {
            stored_id: "s1".into()
        })
    );
    assert_eq!(ui.commands.try_recv(), Ok(Command::NewChat));
}

#[test]
fn closing_the_active_middle_tab_selects_the_left_neighbour() {
    let ui = Ui::connected(Destination::Chat);
    three_sessions(&ui);
    // Open s1, s2, s3 as three tabs, then make the MIDDLE tab (s2) active.
    ui.state.open_session("s1".into());
    ui.state.open_session("s2".into());
    ui.state.open_session("s3".into());
    let _ = ui.commands.try_recv();
    let _ = ui.commands.try_recv();
    let _ = ui.commands.try_recv();
    ui.state.select_tab(1);
    assert_eq!(ui.state.active_chat().session.as_deref(), Some("s2"));
    // Closing the active middle tab selects the LEFT neighbour (s1), not the right (s3).
    ui.state.close_tab(1);
    assert_eq!(ui.state.tabs.get().len(), 2);
    assert_eq!(
        ui.state.active_chat().session.as_deref(),
        Some("s1"),
        "the left neighbour becomes active, not the right"
    );
}

#[test]
fn closing_a_tab_with_a_live_session_interrupts_its_stream() {
    let ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    ui.state.open_session("s1".into());
    ui.state.open_session("s2".into());
    let _ = ui.commands.try_recv();
    let _ = ui.commands.try_recv();
    // s1 is a background tab mid-reply; closing it must forget its session so the backend stops
    // generating into a tab that no longer exists (rather than silently discarding events).
    ui.state.close_tab(0);
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Forget {
            stored_id: "s1".into()
        }),
        "closing a live tab forgets/interrupts its session"
    );
    assert!(
        ui.state
            .tabs
            .get()
            .iter()
            .all(|t| t.session.as_deref() != Some("s1")),
        "its tab is gone"
    );
}

#[test]
fn a_delta_for_a_background_tab_updates_it_without_touching_the_active_tab() {
    let ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    ui.state.open_session("s1".into());
    ui.state.open_session("s2".into());
    let _ = ui.commands.try_recv();
    let _ = ui.commands.try_recv();
    // s1 is now the background tab; a tagged Delta for it must land on that tab only.
    ui.state.apply_routed(Routed {
        session: Some("s1".into()),
        event: Event::Delta("in the background".into()),
    });
    assert_eq!(
        ui.state.tabs.get()[0].messages.last().map(Message::text),
        Some("in the background"),
        "the background tab received the delta"
    );
    assert!(
        ui.state.active_chat().messages.is_empty(),
        "the active tab (s2) is untouched"
    );
}

// ── tab strip (the view) ────────────────────────────────────────────────────────────────────

#[test]
fn the_strip_shows_a_chip_per_open_tab_and_marks_the_active_one() {
    let mut ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    ui.state.open_session("s1".into());
    ui.state.open_session("s2".into());
    // Both titles are chips in the strip, and the active (s2) chip reads selected.
    assert!(ui.shows("First"));
    assert!(ui.shows("Second"));
    assert!(ui.shows_selected("Second"), "the active tab reads selected");
    assert!(
        !ui.shows_selected("First"),
        "the background tab is not selected"
    );
}

#[test]
fn clicking_a_background_tab_switches_to_it() {
    let mut ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    ui.state.open_session("s1".into());
    ui.state.open_session("s2".into());
    let _ = ui.commands.try_recv();
    let _ = ui.commands.try_recv();
    // s1 is the background tab; clicking its chip makes it active with no reload command.
    ui.click("First");
    assert_eq!(ui.state.active.get(), 0);
    assert_eq!(ui.state.active_chat().session.as_deref(), Some("s1"));
    assert!(ui.shows_selected("First"));
    assert!(
        ui.commands.try_recv().is_err(),
        "switching tabs sends no command"
    );
}

#[test]
fn clicking_a_tabs_close_control_removes_it_and_selects_a_neighbour() {
    let mut ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    ui.state.open_session("s1".into());
    ui.state.open_session("s2".into());
    let _ = ui.commands.try_recv();
    let _ = ui.commands.try_recv();
    // Close the active s2 chip via its × control; its neighbour s1 becomes active.
    ui.click("Close Second");
    assert_eq!(ui.state.tabs.get().len(), 1);
    assert_eq!(ui.state.active.get(), 0);
    assert_eq!(ui.state.active_chat().session.as_deref(), Some("s1"));
    // Closing a tab keeps the conversation in the sidebar (no delete write)...
    assert!(ui.writes.try_recv().is_err(), "the session is not deleted");
    // ...but it forgets the session so the backgrounded reply stops streaming into nothing.
    assert_eq!(
        ui.commands.try_recv(),
        Ok(Command::Forget {
            stored_id: "s2".into()
        })
    );
    assert!(
        ui.commands.try_recv().is_err(),
        "closing one of several tabs starts no new chat"
    );
}

#[test]
fn clicking_the_strips_plus_starts_a_new_chat_tab() {
    let mut ui = Ui::connected(Destination::Chat);
    two_sessions(&ui);
    ui.state.open_session("s1".into());
    let _ = ui.commands.try_recv();
    ui.click("New chat");
    assert_eq!(ui.commands.try_recv(), Ok(Command::NewChat));
    assert_eq!(ui.state.tabs.get().len(), 2);
    assert!(ui.state.active_chat().session.is_none());
}

// ── first launch ────────────────────────────────────────────────────────────────────────────

#[test]
fn first_launch_shows_setup_progress_and_retries_a_failure() {
    let mut ui = Ui::new(Destination::Chat);
    ui.state.apply_event(Event::Setup(
        "Downloading uv for aarch64-apple-darwin".into(),
    ));
    assert!(ui.shows("Setting up Hermes"));
    ui.state.apply_event(Event::SetupFailed(
        "installing Hermes failed: offline".into(),
    ));
    assert!(ui.shows("installing Hermes failed: offline"));
    ui.click("Try again");
    assert_eq!(ui.commands.try_recv(), Ok(Command::RetrySetup));
    ui.state.apply_event(Event::Connected);
    assert!(!ui.shows("Setting up Hermes"));
}
