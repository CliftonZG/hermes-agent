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

use crate::api::gateway::{Command, Event};
use crate::api::model::{Job, LocalModelsStatus, ModelCatalog, SessionSummary};
use crate::api::rest::{Snapshot, Write};
use crate::features;
use crate::features::chat::{ChatState, Connection, Message};
use crate::shell::nav::Destination;
use crate::shell::shell;
use crate::shell::sidebar::Status;
use crate::theme::Mode;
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

#[derive(Clone, Copy)]
pub struct AppState {
    pub destination: CxSignal<Destination>,
    pub mode: CxSignal<Mode>,
    pub chat: CxSignal<Rc<ChatState>>,
    pub sessions: CxSignal<Rc<Vec<SessionSummary>>>,
    pub catalog: CxSignal<Rc<ModelCatalog>>,
    pub local: CxSignal<Option<Rc<LocalModelsStatus>>>,
    pub jobs: CxSignal<Rc<Vec<Job>>>,
    /// The last REST failure, shown until the next successful refresh.
    pub notice: CxSignal<Option<String>>,
}

impl AppState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            destination: signal(Destination::Chat),
            mode: signal(Mode::Dark),
            chat: signal(Rc::new(ChatState::default())),
            sessions: signal(Rc::default()),
            catalog: signal(Rc::default()),
            local: signal(None),
            jobs: signal(Rc::default()),
            notice: signal(None),
        }
    }

    fn update_chat(self, change: impl FnOnce(&mut ChatState)) {
        let mut chat = (*self.chat.get()).clone();
        change(&mut chat);
        self.chat.set(Rc::new(chat));
        request_scroll_offset(TRANSCRIPT, 0.0, f32::MAX);
    }

    pub fn toggle_theme(self) {
        self.mode.set(match self.mode.get() {
            Mode::Dark => Mode::Light,
            Mode::Light => Mode::Dark,
        });
    }

    pub fn new_chat(self) {
        self.destination.set(Destination::Chat);
        self.update_chat(|chat| {
            *chat = ChatState {
                connection: chat.connection.clone(),
                ..ChatState::default()
            };
        });
        command(Command::NewChat);
    }

    pub fn open_session(self, stored_id: String) {
        self.update_chat(|chat| {
            chat.session = Some(stored_id.clone());
            chat.messages.clear();
            chat.ask = None;
            chat.busy = false;
            chat.activity = "Loading conversation…".into();
        });
        command(Command::Open { stored_id });
    }

    pub fn send(self, text: &str) {
        let text = text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.update_chat(|chat| {
            chat.messages.push(Message::user(&text));
            chat.busy = true;
            chat.activity = "Sending…".into();
        });
        command(Command::Submit { text });
    }

    pub fn stop_reply(self) {
        command(Command::Interrupt);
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

    pub fn apply_event(self, event: Event) {
        if let Event::Opened { stored_id, .. } = &event {
            if self.chat.get().session.as_deref() != Some(stored_id) {
                return;
            }
        }
        self.update_chat(|chat| chat.apply(event));
    }

    pub fn apply_snapshot(self, snapshot: Snapshot) {
        if let Some(sessions) = snapshot.sessions {
            self.sessions.set(Rc::new(sessions));
        }
        if let Some(catalog) = snapshot.catalog {
            self.catalog.set(Rc::new(catalog));
        }
        if let Some(local) = snapshot.local {
            self.local.set(Some(Rc::new(local)));
        }
        if let Some(jobs) = snapshot.jobs {
            self.jobs.set(Rc::new(jobs));
        }
        self.notice.set(snapshot.notice);
    }
}

/// The sidebar's status block: backend first, then what the local runtime is doing.
#[must_use]
pub fn sidebar_status(state: AppState) -> Status {
    let chat = state.chat.get();
    let model = state.catalog.get().model.clone();
    match &chat.connection {
        Connection::Starting => {
            return Status {
                tone: Tone::Busy,
                headline: "Starting backend…".into(),
                detail: String::new(),
            }
        }
        Connection::Down(why) => {
            return Status {
                tone: Tone::Bad,
                headline: "Backend offline".into(),
                detail: why.chars().take(80).collect(),
            }
        }
        Connection::Up => {}
    }
    if let Some(job) = state.jobs.get().iter().find(|j| j.is_active()) {
        return Status {
            tone: Tone::Busy,
            headline: job.headline(),
            detail: job.detail.clone(),
        };
    }
    let local = state.local.get();
    if let Some(local) = local.as_deref().filter(|l| l.server_running) {
        let engine = local.serving_engine_label().unwrap_or("Local server");
        let served = local
            .serving_model
            .clone()
            .or_else(|| local.active_model_id.clone())
            .unwrap_or_default();
        return Status {
            tone: Tone::Good,
            headline: format!("{engine} running"),
            detail: served,
        };
    }
    Status {
        tone: Tone::Good,
        headline: "Connected".into(),
        detail: if model.is_empty() {
            "No model chosen".into()
        } else {
            model
        },
    }
}

/// The whole window, laid out for a `size` of logical pixels.
#[must_use]
pub fn root_view(state: AppState, size: (f32, f32)) -> impl View {
    let destination = state.destination.get();
    let palette = state.mode.get().palette();
    // The shell's sidebar and padding.
    let width = (size.0 - crate::shell::sidebar::SIDEBAR_WIDTH - 64.0).max(360.0);
    let height = (size.1 - 48.0).max(320.0);
    let mut next = 0;
    let content: ViewNode = match destination {
        Destination::Chat => {
            features::chat::view(state, width, height, palette).into_node(&mut next)
        }
        Destination::Models => {
            features::models::view(state, width, height, palette).into_node(&mut next)
        }
        Destination::LocalModels => {
            features::local_models::view(state, width, height, palette).into_node(&mut next)
        }
        Destination::Settings => {
            features::settings::settings_view(state.mode.get(), palette, move || {
                state.toggle_theme()
            })
            .into_node(&mut next)
        }
    };
    let selected = state.destination;
    shell(
        destination,
        palette,
        &sidebar_status(state),
        move |picked| selected.set(picked),
        content,
    )
}
