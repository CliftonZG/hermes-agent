//! Application state and the root view.
//!
//! State changes only on the UI thread: clicks call methods here, and the background threads'
//! events and snapshots are applied here. Outbound work goes through [`Outbox`].

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;

use astra::prelude::*;
use astra::reactive::CxSignal;
use astra::widgets::{request_scroll_offset, View, ViewNode};

use crate::api::gateway::{Command, Event, Routed};
use crate::api::model::{
    GatewayConnections, Job, LocalModelsStatus, ModelCatalog, SessionSummary, SidebarSessions,
};
use crate::api::rest::{Notice, Snapshot, Write};
use crate::design::{self, DesignSystem, Mode, Prefs, Theme};
use crate::features;
use crate::features::chat::{ChatState, Connection, Message};
use crate::shell::nav::Destination;
use crate::shell::rail::Status;
use crate::shell::shell;
use crate::ui::Tone;

/// Channels to the background threads.
#[derive(Clone)]
pub struct Outbox {
    pub commands: Sender<Command>,
    pub writes: Sender<Write>,
}

thread_local! {
    static OUTBOX: RefCell<Option<Outbox>> = const { RefCell::new(None) };
}

pub fn connect_outbox(outbox: Outbox) {
    OUTBOX.with(|o| *o.borrow_mut() = Some(outbox));
}

fn command(command: Command) {
    OUTBOX.with(|o| {
        if let Some(outbox) = o.borrow().as_ref() {
            let _ = outbox.commands.send(command);
        }
    });
}

pub fn write(write: Write) {
    OUTBOX.with(|o| {
        if let Some(outbox) = o.borrow().as_ref() {
            let _ = outbox.writes.send(write);
        }
    });
}

/// Scroll id of the transcript, so new output can be followed.
pub const TRANSCRIPT: &str = "chat.transcript";

/// Provider slugs that mean the managed local runtime.
const LOCAL_PROVIDERS: [&str; 3] = ["llamacpp", "llama.cpp", "llama-cpp"];

/// The design systems on offer and the person's appearance choices.
#[derive(Debug, Clone)]
pub struct Appearance {
    pub systems: Vec<DesignSystem>,
    /// JSON design systems that failed to load, with why.
    pub problems: Vec<String>,
    pub prefs: Prefs,
    /// The design system whose fonts were bound at launch (fonts change on the next launch).
    pub launched_with: String,
}

impl Appearance {
    /// The built-ins only, with default choices: for tests and screenshots.
    #[cfg(test)]
    #[must_use]
    pub fn builtin() -> Self {
        Self {
            systems: vec![design::portal::system(), design::classic::system()],
            problems: Vec::new(),
            prefs: Prefs::default(),
            launched_with: "hermes-portal".into(),
        }
    }

    /// Built-ins plus the user's JSON systems, and the saved choices.
    #[must_use]
    pub fn load() -> Self {
        let (systems, problems) = design::load_all(&design::user_dir());
        let prefs = Prefs::load();
        Self {
            launched_with: prefs.design_system.clone(),
            systems,
            problems,
            prefs,
        }
    }

    #[must_use]
    pub fn system(&self) -> &DesignSystem {
        self.systems
            .iter()
            .find(|s| s.name == self.prefs.design_system)
            .unwrap_or(&self.systems[0])
    }

    #[must_use]
    pub fn theme(&self) -> Theme {
        self.system().theme(self.prefs.mode, &self.prefs.accent)
    }
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub destination: CxSignal<Destination>,
    pub appearance: CxSignal<Rc<Appearance>>,
    /// The open conversations, one per tab, in strip order. Always non-empty.
    pub tabs: CxSignal<Rc<Vec<Rc<ChatState>>>>,
    /// Index of the active tab in `tabs`. Kept in range by every mutator.
    pub active: CxSignal<usize>,
    pub sessions: CxSignal<Rc<Vec<SessionSummary>>>,
    pub catalog: CxSignal<Rc<ModelCatalog>>,
    pub local: CxSignal<Option<Rc<LocalModelsStatus>>>,
    pub jobs: CxSignal<Rc<Vec<Job>>>,
    /// The stored gateway connections (devices) for the tree.
    pub connections: CxSignal<Rc<GatewayConnections>>,
    /// The sessions grouped by agent/profile for the sidebar tree.
    pub sidebar: CxSignal<Rc<SidebarSessions>>,
    /// The last action outcome or read failure, shown until the next refresh.
    pub notice: CxSignal<Option<Notice>>,
    /// The local server was started once on launch for a local default model.
    warmed: CxSignal<bool>,
    /// The engine the user just picked, shown as selected until a snapshot confirms it. Keeps the
    /// pane responsive while the write round-trips (or while the backend is still starting).
    pending_engine: CxSignal<Option<String>>,
    /// The chat whose context menu is open, if any.
    pub menu_session: CxSignal<Option<String>>,
    /// The chat being renamed inline, if any.
    pub renaming: CxSignal<Option<String>>,
}

