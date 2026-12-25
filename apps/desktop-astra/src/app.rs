//! The root application view: reactive navigation state wired into the shell.
//!
//! Holds the current [`Destination`] and theme [`Mode`] as signals. The build closure reads them,
//! renders the shell with the active feature view, and the sidebar's `on_select` callback writes
//! the selection signal — so clicking a nav row swaps the content area on the next frame.

use astra::prelude::*;
use astra::reactive::CxSignal;

use std::rc::Rc;

use crate::api::model::{LocalModelsStatus, ModelOption, SessionSummary};
use crate::features;
use crate::features::chat::message::{ChatMessage, Role};
use crate::features::local_models::Action as LocalModelsAction;
use crate::shell::nav::Destination;
use crate::shell::shell;
use crate::theme::{Mode, Palette};

/// Logical size of the content region the chat view lays out within. The live app will derive this
/// from the window; fixed for now until window-size plumbing lands.
const CONTENT_W: f32 = 940.0;
const CONTENT_H: f32 = 700.0;

/// Reactive application state shared across frames. `CxSignal` is a `Copy` handle into the current
/// reactive runtime, so `AppState` is cheap to copy into build closures.
///
/// Per-feature data lives here as signals. `local_models` is `None` until the first status load,
/// which drives the pane's loading-vs-loaded rendering. A real app populates it from the API
/// client on a refresh tick; tests set it directly.
#[derive(Clone, Copy)]
pub struct AppState {
    pub destination: CxSignal<Destination>,
    pub mode: CxSignal<Mode>,
    pub local_models: CxSignal<Option<LocalModelsStatus>>,
    /// The active conversation transcript. `Rc<[..]>` so the `Copy` signal holds a cheap,
    /// cloneable snapshot rather than owning a growable Vec behind the handle.
    pub messages: CxSignal<Rc<Vec<ChatMessage>>>,
    /// The conversation sidebar list.
    pub sessions: CxSignal<Rc<Vec<SessionSummary>>>,
    /// The currently open session id, if any.
    pub active_session: CxSignal<Option<String>>,
    /// The model picker catalog.
    pub models: CxSignal<Rc<Vec<ModelOption>>>,
    /// The active global model's qualified id (`provider/model`), if set.
    pub active_model: CxSignal<Option<String>>,
}

