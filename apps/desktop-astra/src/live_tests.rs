//! Drives the real UI against a real Hermes backend with a working model. Ignored by default:
//! `HERMES_BIN=… cargo test -- --ignored --nocapture`

use std::sync::mpsc;
use std::time::{Duration, Instant};

use astra::events::{KeyMods, UiEvent};
use astra::prelude::*;
use astra::testing::TestScene;

use crate::api::backend::BackendProcess;
use crate::app::{connect_outbox, root_view, AppState, Outbox};
use crate::features::chat::{composer, Connection};

struct Live {
    state: AppState,
    scene: TestScene,
    events: mpsc::Receiver<crate::api::gateway::Routed>,
    snapshots: mpsc::Receiver<crate::api::rest::Snapshot>,
}

impl Live {
    fn frame(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            self.state.apply_routed(event);
        }
        while let Ok(snapshot) = self.snapshots.try_recv() {
            self.state.apply_snapshot(snapshot);
        }
        let state = self.state;
        self.scene
            .render_with(move || root_view(state, (1180.0, 760.0)));
    }

    fn until(&mut self, what: &str, done: impl Fn(AppState) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(600);
        while !done(self.state) {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what}: {:?}",
                self.state.active_chat()
            );
            std::thread::sleep(Duration::from_millis(50));
            self.frame();
        }
    }

    fn type_and_enter(&mut self, value: &str) {
        self.frame();
        assert!(self.scene.focus_field(composer::FIELD));
        for c in value.chars() {
            let key = c.to_string();
            self.scene.dispatch(UiEvent::KeyDown {
                key,
                mods: KeyMods::default(),
            });
        }
        self.scene.dispatch(UiEvent::KeyDown {
            key: "Enter".into(),
            mods: KeyMods::default(),
        });
        self.frame();
    }
}

fn launch() -> (Live, BackendProcess) {
    let process = BackendProcess::default();
    let (commands, command_rx) = mpsc::channel();
    let (writes, write_rx) = mpsc::channel();
    let (event_tx, events) = mpsc::channel();
    let (snapshot_tx, snapshots) = mpsc::channel();
    let (endpoint_tx, endpoint_rx) = mpsc::channel();
    connect_outbox(Outbox { commands, writes });
    crate::api::socket::spawn(process.clone(), command_rx, event_tx, endpoint_tx, || {});
    crate::api::rest::spawn(endpoint_rx, write_rx, snapshot_tx, || {});
    let scene = TestScene::new(Constraints {
        max_width: 1180.0,
        max_height: 760.0,
    });
    let live = Live {
        state: AppState::new(),
        scene,
        events,
        snapshots,
    };
    (live, process)
}

#[test]
#[ignore = "needs a real backend and model"]
fn chats_with_a_real_backend_and_reopens_the_conversation() {
    let (mut live, process) = launch();

    live.until("the connection", |s| {
        s.active_chat().connection == Connection::Up
    });
    live.until("the model catalog", |s| !s.catalog.get().model.is_empty());
    live.until("local status", |s| s.local.get().is_some());
    println!("model: {}", live.state.catalog.get().model);
    println!(
        "engines: {:?}",
        live.state.local.get().map(|l| l.available_engines.clone())
    );

    live.type_and_enter("Say hello in five words.");
    live.until("a reply", |s| {
        let chat = s.active_chat();
        !chat.busy && chat.messages.len() >= 2
    });
    let reply = live.state.active_chat().messages[1].text().to_owned();
    println!("reply: {reply}");
    assert!(!reply.is_empty());

    live.until("the saved session", |s| !s.sessions.get().is_empty());
    let saved = live.state.sessions.get()[0].id.clone();
    live.state.new_chat();
    live.frame();
    assert!(live.state.active_chat().messages.is_empty());
    live.state.open_session(saved);
    live.until("history", |s| s.active_chat().messages.len() >= 2);
    assert_eq!(live.state.active_chat().messages[1].text(), reply);
    process.stop();

    // A second launch lists the saved conversation before anything is typed.
    let (mut again, process) = launch();
    again.until("saved sessions after relaunch", |s| {
        !s.sessions.get().is_empty()
    });
    process.stop();
}

/// A backend that dies is relaunched on its own, so the app recovers instead of sitting on a dead
/// port. Kills the child mid-session and waits for a fresh connection and live status.
#[test]
#[ignore = "needs a real backend"]
fn a_dead_backend_is_relaunched() {
    let (mut live, process) = launch();
    live.until("the first connection", |s| {
        s.active_chat().connection == Connection::Up
    });
    live.until("local status", |s| s.local.get().is_some());

    process.kill_in_place();
    // The next reads fail, so a failure notice appears…
    live.until("a connection failure is surfaced", |s| {
        matches!(s.active_chat().connection, Connection::Down(_))
            || s.notice.get().is_some_and(|n| !n.ok)
    });
    // …then the socket thread relaunches the backend and reconnects.
    live.until("the backend is back", |s| {
        s.active_chat().connection == Connection::Up && s.local.get().is_some()
    });
    assert!(process.is_running(), "a fresh backend should be running");
    process.stop();
}