impl AppState {
    #[cfg(test)]
    #[must_use]
    pub fn new() -> Self {
        Self::with_appearance(Appearance::builtin())
    }

    #[must_use]
    pub fn with_appearance(appearance: Appearance) -> Self {
        Self {
            destination: signal(Destination::Chat),
            appearance: signal(Rc::new(appearance)),
            tabs: signal(Rc::new(vec![Rc::new(ChatState::default())])),
            active: signal(0),
            sessions: signal(Rc::default()),
            catalog: signal(Rc::default()),
            local: signal(None),
            jobs: signal(Rc::default()),
            connections: signal(Rc::default()),
            sidebar: signal(Rc::default()),
            notice: signal(None),
            warmed: signal(false),
            pending_engine: signal(None),
            menu_session: signal(None),
            renaming: signal(None),
        }
    }

    /// Tests: skip the launch warm-up.
    #[cfg(test)]
    pub fn warm_done(self) {
        self.warmed.set(true);
    }

    #[must_use]
    pub fn theme(self) -> Theme {
        self.appearance.get().theme()
    }

    #[must_use]
    pub fn mode(self) -> Mode {
        self.appearance.get().prefs.mode
    }

    fn update_prefs(self, change: impl FnOnce(&mut Prefs)) {
        let mut appearance = (*self.appearance.get()).clone();
        change(&mut appearance.prefs);
        appearance.prefs.save_if_live();
        self.appearance.set(Rc::new(appearance));
    }

    pub fn toggle_theme(self) {
        self.update_prefs(|p| p.mode = p.mode.toggled());
    }

    pub fn set_mode(self, mode: Mode) {
        self.update_prefs(|p| p.mode = mode);
    }

    pub fn set_design_system(self, name: String) {
        self.update_prefs(|p| {
            p.design_system = name;
            p.accent.clear();
        });
    }

    pub fn set_accent(self, name: String) {
        self.update_prefs(|p| p.accent = name);
    }

    /// The active tab's conversation. `active` is kept in range by the mutators, but clamp here too
    /// so a stale index can never panic.
    #[must_use]
    pub fn active_chat(self) -> Rc<ChatState> {
        let tabs = self.tabs.get();
        let index = self.active.get().min(tabs.len().saturating_sub(1));
        tabs[index].clone()
    }

    /// The active tab's index, clamped into range.
    fn active_index(self) -> usize {
        self.active
            .get()
            .min(self.tabs.get().len().saturating_sub(1))
    }

    /// Replace a tab's conversation with a changed copy, rebuilding the Vec with the new `Rc` at
    /// `index`. Does not touch the scroll: callers that mutate the active tab should scroll
    /// themselves (via `update_chat`), background tabs must not yank the active view.
    fn set_tab(self, index: usize, chat: ChatState) {
        let mut tabs: Vec<Rc<ChatState>> = (*self.tabs.get()).clone();
        if index < tabs.len() {
            tabs[index] = Rc::new(chat);
            self.tabs.set(Rc::new(tabs));
        }
    }

    /// Mutate the ACTIVE tab and follow the transcript to the bottom.
    fn update_chat(self, change: impl FnOnce(&mut ChatState)) {
        let index = self.active_index();
        let mut chat = (*self.active_chat()).clone();
        change(&mut chat);
        self.set_tab(index, chat);
        request_scroll_offset(TRANSCRIPT, 0.0, f32::MAX);
    }

    /// Mutate a specific tab WITHOUT forcing a scroll. Used when routing events to a possibly
    /// background tab, so a streaming reply on one tab never yanks the active tab's view.
    fn update_tab(self, index: usize, change: impl FnOnce(&mut ChatState)) {
        let tabs = self.tabs.get();
        let Some(existing) = tabs.get(index) else {
            return;
        };
        let mut chat = (**existing).clone();
        change(&mut chat);
        self.set_tab(index, chat);
        // Only the active tab follows its transcript; a background update must not scroll.
        if index == self.active_index() {
            request_scroll_offset(TRANSCRIPT, 0.0, f32::MAX);
        }
    }