impl AppState {
    /// Initial state: Chat selected, dark mode, no data loaded, empty transcript and session list.
    #[must_use]
    pub fn new() -> Self {
        Self {
            destination: signal(Destination::Chat),
            mode: signal(Mode::Dark),
            local_models: signal(None),
            messages: signal(Rc::new(Vec::new())),
            sessions: signal(Rc::new(Vec::new())),
            active_session: signal(None),
            models: signal(Rc::new(Vec::new())),
            active_model: signal(None),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// How many sessions the sidebar requests per load.
pub const SESSIONS_LIMIT: u32 = 50;

/// Apply a fetched [`BackendSnapshot`] to `state`'s signals. MUST run on the UI (reactive) thread.
/// Each present field replaces its signal; a `None` field (its fetch failed this tick) leaves the
/// signal unchanged, so a transient backend hiccup never blanks the UI.
pub fn apply_snapshot(snapshot: crate::api::refresh::BackendSnapshot, state: AppState) {
    if let Some(status) = snapshot.local_models {
        state.local_models.set(Some(status));
    }
    if let Some(sessions) = snapshot.sessions {
        state.sessions.set(std::rc::Rc::new(sessions));
    }
    if let Some(models) = snapshot.models {
        state.models.set(std::rc::Rc::new(models));
    }
}

/// Fold a decoded stream event into the transcript signal for the active session. UI-thread only.
/// Returns whether the transcript changed.
pub fn apply_stream_event(state: AppState, event: &crate::api::prompt::StreamEvent) -> bool {
    let session = state.active_session.get();
    let session_id = session.as_deref().unwrap_or("default");
    let mut messages: Vec<ChatMessage> = (*state.messages.get()).clone();
    if features::chat::message::apply_stream_event(&mut messages, session_id, event) {
        state.messages.set(Rc::new(messages));
        true
    } else {
        false
    }
}

/// Build the root view for `state`. Pure in `state`: given the same signals it produces the same
/// tree, so it can be mounted by `run_app` or driven headlessly in tests.
#[must_use]
pub fn root_view(state: AppState) -> impl View {
    let dest = state.destination.get();
    let mode = state.mode.get();
    let palette = mode.palette();
    // Keep the app-wide theme (widget painting) in sync with the mode signal: requested each build
    // so a dark/light toggle reskins scroll surfaces and controls, not just our own backgrounds.
    astra_app::set_app_theme(palette.to_tokens());
    let destination = state.destination;

    shell(
        dest,
        palette,
        move |picked| destination.set(picked),
        content_for(state, dest, palette),
    )
}

/// The content view for `dest`. Data-backed areas read their signal from `state`; the rest defer
/// to the stateless [`features::view_for`] dispatcher.
fn content_for(state: AppState, dest: Destination, palette: Palette) -> astra::widgets::ViewNode {
    use astra::widgets::View;
    let mut next = 0;
    match dest {
        Destination::Chat => chat_content(state, palette).into_node(&mut next),
        Destination::LocalModels => local_models_content(state, palette).into_node(&mut next),
        Destination::Settings => settings_content(state, palette).into_node(&mut next),
        Destination::Models => models_content(state, palette).into_node(&mut next),
    }
}

/// Models pane bound to the catalog + active-model signals. Selecting a row sets the active model.
fn models_content(state: AppState, palette: Palette) -> astra::widgets::ViewNode {
    use astra::widgets::View;
    let mut next = 0;
    let models = state.models.get();
    let active = state.active_model.get();
    let active_sig = state.active_model;
    features::models::models_view(
        &models,
        active.as_deref(),
        CONTENT_W,
        CONTENT_H,
        palette,
        move |qualified_id| active_sig.set(Some(qualified_id)),
    )
    .into_node(&mut next)
}

/// Settings pane bound to the theme mode signal: the Dark-theme toggle flips `mode`, repainting
/// the whole app with the other palette.
fn settings_content(state: AppState, palette: Palette) -> astra::widgets::ViewNode {
    use astra::widgets::View;
    let mut next = 0;
    let mode = state.mode.get();
    let mode_sig = state.mode;
    features::settings::settings_view(mode, palette, move || {
        mode_sig.set(match mode_sig.get() {
            Mode::Dark => Mode::Light,
            Mode::Light => Mode::Dark,
        });
    })
    .into_node(&mut next)
}

std::thread_local! {
    /// Outbound prompt sender, installed by `main` when a WebSocket prompt transport is connected.
    /// The chat submit handler sends a JSON-RPC `prompt.submit` through it; the assistant reply
    /// streams back via the transport's event channel (drained in the build closure). `None` when
    /// no backend is connected, in which case submit just records the user message locally.
    static PROMPT_OUT: std::cell::RefCell<Option<std::sync::mpsc::Sender<String>>> =
        const { std::cell::RefCell::new(None) };
}

/// Install (or clear) the outbound prompt sender. Called by `main` after connecting the WS
/// transport. UI thread only.
pub fn set_prompt_sender(sender: Option<std::sync::mpsc::Sender<String>>) {
    PROMPT_OUT.with(|cell| *cell.borrow_mut() = sender);
}

std::thread_local! {
    /// Monotonic counter for submission ids (idempotency keys). A counter plus the process-unique
    /// thread-local suffices without pulling a UUID dependency; the backend only needs uniqueness
    /// within a connection.
    static SUBMISSION_SEQ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A fresh submission id for a `prompt.submit`.
fn next_submission_id() -> String {
    SUBMISSION_SEQ.with(|c| {
        let n = c.get() + 1;
        c.set(n);
        format!("sub-{n}")
    })
}

/// Send a `prompt.submit` over the installed transport, if any. Returns whether it was sent.
fn send_prompt(session_id: &str, submission_id: &str, text: &str) -> bool {
    PROMPT_OUT.with(|cell| {
        if let Some(tx) = cell.borrow().as_ref() {
            let wire = crate::api::prompt::build_submit(session_id, submission_id, text).to_wire();
            return tx.send(wire).is_ok();
        }
        false
    })
}

/// Chat pane bound to the transcript signal. Submitting appends the user message, then either
/// sends it to the backend over the prompt transport (the assistant reply streams in via
/// `apply_stream_event`) or, when no backend is connected, stops there.
fn chat_content(state: AppState, palette: Palette) -> astra::widgets::ViewNode {
    use astra::widgets::View;
    let mut next = 0;
    let messages = state.messages.get();
    let sessions = state.sessions.get();
    let active = state.active_session.get();
    let msgs = state.messages;
    let active_sig = state.active_session;
    let active_for_submit = active.clone();
    features::chat::conversation_view(
        &sessions,
        active.as_deref(),
        &messages,
        CONTENT_W,
        CONTENT_H,
        palette,
        move |text| {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return;
            }
            let mut updated: Vec<ChatMessage> = (*msgs.get()).clone();
            updated.push(ChatMessage::new(Role::User, trimmed));
            msgs.set(Rc::new(updated));
            // Route to the backend when connected; the reply streams back as message.* events.
            // The session id defaults to "default" when none is selected (new conversation).
            let session = active_for_submit.as_deref().unwrap_or("default");
            let submission_id = next_submission_id();
            send_prompt(session, &submission_id, trimmed);
        },
        move |session_id| active_sig.set(Some(session_id)),
    )
    .into_node(&mut next)
}

/// Local Models pane bound to the status signal: its loaded view when status is present (actions
/// write intent back through `on_action`), otherwise the loading placeholder.
fn local_models_content(state: AppState, palette: Palette) -> astra::widgets::ViewNode {
    use astra::widgets::View;
    let mut next = 0;
    match state.local_models.get() {
        Some(status) => features::local_models::status_view(
            status,
            palette,
            move |action| apply_local_models_action(state, action),
            move |engine_name| select_local_engine(state, engine_name),
        )
        .into_node(&mut next),
        None => features::local_models::loading_view(palette).into_node(&mut next),
    }
}

/// Switch the active local inference engine. Optimistically updates the status signal's `engine`
/// field for immediate feedback, then requests the backend mutation; the poller's next tick
/// reconciles with the server's real state. UI thread only.
fn select_local_engine(state: AppState, engine_name: String) {
    if let Some(mut status) = state.local_models.get() {
        status.engine = Some(engine_name.clone());
        state.local_models.set(Some(status));
    }
    send_local_mutation(crate::api::refresh::LocalModelsMutation::SetEngine(
        engine_name,
    ));
}

std::thread_local! {
    /// Sender for local-models write requests, installed by `main` when a backend is connected.
    /// The pane actions send a mutation; a worker thread POSTs it and the poller reflects the
    /// result. `None` when no backend is connected (the UI still updates optimistically).
    static LOCAL_MODELS_OUT: std::cell::RefCell<
        Option<std::sync::mpsc::Sender<crate::api::refresh::LocalModelsMutation>>,
    > = const { std::cell::RefCell::new(None) };
}

/// Install (or clear) the local-models mutation sender. Called by `main`. UI thread only.
pub fn set_local_models_sender(
    sender: Option<std::sync::mpsc::Sender<crate::api::refresh::LocalModelsMutation>>,
) {
    LOCAL_MODELS_OUT.with(|cell| *cell.borrow_mut() = sender);
}

/// Send a local-models mutation over the installed worker channel, if any.
fn send_local_mutation(mutation: crate::api::refresh::LocalModelsMutation) {
    LOCAL_MODELS_OUT.with(|cell| {
        if let Some(tx) = cell.borrow().as_ref() {
            let _ = tx.send(mutation);
        }
    });
}

/// Handle a Local Models pane action: update the status signal optimistically for immediate
/// feedback, then request the matching backend write (off-thread via the mutation worker). The
/// poller's next tick reconciles with the server. `ApplyUpdate` has no dedicated write endpoint
/// yet, so it only clears the local flag.
fn apply_local_models_action(state: AppState, action: LocalModelsAction) {
    use crate::api::refresh::LocalModelsMutation;
    let Some(mut status) = state.local_models.get() else {
        return;
    };
    match action {
        LocalModelsAction::StartServer => {
            status.server_running = true;
            send_local_mutation(LocalModelsMutation::StartServer);
        }
        LocalModelsAction::StopServer => {
            status.server_running = false;
            status.active_model_id = None;
            send_local_mutation(LocalModelsMutation::StopServer);
        }
        LocalModelsAction::InstallRuntime => {
            status.runtime_installed = true;
            send_local_mutation(LocalModelsMutation::InstallRuntime);
        }
        LocalModelsAction::ApplyUpdate => status.update_available = false,
    }
    state.local_models.set(Some(status));
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: 1100.0,
            max_height: 720.0,
        })
    }