/// Switch the managed runtime to mirai uzu from the Local Models pane, then chat through it.
/// Needs `HERMES_MIRAI_BIN` pointing at a `mirai` (the real one on Apple Silicon, or
/// `tests/hermes_cli/fake_mirai.py` behind a Python shebang elsewhere).
#[test]
#[ignore = "needs a real backend and a mirai binary"]
fn switches_to_uzu_from_the_pane_and_chats_through_it() {
    use crate::features::local_models::ENGINE_MODEL_FIELD;
    use crate::shell::nav::Destination;

    let model = std::env::var("UZU_MODEL").unwrap_or_else(|_| "trymirai/Qwen3.5-0.8B-M".into());
    let (mut live, process) = launch();
    live.until("the connection", |s| {
        s.active_chat().connection == Connection::Up
    });
    live.until("uzu installed", |s| {
        s.local.get().is_some_and(|l| {
            l.available_engines
                .iter()
                .any(|e| e.name == "uzu" && e.installed)
        })
    });

    live.state.destination.set(Destination::LocalModels);
    live.frame();
    assert!(live.scene.click_label_action("mirai uzu"));
    live.until("uzu selected", |s| {
        s.local
            .get()
            .is_some_and(|l| l.engine.as_deref() == Some("uzu"))
    });
    live.frame();
    live.scene
        .set_field_value(ENGINE_MODEL_FIELD, model.clone());
    assert!(live.scene.click_label_action("Start mirai uzu"));
    live.until("uzu serving", |s| {
        s.local
            .get()
            .is_some_and(|l| l.server_running && l.serving_engine.as_deref() == Some("uzu"))
    });
    live.until("the uzu model as default", |s| {
        s.catalog.get().model == model
    });
    println!("status: {:?}", live.state.local.get());

    live.state.destination.set(Destination::Chat);
    live.state.new_chat();
    live.type_and_enter("Hello uzu");
    live.until("a reply", |s| {
        let chat = s.active_chat();
        !chat.busy && chat.messages.len() >= 2
    });
    let reply = live.state.active_chat().messages[1].text().to_owned();
    println!("reply: {reply}");
    assert!(!reply.is_empty());
    process.stop();
}

/// A backend that exits during startup surfaces its own error, not a bare "exited".
#[test]
#[ignore = "uses a fake crashing hermes"]
fn a_crash_at_startup_reports_the_backends_error() {
    std::env::set_var("HERMES_BIN", "/tmp/crash-hermes");
    let process = BackendProcess::default();
    let err = crate::api::backend::connect_or_launch(&process, &|_| {}).unwrap_err();
    println!("err: {err}");
    assert!(err.contains("gateway failed to bind"), "{err}");
}

/// A stale backend from a previous run is settled automatically: with one already holding the
/// host, connect_or_launch stops it and brings up a fresh one instead of failing.
#[test]
#[ignore = "needs a real backend"]
fn a_stale_backend_is_settled_automatically() {
    use crate::api::backend::connect_or_launch;
    // A first backend holds the host.
    let stale = BackendProcess::default();
    let first = connect_or_launch(&stale, &|l| println!("stale: {l}")).expect("first backend");
    println!("stale on {}", first.authority);

    // A second launch (a fresh app) must recover rather than fail.
    let process = BackendProcess::default();
    let fresh =
        connect_or_launch(&process, &|l| println!("fresh: {l}")).expect("recovered backend");
    println!("fresh on {}", fresh.authority);
    assert!(process.is_running(), "a backend we own should be running");
    process.stop();
    stale.stop();
}

/// The conflict-recovery path itself: a fake hermes that refuses while a marker exists, honors
/// --stop, then starts. connect_or_launch must stop the stale one and come up.
#[test]
#[ignore = "uses a fake flaky hermes"]
fn conflict_recovery_stops_and_retries() {
    use crate::api::backend::connect_or_launch;
    std::env::set_var("HERMES_BIN", "/projects/sandbox/fakebin/flaky-hermes");
    let _ = std::fs::remove_file("/projects/sandbox/fakebin/flaky.state");
    // Pre-create the marker so the FIRST attempt sees "already running".
    std::fs::write("/projects/sandbox/fakebin/flaky.state", "x").unwrap();
    let process = BackendProcess::default();
    let lines = std::cell::RefCell::new(Vec::new());
    let endpoint = connect_or_launch(&process, &|l| {
        println!("p: {l}");
        lines.borrow_mut().push(l);
    })
    .expect("recovered");
    assert_eq!(endpoint.authority, "127.0.0.1:55999");
    assert!(
        lines
            .borrow()
            .iter()
            .any(|l| l.contains("previous Hermes backend is still running")),
        "{:?}",
        lines.borrow()
    );
    process.stop();
}