    /// Apply a change to EVERY tab, rebuilding the Vec once. Used for connection-global events
    /// (Connected/Disconnected/Setup/SetupFailed): connection state lives per-`ChatState` but is
    /// really one shared connection, so every tab reflects it.
    fn update_all_tabs(self, change: impl Fn(&mut ChatState)) {
        let tabs: Vec<Rc<ChatState>> = self
            .tabs
            .get()
            .iter()
            .map(|tab| {
                let mut chat = (**tab).clone();
                change(&mut chat);
                Rc::new(chat)
            })
            .collect();
        self.tabs.set(Rc::new(tabs));
    }

    /// Index of the tab whose stored session id is `session`, if any.
    fn tab_for_session(self, session: &str) -> Option<usize> {
        self.tabs
            .get()
            .iter()
            .position(|tab| tab.session.as_deref() == Some(session))
    }

    pub fn retry_setup(self) {
        // Connection is global: reset it on every tab.
        self.update_all_tabs(|chat| {
            chat.connection = Connection::Starting;
            chat.setup.clear();
        });
        command(Command::RetrySetup);
    }

    pub fn new_chat(self) {
        self.destination.set(Destination::Chat);
        self.close_session_menu();
        // Push a fresh empty tab carrying the current connection and focus it.
        let connection = self.active_chat().connection.clone();
        let mut tabs: Vec<Rc<ChatState>> = (*self.tabs.get()).clone();
        tabs.push(Rc::new(ChatState {
            connection,
            ..ChatState::default()
        }));
        let index = tabs.len() - 1;
        self.tabs.set(Rc::new(tabs));
        self.active.set(index);
        request_scroll_offset(TRANSCRIPT, 0.0, f32::MAX);
        command(Command::NewChat);
    }

    pub fn open_session(self, stored_id: String) {
        self.destination.set(Destination::Chat);
        self.close_session_menu();
        // A tab already holds this conversation: focus it, no reload, no duplicate.
        if let Some(index) = self.tab_for_session(&stored_id) {
            self.active.set(index);
            return;
        }
        let resume = |chat: &mut ChatState| {
            chat.session = Some(stored_id.clone());
            chat.messages.clear();
            chat.ask = None;
            chat.busy = false;
            chat.waiting_for_local = None;
            chat.activity = "Loading conversation…".into();
        };
        // Reuse the active tab when it is empty (no session, no messages); otherwise open a new
        // tab so the current conversation is kept.
        let active = self.active_chat();
        if active.session.is_none() && active.messages.is_empty() {
            self.update_chat(resume);
        } else {
            let connection = active.connection.clone();
            let mut chat = ChatState {
                connection,
                ..ChatState::default()
            };
            resume(&mut chat);
            let mut tabs: Vec<Rc<ChatState>> = (*self.tabs.get()).clone();
            tabs.push(Rc::new(chat));
            let index = tabs.len() - 1;
            self.tabs.set(Rc::new(tabs));
            self.active.set(index);
            request_scroll_offset(TRANSCRIPT, 0.0, f32::MAX);
        }
        command(Command::Open { stored_id });
    }

    /// Open the row's context menu (right-click or the ⋯ button).
    pub fn open_session_menu(self, id: String) {
        self.renaming.set(None);
        self.menu_session.set(Some(id));
    }

    pub fn close_session_menu(self) {
        self.menu_session.set(None);
        self.renaming.set(None);
    }

    /// Switch to the tab at `index` (clicking its chip in the strip).
    pub fn select_tab(self, index: usize) {
        self.destination.set(Destination::Chat);
        self.close_session_menu();
        self.active.set(index.min(self.tabs.get().len() - 1));
    }