    #[test]
    fn starts_on_the_chat_area() {
        let state = AppState::new();
        let mut s = scene();
        let frame = s.render_with(move || root_view(state));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == features::chat::AREA_LABEL),
            "the app should open on the Chat area"
        );
    }

    #[test]
    fn clicking_a_nav_row_switches_the_content_area() {
        let state = AppState::new();
        let mut s = scene();
        s.render_with(move || root_view(state));

        // Click "Local Models" in the rail, then rebuild and confirm its area is mounted.
        assert!(s.click_label_action(Destination::LocalModels.label()));
        let frame = s.render_with(move || root_view(state));
        assert_eq!(state.destination.get(), Destination::LocalModels);
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == features::local_models::AREA_LABEL),
            "content area should switch to Local Models after clicking its nav row"
        );
    }

    #[test]
    fn local_models_pane_shows_loading_until_status_arrives_then_renders_it() {
        let state = AppState::new();
        state.destination.set(Destination::LocalModels);
        let mut s = scene();

        // No status yet → loading placeholder, no action button.
        let frame = s.render_with(move || root_view(state));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label.contains("Loading runtime status")),
            "pane should show its loading state before status loads"
        );

        // Status arrives: runtime installed, server stopped → Start action appears.
        state.local_models.set(Some(LocalModelsStatus {
            enabled: true,
            tag: "b4242".into(),
            runtime_installed: true,
            runtime_backend: Some("cuda".into()),
            server_running: false,
            server_base_url: None,
            active_model_id: None,
            update_available: false,
            engine: None,
            available_engines: Vec::new(),
        }));
        let frame = s.render_with(move || root_view(state));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == features::local_models::Action::StartServer.label()),
            "loaded, stopped runtime should offer Start"
        );
    }

    #[test]
    fn pane_actions_send_backend_mutations_when_a_worker_is_wired() {
        use crate::api::refresh::LocalModelsMutation;
        let state = AppState::new();
        let (tx, rx) = std::sync::mpsc::channel::<LocalModelsMutation>();
        set_local_models_sender(Some(tx));

        // Start the server from the pane → optimistic running + a StartServer mutation sent.
        state.local_models.set(Some(LocalModelsStatus {
            enabled: true,
            tag: "b1".into(),
            runtime_installed: true,
            runtime_backend: None,
            server_running: false,
            server_base_url: None,
            active_model_id: None,
            update_available: false,
            engine: Some("llamacpp".into()),
            available_engines: Vec::new(),
        }));
        apply_local_models_action(state, LocalModelsAction::StartServer);
        assert!(
            state.local_models.get().unwrap().server_running,
            "optimistic update"
        );
        assert_eq!(rx.try_recv(), Ok(LocalModelsMutation::StartServer));

        // Select an engine → SetEngine mutation.
        select_local_engine(state, "uzu".into());
        assert_eq!(
            rx.try_recv(),
            Ok(LocalModelsMutation::SetEngine("uzu".into()))
        );

        set_local_models_sender(None); // reset the thread-local for other tests
    }

    #[test]
    fn selecting_an_engine_in_the_pane_updates_the_active_engine() {
        use crate::api::model::EngineInfo;
        let state = AppState::new();
        state.destination.set(Destination::LocalModels);
        state.local_models.set(Some(LocalModelsStatus {
            enabled: true,
            tag: "b4242".into(),
            runtime_installed: true,
            runtime_backend: Some("cuda".into()),
            server_running: true,
            server_base_url: None,
            active_model_id: None,
            update_available: false,
            engine: Some("llamacpp".into()),
            available_engines: vec![
                EngineInfo {
                    name: "llamacpp".into(),
                    available: true,
                },
                EngineInfo {
                    name: "uzu".into(),
                    available: true,
                },
            ],
        }));
        let mut s = scene();
        s.render_with(move || root_view(state));
        assert!(s.click_label_action("Mirai Uzu"));
        assert_eq!(
            state.local_models.get().expect("status").engine.as_deref(),
            Some("uzu"),
            "selecting Mirai Uzu should switch the active engine"
        );
    }

    #[test]
    fn starting_the_server_from_the_pane_flips_status_to_running() {
        let state = AppState::new();
        state.destination.set(Destination::LocalModels);
        state.local_models.set(Some(LocalModelsStatus {
            enabled: true,
            tag: "b4242".into(),
            runtime_installed: true,
            runtime_backend: Some("cuda".into()),
            server_running: false,
            server_base_url: None,
            active_model_id: None,
            update_available: false,
            engine: None,
            available_engines: Vec::new(),
        }));
        let mut s = scene();
        s.render_with(move || root_view(state));

        assert!(s.click_label_action(features::local_models::Action::StartServer.label()));
        assert!(
            state
                .local_models
                .get()
                .expect("status present")
                .server_running,
            "clicking Start should transition the runtime to running"
        );

        // Rebuild: the pane now offers Stop.
        let frame = s.render_with(move || root_view(state));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == features::local_models::Action::StopServer.label()),
            "a running runtime should offer Stop"
        );
    }

    #[test]
    fn submitting_in_the_composer_appends_the_message_to_the_transcript() {
        let state = AppState::new(); // starts on Chat
        let mut s = scene();
        s.render_with(move || root_view(state));

        // Type into the composer and press Enter.
        assert!(s.focus_field(crate::features::chat::composer::COMPOSER_FIELD_ID));
        s.set_field_value(
            crate::features::chat::composer::COMPOSER_FIELD_ID,
            "what time is it?",
        );
        let outcome = s.dispatch(astra::prelude::UiEvent::KeyDown {
            key: "Enter".into(),
            mods: astra::events::KeyMods::default(),
        });
        assert!(outcome.handled);

        // The transcript now holds the user message. With no prompt transport connected in the
        // test, no assistant reply is synthesized — it would stream in via message.* events.
        let msgs = state.messages.get();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].role, Role::User);
        assert_eq!(msgs[0].text, "what time is it?");

        // And a re-render shows the user's bubble.
        let frame = s.render_with(move || root_view(state));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == "You: what time is it?"),
            "the submitted message should appear in the transcript"
        );
    }

    #[test]
    fn submit_sends_over_the_prompt_transport_when_connected() {
        use crate::api::prompt::StreamEvent;

        let state = AppState::new();
        // Install a fake outbound sender capturing the submitted wire frames.
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        set_prompt_sender(Some(tx));

        let mut s = scene();
        s.render_with(move || root_view(state));
        s.focus_field(crate::features::chat::composer::COMPOSER_FIELD_ID);
        s.set_field_value(crate::features::chat::composer::COMPOSER_FIELD_ID, "ping");
        s.dispatch(astra::prelude::UiEvent::KeyDown {
            key: "Enter".into(),
            mods: astra::events::KeyMods::default(),
        });

        // The user message appended, and a prompt.submit was sent over the transport.
        assert_eq!(state.messages.get().len(), 1);
        let wire = rx
            .try_recv()
            .expect("a prompt.submit should have been sent");
        let v: serde_json::Value = serde_json::from_str(&wire).unwrap();
        assert_eq!(v["method"], "prompt.submit");
        assert_eq!(v["params"]["input"], "ping");

        // A streamed reply folds into the transcript (session "default" when none selected).
        apply_stream_event(
            state,
            &StreamEvent::Start {
                session_id: "default".into(),
            },
        );
        apply_stream_event(
            state,
            &StreamEvent::Delta {
                session_id: "default".into(),
                text: "pong".into(),
            },
        );
        let msgs = state.messages.get();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[1].role, Role::Assistant);
        assert_eq!(msgs[1].text, "pong");

        set_prompt_sender(None); // reset the thread-local for other tests
    }

    #[test]
    fn fetch_then_apply_populates_signals_from_the_backend() {
        use crate::api::client::{ApiClient, FakeTransport};
        use crate::api::refresh::fetch_snapshot;

        let transport = FakeTransport::new()
            .with_ok(
                "/api/local-models/status",
                r#"{"enabled":true,"runtime_installed":true,"server_running":true}"#,
            )
            .with_ok(
                "/api/sessions?limit=50&offset=0",
                r#"{"sessions":[{"id":"s1","title":"First chat","message_count":3}]}"#,
            )
            .with_ok(
                "/api/model/options",
                r#"{"models":[{"provider":"openai","model":"gpt-4o","configured":true}]}"#,
            );
        let client = ApiClient::new(transport);

        let state = AppState::new();
        let snapshot = fetch_snapshot(&client, SESSIONS_LIMIT);
        assert!(
            snapshot.errors.is_empty(),
            "all three fakes succeed: {:?}",
            snapshot.errors
        );
        apply_snapshot(snapshot, state);
        assert_eq!(
            state.local_models.get().expect("status").readiness_label(),
            "Running"
        );
        assert_eq!(state.sessions.get().len(), 1);
        assert_eq!(state.sessions.get()[0].display_title(), "First chat");
        assert_eq!(state.models.get().len(), 1);
    }

    #[test]
    fn apply_snapshot_is_resilient_to_a_failing_endpoint() {
        use crate::api::client::{ApiClient, FakeTransport};
        use crate::api::refresh::fetch_snapshot;

        // Sessions succeeds; the other two fail at the transport. The good one still lands.
        let transport = FakeTransport::new()
            .with_ok(
                "/api/sessions?limit=50&offset=0",
                r#"{"sessions":[{"id":"s1","title":"Kept","message_count":1}]}"#,
            )
            .with_transport_failure("/api/local-models/status", "down")
            .with_transport_failure("/api/model/options", "down");
        let client = ApiClient::new(transport);

        let state = AppState::new();
        let snapshot = fetch_snapshot(&client, SESSIONS_LIMIT);
        assert_eq!(snapshot.errors.len(), 2, "two endpoints failed");
        apply_snapshot(snapshot, state);
        assert_eq!(
            state.sessions.get().len(),
            1,
            "the healthy endpoint still populated"
        );
        assert!(
            state.local_models.get().is_none(),
            "failed endpoint left its signal unchanged"
        );
    }

    #[test]
    fn clicking_a_session_in_the_sidebar_sets_the_active_session() {
        let state = AppState::new(); // on Chat
        state.sessions.set(Rc::new(vec![
            SessionSummary {
                id: "a".into(),
                title: Some("Deploy plan".into()),
                preview: None,
                message_count: 2,
                pinned: false,
                unread: false,
                last_active: 2,
            },
            SessionSummary {
                id: "b".into(),
                title: Some("Bug triage".into()),
                preview: None,
                message_count: 1,
                pinned: false,
                unread: false,
                last_active: 1,
            },
        ]));
        let mut s = scene();
        s.render_with(move || root_view(state));
        assert!(s.click_label_action("Bug triage"));
        assert_eq!(state.active_session.get().as_deref(), Some("b"));
    }

    #[test]
    fn empty_submissions_are_ignored() {
        let state = AppState::new();
        let mut s = scene();
        s.render_with(move || root_view(state));
        s.focus_field(crate::features::chat::composer::COMPOSER_FIELD_ID);
        s.set_field_value(crate::features::chat::composer::COMPOSER_FIELD_ID, "   ");
        s.dispatch(astra::prelude::UiEvent::KeyDown {
            key: "Enter".into(),
            mods: astra::events::KeyMods::default(),
        });
        assert!(
            state.messages.get().is_empty(),
            "whitespace-only submit adds nothing"
        );
    }

    #[test]
    fn switching_theme_mode_repaints_with_the_other_palette() {
        let state = AppState::new();
        let mut s = scene();
        s.render_with(move || root_view(state));
        state.mode.set(Mode::Light);
        let frame = s.render_with(move || root_view(state));
        // The Chat area is still mounted; the palette change is a repaint, not a remount.
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label == features::chat::AREA_LABEL));
    }
}