    /// Remove the tab at `index` from the strip, telling the gateway to forget its session (which
    /// interrupts any background generation and keeps it off the reconnect-resume list), then
    /// select a neighbour. Prefers the tab to the LEFT of the closed one, falling back to the tab
    /// that shifts into the freed slot. Closing the only tab leaves one empty New chat tab and
    /// starts a fresh session for it. Shared by `close_tab` and `delete_session` so the forget +
    /// neighbour rule lives in one place; the caller owns the sidebar list (close keeps it,
    /// delete drops it).
    fn remove_tab(self, index: usize) {
        let tabs = self.tabs.get();
        if index >= tabs.len() {
            return;
        }
        // Forget the closed conversation's session so the backend stops generating into a tab
        // that no longer exists and a reconnect does not resume it.
        if let Some(stored) = tabs[index].session.clone() {
            command(Command::Forget { stored_id: stored });
        }
        if tabs.len() == 1 {
            // The only tab: replace it with an empty New chat, carrying the connection.
            let connection = self.active_chat().connection.clone();
            self.tabs.set(Rc::new(vec![Rc::new(ChatState {
                connection,
                ..ChatState::default()
            })]));
            self.active.set(0);
            command(Command::NewChat);
            return;
        }
        let mut tabs: Vec<Rc<ChatState>> = (*tabs).clone();
        tabs.remove(index);
        // Choose the tab to focus. Prefer the neighbour to the LEFT of the closed one; if the
        // closed tab was the leftmost, the tab that shifted into slot 0 is the next best. A tab
        // left of the active one shifting out keeps the same conversation focused.
        let active = self.active_index();
        let next = if active == index {
            index.saturating_sub(1)
        } else if active > index {
            active - 1
        } else {
            active
        };
        self.tabs.set(Rc::new(tabs));
        self.active.set(next.min(self.tabs.get().len() - 1));
    }

    /// Close the tab at `index` (its × control). Unlike `delete_session`, this KEEPS the stored
    /// conversation in the sidebar — it only drops the open view (but still forgets the live
    /// session so background streaming stops). If the closed tab was active, select a neighbour
    /// (the tab to the left, else the one that shifted into its slot). Closing the last tab leaves
    /// one empty New chat tab and starts a fresh session for it.
    pub fn close_tab(self, index: usize) {
        self.remove_tab(index);
    }

    /// Delete a conversation. If a tab holds it, close that tab (forgetting its session) and select
    /// a neighbour (the tab to the left, else the one that shifted in); deleting the last tab
    /// leaves one empty New chat tab.
    pub fn delete_session(self, id: String) {
        self.close_session_menu();
        if let Some(index) = self.tab_for_session(&id) {
            self.remove_tab(index);
        } else {
            // No open tab holds it, but it may still be live on the gateway (e.g. resumed then
            // backgrounded without a tab): forget it so it stops streaming and does not resume.
            command(Command::Forget {
                stored_id: id.clone(),
            });
        }
        // Drop it from the list at once; the next refresh reconciles.
        let remaining: Vec<_> = self
            .sessions
            .get()
            .iter()
            .filter(|s| s.id != id)
            .cloned()
            .collect();
        self.sessions.set(Rc::new(remaining));
        // Also drop it from the sidebar tree's recents so the agents/devices tree reflects the
        // deletion at once (the tree renders from `sidebar`, not `sessions`).
        let mut sidebar = (*self.sidebar.get()).clone();
        sidebar.recents.sessions.retain(|s| s.id != id);
        self.sidebar.set(Rc::new(sidebar));
        write(Write::DeleteSession(id));
    }

    /// Start an inline rename for a conversation.
    pub fn begin_rename(self, id: String) {
        self.menu_session.set(None);
        self.renaming.set(Some(id));
    }

    pub fn commit_rename(self, id: String, title: String) {
        self.renaming.set(None);
        let title = title.trim().to_owned();
        if title.is_empty() {
            return;
        }
        // Reflect the new title immediately, in both the flat list and the sidebar tree's recents
        // (the agents/devices tree renders from `sidebar`).
        let retitle = |s: &SessionSummary| {
            if s.id == id {
                let mut s = s.clone();
                s.title = Some(title.clone());
                s
            } else {
                s.clone()
            }
        };
        let updated: Vec<_> = self.sessions.get().iter().map(retitle).collect();
        self.sessions.set(Rc::new(updated));
        let mut sidebar = (*self.sidebar.get()).clone();
        sidebar.recents.sessions = sidebar.recents.sessions.iter().map(retitle).collect();
        self.sidebar.set(Rc::new(sidebar));
        write(Write::RenameSession { id, title });
    }

    /// True when the main model runs on the managed local runtime.
    #[must_use]
    pub fn local_model_selected(self) -> bool {
        LOCAL_PROVIDERS.contains(&self.catalog.get().provider.as_str())
    }

    /// Whether the local engine the config selects can be launched here.
    fn local_engine_ready(local: &LocalModelsStatus) -> bool {
        match local.selected_engine() {
            Some(e) if e.single_model => e.installed,
            _ => local.runtime_installed,
        }
    }

    /// Pick the local inference engine. Shows it selected at once (optimistically), writes the
    /// choice, and — for a running server or an explicit start — restarts onto it.
    pub fn select_engine(self, engine: String, model: Option<String>, start: bool) {
        self.pending_engine.set(Some(engine.clone()));
        // Reflect the pick in the current status now, so the radio moves on click instead of
        // waiting for the write to round-trip (or for a backend that is still starting).
        if let Some(local) = self.local.get() {
            let mut local = (*local).clone();
            local.engine = Some(engine.clone());
            self.local.set(Some(Rc::new(local)));
        }
        write(Write::SetEngine {
            engine,
            model,
            start,
        });
    }

    /// Start the local server on the configured engine.
    pub fn start_local(self) {
        let Some(local) = self.local.get() else {
            return;
        };
        match local.selected_engine().filter(|e| e.single_model) {
            Some(engine) => write(Write::SetEngine {
                engine: engine.name.clone(),
                model: engine.model.clone(),
                start: true,
            }),
            None => write(Write::Server { start: true }),
        }
    }

    pub fn send(self, text: &str) {
        let text = text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        // A local model whose server is down: start it and send once it is up, instead of
        // letting the turn fail with "the local model server is turned off".
        let local = self.local.get();
        let start_first = self.local_model_selected()
            && local
                .as_deref()
                .is_some_and(|l| !l.server_running && Self::local_engine_ready(l));
        self.update_chat(|chat| {
            chat.messages.push(Message::user(&text));
            chat.busy = true;
            chat.activity = if start_first {
                "Starting the local model…".into()
            } else {
                "Sending…".into()
            };
            if start_first {
                chat.waiting_for_local = Some(text.clone());
            }
        });
        if start_first {
            if !self.jobs.get().iter().any(Job::is_active) {
                self.start_local();
            }
        } else {
            command(Command::Submit {
                session: self.active_chat().session.clone(),
                text,
            });
        }
    }

    pub fn stop_reply(self) {
        if self.active_chat().waiting_for_local.is_some() {
            self.update_chat(|chat| {
                chat.waiting_for_local = None;
                chat.busy = false;
                chat.activity.clear();
            });
            return;
        }
        command(Command::Interrupt {
            session: self.active_chat().session.clone(),
        });
    }

    pub fn answer(self, id: String, result: serde_json::Value) {
        self.update_chat(|chat| chat.ask = None);
        command(Command::Respond { id, result });
    }

    /// Make `provider/model` the main model. It applies to new chats, so start one.
    pub fn choose_model(self, provider: String, model: String) {
        let mut catalog = (*self.catalog.get()).clone();
        catalog.provider.clone_from(&provider);
        catalog.model.clone_from(&model);
        self.catalog.set(Rc::new(catalog));
        write(Write::SetModel { provider, model });
        let here = self.destination.get();
        self.new_chat();
        self.destination.set(here);
    }

    /// Apply a routed event from the gateway. A session-tagged event lands on the tab holding that
    /// stored id (via `update_tab`, so a background tab does not yank the active scroll); a
    /// connection-global event (`session == None`) applies to every tab.
    pub fn apply_routed(self, routed: Routed) {
        let Routed { session, event } = routed;
        match session {
            Some(session) => {
                if let Some(index) = self.tab_for_session(&session) {
                    self.update_tab(index, |chat| chat.apply(event));
                }
                // An event for a session no tab holds is dropped.
            }
            None => self.apply_global(event),
        }
    }

    /// Apply an event directly to the active tab. Used by tests and screenshots that drive a single
    /// open chat; connection-global events fan out to all tabs so rail/setup stay consistent.
    #[cfg(test)]
    pub fn apply_event(self, event: Event) {
        match &event {
            // Connection-global events touch every tab.
            Event::Setup(_) | Event::SetupFailed(_) | Event::Connected | Event::Disconnected(_) => {
                self.apply_global(event)
            }
            // An Opened lands on the tab resuming that stored id, if any; otherwise it is ignored.
            Event::Opened { stored_id, .. } => {
                if let Some(index) = self.tab_for_session(stored_id) {
                    self.update_tab(index, |chat| chat.apply(event));
                }
            }
            _ => self.update_chat(|chat| chat.apply(event)),
        }
    }

    /// Apply a connection-global event to every tab (connection state is shared across tabs).
    fn apply_global(self, event: Event) {
        self.update_all_tabs(|chat| chat.apply(event.clone()));
    }

    pub fn apply_snapshot(self, snapshot: Snapshot) {
        if let Some(sessions) = snapshot.sessions {
            self.sessions.set(Rc::new(sessions));
        }
        if let Some(catalog) = snapshot.catalog {
            self.catalog.set(Rc::new(catalog));
        }
        if let Some(jobs) = snapshot.jobs {
            self.jobs.set(Rc::new(jobs));
        }
        if let Some(connections) = snapshot.connections {
            self.connections.set(Rc::new(connections));
        }
        if let Some(sidebar) = snapshot.sidebar {
            self.sidebar.set(Rc::new(sidebar));
        }
        if let Some(mut local) = snapshot.local {
            // Hold the user's just-picked engine until the backend reports it, so the radio does
            // not flicker back while the write round-trips.
            match self.pending_engine.get() {
                Some(pending) if local.engine.as_deref() == Some(pending.as_str()) => {
                    self.pending_engine.set(None);
                }
                Some(pending) => local.engine = Some(pending),
                None => {}
            }
            let running = local.server_running;
            let ready = Self::local_engine_ready(&local);
            let enabled = local.enabled;
            self.local.set(Some(Rc::new(local)));
            if running {
                // Whichever tab queued a message while the local server started gets it sent now.
                // Scan all tabs so a message queued on a background tab still goes out.
                let waiting: Option<usize> = self
                    .tabs
                    .get()
                    .iter()
                    .position(|tab| tab.waiting_for_local.is_some());
                if let Some(index) = waiting {
                    let tab = self.tabs.get()[index].clone();
                    let text = tab.waiting_for_local.clone().unwrap_or_default();
                    let session = tab.session.clone();
                    self.update_tab(index, |chat| {
                        chat.waiting_for_local = None;
                        chat.activity = "Sending…".into();
                    });
                    command(Command::Submit { session, text });
                }
            } else if !self.warmed.get()
                && enabled
                && ready
                && self.local_model_selected()
                && !self.jobs.get().iter().any(Job::is_active)
            {
                // Warm the local model at launch so the first message doesn't wait for it.
                self.warmed.set(true);
                self.start_local();
            }
        }
        self.notice.set(snapshot.notice);
    }
}

impl Prefs {
    /// Saves outside tests, so a test never writes to the real Hermes home.
    fn save_if_live(&self) {
        if !cfg!(test) {
            self.save();
        }
    }
}

/// The status line at the foot of the rail: backend first, then the local runtime.
#[must_use]
pub fn rail_status(state: AppState) -> Status {
    let chat = state.active_chat();
    match &chat.connection {
        Connection::Starting => {
            return Status {
                tone: Tone::Busy,
                label: "Starting Hermes".into(),
            }
        }
        Connection::SetupFailed(_) | Connection::Down(_) => {
            return Status {
                tone: Tone::Bad,
                label: "Hermes is offline".into(),
            }
        }
        Connection::Up => {}
    }
    if let Some(job) = state.jobs.get().iter().find(|j| j.is_active()) {
        return Status {
            tone: Tone::Busy,
            label: job.headline(),
        };
    }
    if let Some(local) = state.local.get().filter(|l| l.server_running) {
        let engine = local.serving_engine_label().unwrap_or("Local server");
        return Status {
            tone: Tone::Good,
            label: format!("{engine} running"),
        };
    }
    Status {
        tone: Tone::Good,
        label: "Connected".into(),
    }
}

/// The whole window, laid out for a `size` of logical pixels.
#[must_use]
pub fn root_view(state: AppState, size: (f32, f32)) -> impl View {
    let th = state.theme();
    let chat = state.active_chat();
    // First launch: until the backend is up, the setup screen is the whole window.
    let setting_up = matches!(chat.connection, Connection::SetupFailed(_))
        || (chat.connection == Connection::Starting && !chat.setup.is_empty());
    if setting_up {
        return crate::ui::node(features::setup::view(state, size, th));
    }
    let destination = state.destination.get();
    let with_panel = destination == Destination::Chat;
    let frame = crate::shell::frame_size(size, with_panel, th);
    let content: ViewNode = match destination {
        Destination::Chat => crate::ui::node(features::chat::stage(state, frame, th)),
        Destination::Models => crate::ui::node(features::models::view(state, frame, th)),
        Destination::LocalModels => crate::ui::node(features::local_models::view(state, frame, th)),
        Destination::Settings => crate::ui::node(features::settings::view(state, frame, th)),
    };
    let panel = with_panel.then(|| {
        crate::ui::node(features::chat::panel(
            state,
            size.1 - 2.0 * th.s.frame_inset,
            th,
        ))
    });
    crate::ui::node(shell(
        state,
        destination,
        th,
        &rail_status(state),
        panel,
        content,
        size,
    ))
}
