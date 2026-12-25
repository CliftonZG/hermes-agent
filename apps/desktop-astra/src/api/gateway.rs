//! The JSON-RPC protocol on `/api/ws`, without the socket.
//!
//! [`Protocol`] turns UI [`Command`]s into outbound frames and inbound frames into [`Event`]s. A
//! chat is: `session.create` (or `session.resume`) → `prompt.submit` → `event` notifications of
//! type `message.start` / `message.delta` / `message.complete`. The backend may also send its own
//! requests (approval, clarify) that must be answered with the same id.
//!
//! Several chats run at once. [`Protocol`] keeps every open chat *live*: events for any live
//! session are emitted (not dropped), each paired with the session it belongs to so the UI can
//! route it to the right tab. A session is identified to the UI by its *stored* id (stable across
//! resume); events carry that stored id in [`Routed::session`]. Connection-global events (setup,
//! connected, disconnected) carry no session (`None`).

use std::collections::HashMap;

use serde_json::{json, Value};

/// What the UI asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    NewChat,
    Open {
        stored_id: String,
    },
    Submit {
        /// The chat to send to by its stored id, or `None` to create a new chat and send into it.
        session: Option<String>,
        text: String,
    },
    Respond {
        id: String,
        result: Value,
    },
    Interrupt {
        /// The chat to interrupt by its stored id, or `None` for the most recent create still in
        /// flight.
        session: Option<String>,
    },
    /// Forget a chat the UI closed or deleted: stop treating it as live (so its events are
    /// dropped and no `session.interrupt` is sent on top of this) and drop it from the resume
    /// list so a reconnect does not bring it back. Interrupts the backend if the session was
    /// still live.
    Forget {
        stored_id: String,
    },
    /// Try first-run setup again after it failed.
    RetrySetup,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryMessage {
    pub user: bool,
    pub text: String,
}

/// A question the agent is blocked on.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub id: String,
    pub title: String,
    pub detail: String,
    /// `(button label, result to send)`.
    pub options: Vec<(String, Value)>,
}

/// A tool the agent ran (or is running): its `tool.start` identity, filled in by `tool.complete`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolCall {
    /// `tool_id` / `tool_call_id`, matching a start to its completion.
    pub id: String,
    /// The tool's name (e.g. `bash`, `edit_file`, `web_search`).
    pub name: String,
    /// A short preview of what it does (the backend's `context`, e.g. "edit app.rs").
    pub context: String,
    /// The bounded result once complete; empty while running.
    pub result: String,
    /// `None` while running, `Some(true)` when it failed.
    pub error: Option<bool>,
    /// The call's arguments, pretty-printed as JSON; empty when none were sent.
    pub args: String,
}

impl ToolCall {
    fn start(payload: &Value) -> Self {
        let id = str_of(payload, "tool_id");
        let id = if id.is_empty() {
            str_of(payload, "tool_call_id")
        } else {
            id
        };
        let name = str_of(payload, "name");
        let name = if name.is_empty() {
            str_of(payload, "tool_name")
        } else {
            name
        };
        let args = payload
            .get("args")
            .filter(|a| !matches!(a, Value::Null) && !matches!(a, Value::Object(m) if m.is_empty()))
            .map(|a| serde_json::to_string_pretty(a).unwrap_or_default())
            .unwrap_or_default();
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            context: str_of(payload, "context").to_owned(),
            result: String::new(),
            error: None,
            args,
        }
    }

    fn complete(payload: &Value) -> Self {
        let mut call = Self::start(payload);
        call.result = str_of(payload, "result").to_owned();
        call.error = Some(
            payload
                .get("is_error")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        );
        call
    }

    /// Whether this call is still running.
    #[must_use]
    pub fn running(&self) -> bool {
        self.error.is_none()
    }
}

/// What the UI is told.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A line of first-run setup progress (installing Hermes, starting it).
    Setup(String),
    /// First-run setup failed; the app waits for [`Command::RetrySetup`].
    SetupFailed(String),
    Connected,
    Disconnected(String),
    Opened {
        stored_id: String,
        messages: Vec<HistoryMessage>,
    },
    ReplyStarted,
    Delta(String),
    ReplyDone {
        text: String,
        failed: bool,
    },
    Activity(String),
    /// The agent started a tool call.
    ToolStart(ToolCall),
    /// A tool call finished (matched to its start by id).
    ToolComplete(ToolCall),
    Ask(Ask),
    AskClosed(String),
    Error(String),
}

/// An [`Event`] paired with the chat it belongs to.
///
/// `session` is the stored id of the chat the event routes to, or `None` for connection-global
/// events (setup, connected, disconnected) that belong to no single chat.
#[derive(Debug, Clone, PartialEq)]
pub struct Routed {
    pub session: Option<String>,
    pub event: Event,
}

impl Routed {
    /// A connection-global event that belongs to no single chat.
    fn global(event: Event) -> Self {
        Self {
            session: None,
            event,
        }
    }

    /// An event routed to the chat with stored id `session`.
    fn to(session: &str, event: Event) -> Self {
        Self {
            session: Some(session.to_owned()),
            event,
        }
    }
}

impl From<Event> for Routed {
    fn from(event: Event) -> Self {
        Routed::global(event)
    }
}

#[derive(Debug, Clone)]
enum Pending {
    Create {
        /// Text to submit in order once the session id arrives; the first is the message that
        /// triggered the create, the rest were typed while it was in flight.
        queued: Vec<String>,
    },
    Resume,
    Submit,
    Other,
}

/// Connection state: the live sessions and the calls awaiting a reply.
#[derive(Default)]
pub struct Protocol {
    next_id: u64,
    pending: HashMap<String, Pending>,
    /// Live chats, keyed by stored id → runtime `session_id`. "Live" means events for it are
    /// emitted rather than dropped.
    live: HashMap<String, String>,
    /// Reverse of [`Self::live`]: runtime `session_id` → stored id, for routing inbound events.
    by_live: HashMap<String, String>,
    /// Sessions to resume on reconnect (their stored ids).
    stored: Vec<String>,
    /// Pending `session.create` request ids, oldest first. A `Submit { session: None }` queues
    /// onto the newest one; each create flushes only its own queued text.
    creates: Vec<String>,
}

fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

impl Protocol {
    fn call(&mut self, method: &str, params: Value, pending: Pending) -> String {
        self.next_id += 1;
        let id = format!("desk-{}", self.next_id);
        self.pending.insert(id.clone(), pending);
        json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
    }

    /// Frames to send on every new socket. Without the capability declaration the backend refuses
    /// to ask this client for approvals.
    pub fn on_connect(&mut self) -> Vec<String> {
        self.pending.clear();
        self.live.clear();
        self.by_live.clear();
        self.creates.clear();
        let mut frames = vec![self.call(
            "client.capabilities",
            json!({"server_requests": true}),
            Pending::Other,
        )];
        for stored in self.stored.clone() {
            frames.push(self.resume(&stored));
        }
        frames
    }

    fn resume(&mut self, stored_id: &str) -> String {
        self.call(
            "session.resume",
            json!({"session_id": stored_id, "source": "desktop"}),
            Pending::Resume,
        )
    }

    fn submit(&mut self, session: &str, text: &str) -> String {
        self.call(
            "prompt.submit",
            json!({"session_id": session, "text": text}),
            Pending::Submit,
        )
    }

    /// Start a `session.create`, with `text` as its first message to submit once it opens.
    fn create(&mut self, text: String) -> String {
        self.next_id += 1;
        let id = format!("desk-{}", self.next_id);
        self.pending
            .insert(id.clone(), Pending::Create { queued: vec![text] });
        self.creates.push(id.clone());
        json!({"jsonrpc": "2.0", "id": id, "method": "session.create",
            "params": {"source": "desktop"}})
        .to_string()
    }

    /// Queue `text` onto the newest in-flight create, returning `true` when one was waiting.
    fn queue_onto_newest_create(&mut self, text: &str) -> bool {
        let Some(id) = self.creates.last() else {
            return false;
        };
        if let Some(Pending::Create { queued }) = self.pending.get_mut(id) {
            queued.push(text.to_owned());
            return true;
        }
        false
    }

    pub fn on_command(&mut self, command: Command) -> Vec<String> {
        match command {
            // Opening a new chat no longer tears down the live ones; the create happens when the
            // first message is sent (or by `Open` for an existing chat).
            Command::NewChat => Vec::new(),
            Command::RetrySetup => Vec::new(),
            Command::Open { stored_id } => {
                if !self.stored.contains(&stored_id) {
                    self.stored.push(stored_id.clone());
                }
                vec![self.resume(&stored_id)]
            }
            Command::Submit { session, text } => match session {
                // An existing chat: submit to its live session, or queue until its resume lands.
                Some(stored) => match self.live.get(&stored).cloned() {
                    Some(live) => vec![self.submit(&live, &text)],
                    None => {
                        if !self.queue_onto_newest_create(&text) {
                            // Resume in flight (or unknown): remember it to resume and queue.
                            if !self.stored.contains(&stored) {
                                self.stored.push(stored.clone());
                            }
                        }
                        Vec::new()
                    }
                },
                // The new-chat path: queue onto the pending create, or start one.
                None => {
                    if self.queue_onto_newest_create(&text) {
                        Vec::new()
                    } else {
                        vec![self.create(text)]
                    }
                }
            },
            Command::Respond { id, result } => {
                vec![json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()]
            }
            Command::Interrupt { session } => {
                let live = match session {
                    Some(stored) => self.live.get(&stored).cloned(),
                    None => None,
                };
                match live {
                    Some(live) => vec![self.call(
                        "session.interrupt",
                        json!({"session_id": live}),
                        Pending::Other,
                    )],
                    None => Vec::new(),
                }
            }
            Command::Forget { stored_id } => {
                // Drop it from the resume list so a reconnect does not bring it back.
                self.stored.retain(|s| s != &stored_id);
                // Stop treating it as live so its events are dropped, and interrupt the backend
                // if it was still generating.
                match self.live.remove(&stored_id) {
                    Some(live) => {
                        self.by_live.remove(&live);
                        vec![self.call(
                            "session.interrupt",
                            json!({"session_id": live}),
                            Pending::Other,
                        )]
                    }
                    None => Vec::new(),
                }
            }
        }
    }

    /// Handle one inbound frame, returning routed events for the UI and frames to send back.
    pub fn on_frame(&mut self, raw: &str) -> (Vec<Routed>, Vec<String>) {
        let Ok(frame) = serde_json::from_str::<Value>(raw) else {
            return (Vec::new(), Vec::new());
        };
        let method = str_of(&frame, "method");
        let id = str_of(&frame, "id");
        let params = frame.get("params").cloned().unwrap_or(Value::Null);
        if method == "event" {
            return (self.on_event(&params), Vec::new());
        }
        if !method.is_empty() && !id.is_empty() {
            return self.on_request(id, method, &params);
        }
        let Some(pending) = self.pending.remove(id) else {
            return (Vec::new(), Vec::new());
        };
        if let Some(error) = frame.get("error") {
            if let Pending::Create { .. } = pending {
                self.creates.retain(|c| c != id);
            }
            return (
                vec![Routed::global(Event::Error(
                    str_of(error, "message").to_owned(),
                ))],
                Vec::new(),
            );
        }
        let result = frame.get("result").cloned().unwrap_or(Value::Null);
        match pending {
            Pending::Create { queued } => {
                // A create abandoned (e.g. by a reconnect clearing `creates`) drops its reply.
                if !self.creates.iter().any(|c| c == id) {
                    return (Vec::new(), Vec::new());
                }
                self.creates.retain(|c| c != id);
                self.opened(&result, queued, false)
            }
            Pending::Resume => self.opened(&result, Vec::new(), true),
            Pending::Submit | Pending::Other => (Vec::new(), Vec::new()),
        }
    }

    fn opened(
        &mut self,
        result: &Value,
        queued: Vec<String>,
        history: bool,
    ) -> (Vec<Routed>, Vec<String>) {
        let live = str_of(result, "session_id").to_owned();
        let stored = match str_of(result, "stored_session_id") {
            "" => live.clone(),
            s => s.to_owned(),
        };
        self.live.insert(stored.clone(), live.clone());
        self.by_live.insert(live.clone(), stored.clone());
        if !self.stored.contains(&stored) {
            self.stored.push(stored.clone());
        }
        let mut frames = Vec::new();
        for text in queued {
            frames.push(self.submit(&live, &text));
        }
        let mut events = Vec::new();
        if history {
            let messages = result
                .get("messages")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(history_message)
                .collect();
            events.push(Routed::to(
                &stored,
                Event::Opened {
                    stored_id: stored.clone(),
                    messages,
                },
            ));
            for open in result
                .get("open_requests")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let params = open.get("params").cloned().unwrap_or(Value::Null);
                if let Some(ask) = ask(str_of(open, "id"), str_of(open, "method"), &params) {
                    events.push(Routed::to(&stored, Event::Ask(ask)));
                }
            }
        }
        (events, frames)
    }

    fn on_event(&mut self, params: &Value) -> Vec<Routed> {
        let kind = str_of(params, "type");
        let payload = params.get("payload").cloned().unwrap_or(Value::Null);
        if kind == "request.cancel" {
            // Cancels are global: an open card is matched by its id wherever it lives.
            return vec![Routed::global(Event::AskClosed(
                str_of(&payload, "id").to_owned(),
            ))];
        }
        // Route by the event's session: emit only for a live chat, tagged with its stored id.
        let Some(stored) = self.by_live.get(str_of(params, "session_id")).cloned() else {
            return Vec::new();
        };
        let text = str_of(&payload, "text").to_owned();
        let event = match kind {
            "message.start" => Event::ReplyStarted,
            "message.delta" if !text.is_empty() => Event::Delta(text),
            "message.complete" => Event::ReplyDone {
                text,
                failed: str_of(&payload, "status") == "error",
            },
            "thinking.delta" | "status.update" => Event::Activity(text),
            "tool.start" => Event::ToolStart(ToolCall::start(&payload)),
            "tool.complete" => Event::ToolComplete(ToolCall::complete(&payload)),
            "error" => Event::Error(str_of(&payload, "message").to_owned()),
            _ => return Vec::new(),
        };
        vec![Routed::to(&stored, event)]
    }

    fn on_request(&mut self, id: &str, method: &str, params: &Value) -> (Vec<Routed>, Vec<String>) {
        if let Some(stored) = self.by_live.get(str_of(params, "session_id")).cloned() {
            if let Some(ask) = ask(id, method, params) {
                return (vec![Routed::to(&stored, Event::Ask(ask))], Vec::new());
            }
        }
        let refusal = json!({"jsonrpc": "2.0", "id": id,
            "error": {"code": -32601, "message": "not supported by this client"}});
        (Vec::new(), vec![refusal.to_string()])
    }
}

fn history_message(message: &Value) -> Option<HistoryMessage> {
    let user = match str_of(message, "role") {
        "user" => true,
        "assistant" => false,
        _ => return None,
    };
    let text = match str_of(message, "content") {
        "" => str_of(message, "text"),
        content => content,
    };
    (!text.is_empty()).then(|| HistoryMessage {
        user,
        text: text.to_owned(),
    })
}

/// The approval and single-question clarify cards; other requests are declined.
fn ask(id: &str, method: &str, params: &Value) -> Option<Ask> {
    match method {
        "approval" => {
            let offered: Vec<&str> = params
                .get("choices")
                .and_then(Value::as_array)
                .map(|c| c.iter().filter_map(Value::as_str).collect())
                .filter(|c: &Vec<&str>| !c.is_empty())
                .unwrap_or_else(|| vec!["once", "session", "deny"]);
            let detail = [str_of(params, "description"), str_of(params, "command")]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join("\n");
            Some(Ask {
                id: id.to_owned(),
                title: "Approval needed".into(),
                detail,
                options: offered
                    .into_iter()
                    .map(|choice| {
                        let label = match choice {
                            "once" => "Allow once",
                            "session" => "Allow this session",
                            "always" => "Always allow",
                            "deny" => "Deny",
                            other => other,
                        };
                        (label.to_owned(), json!({"choice": choice}))
                    })
                    .collect(),
            })
        }
        "clarify" => {
            let questions = params.get("questions")?.as_array()?;
            let [question] = questions.as_slice() else {
                return None;
            };
            let qid = str_of(question, "qid");
            let mut options: Vec<(String, Value)> = question
                .get("choices")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|c| (c.to_owned(), json!({"answers": {qid: c}})))
                .collect();
            options.push(("Skip".into(), json!({})));
            Some(Ask {
                id: id.to_owned(),
                title: "Hermes has a question".into(),
                detail: str_of(question, "question").to_owned(),
                options,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(frame: &str) -> Value {
        serde_json::from_str(frame).unwrap()
    }

    fn reply(frame: &str, result: Value) -> String {
        json!({"jsonrpc": "2.0", "id": value(frame)["id"], "result": result}).to_string()
    }

    fn event(sid: &str, kind: &str, payload: Value) -> String {
        json!({"jsonrpc": "2.0", "method": "event",
            "params": {"type": kind, "session_id": sid, "payload": payload}})
        .to_string()
    }

    /// Submit with no session: the new-chat path.
    fn fresh(text: &str) -> Command {
        Command::Submit {
            session: None,
            text: text.into(),
        }
    }

    #[test]
    fn a_first_message_creates_the_session_then_submits_it() {
        let mut p = Protocol::default();
        let create = p.on_command(fresh("hi"));
        assert_eq!(value(&create[0])["method"], "session.create");
        // A message typed while the create is in flight queues onto that same create.
        assert!(p.on_command(fresh("again")).is_empty());
        let (_, frames) = p.on_frame(&reply(
            &create[0],
            json!({"session_id": "s1", "stored_session_id": "s1"}),
        ));
        let texts: Vec<_> = frames
            .iter()
            .map(|f| value(f)["params"]["text"].clone())
            .collect();
        assert_eq!(texts, [json!("hi"), json!("again")]);
    }

    #[test]
    fn reply_events_are_read_from_the_event_envelope_for_the_live_session_only() {
        let mut p = Protocol::default();
        let create = p.on_command(fresh("hi"));
        p.on_frame(&reply(&create[0], json!({"session_id": "s1"})));
        let delta = |sid| event(sid, "message.delta", json!({"text": "He", "segment": 0}));
        assert_eq!(
            p.on_frame(&delta("s1")).0,
            [Routed::to("s1", Event::Delta("He".into()))]
        );
        assert!(p.on_frame(&delta("other")).0.is_empty());
        let done = event(
            "s1",
            "message.complete",
            json!({"text": "Hello", "status": "complete"}),
        );
        assert_eq!(
            p.on_frame(&done).0,
            [Routed::to(
                "s1",
                Event::ReplyDone {
                    text: "Hello".into(),
                    failed: false
                }
            )]
        );
    }

    #[test]
    fn tool_start_and_complete_become_tool_events() {
        let mut p = Protocol::default();
        let create = p.on_command(fresh("hi"));
        p.on_frame(&reply(&create[0], json!({"session_id": "s1"})));
        let start = event(
            "s1",
            "tool.start",
            json!({"tool_id": "t1", "name": "bash", "context": "ls -la", "args": {}}),
        );
        match &p.on_frame(&start).0[..] {
            [Routed {
                session: Some(sid),
                event: Event::ToolStart(call),
            }] => {
                assert_eq!(sid, "s1");
                assert_eq!(
                    (call.id.as_str(), call.name.as_str(), call.context.as_str()),
                    ("t1", "bash", "ls -la")
                );
                assert!(call.running());
            }
            other => panic!("expected a ToolStart, got {other:?}"),
        }
        let done = event(
            "s1",
            "tool.complete",
            json!({"tool_id": "t1", "name": "bash", "context": "ls -la",
                   "result": "file.txt", "is_error": false}),
        );
        match &p.on_frame(&done).0[..] {
            [Routed {
                session: Some(sid),
                event: Event::ToolComplete(call),
            }] => {
                assert_eq!(sid, "s1");
                assert_eq!(call.id, "t1");
                assert_eq!(call.result, "file.txt");
                assert_eq!(call.error, Some(false));
            }
            other => panic!("expected a ToolComplete, got {other:?}"),
        }
    }

    #[test]
    fn opening_a_session_returns_its_history() {
        let mut p = Protocol::default();
        let resume = p.on_command(Command::Open {
            stored_id: "s9".into(),
        });
        assert_eq!(value(&resume[0])["method"], "session.resume");
        let (events, _) = p.on_frame(&reply(
            &resume[0],
            json!({"session_id": "s9", "messages": [
            {"role": "user", "content": "q"}, {"role": "tool", "content": "x"},
            {"role": "assistant", "content": "a"}]}),
        ));
        assert_eq!(
            events,
            [Routed::to(
                "s9",
                Event::Opened {
                    stored_id: "s9".into(),
                    messages: vec![
                        HistoryMessage {
                            user: true,
                            text: "q".into()
                        },
                        HistoryMessage {
                            user: false,
                            text: "a".into()
                        }
                    ]
                }
            )]
        );
    }

    #[test]
    fn approvals_surface_and_unknown_requests_are_declined() {
        let mut p = Protocol::default();
        let create = p.on_command(fresh("hi"));
        p.on_frame(&reply(&create[0], json!({"session_id": "s1"})));
        let request = |method| {
            json!({"jsonrpc": "2.0", "id": "srq-1", "method": method,
            "params": {"session_id": "s1", "command": "rm -r x"}})
            .to_string()
        };
        let (events, _) = p.on_frame(&request("approval"));
        let [Routed {
            session: Some(sid),
            event: Event::Ask(card),
        }] = &events[..]
        else {
            panic!("{events:?}")
        };
        assert_eq!(sid, "s1");
        assert_eq!(
            card.options[0],
            ("Allow once".into(), json!({"choice": "once"}))
        );
        let (events, frames) = p.on_frame(&request("sudo"));
        assert!(events.is_empty());
        assert_eq!(value(&frames[0])["error"]["code"], -32601);
    }

    // ── multi-live routing (would fail under the old single-live drop-guard) ──────────────────

    #[test]
    fn two_sessions_are_live_at_once() {
        let mut p = Protocol::default();
        // One chat created, one resumed; both become live.
        let create = p.on_command(fresh("hi a"));
        p.on_frame(&reply(&create[0], json!({"session_id": "a"})));
        let resume = p.on_command(Command::Open {
            stored_id: "b".into(),
        });
        p.on_frame(&reply(
            &resume[0],
            json!({"session_id": "b", "messages": []}),
        ));
        // Events for either chat are emitted, tagged with the right session.
        let da = event("a", "message.delta", json!({"text": "A"}));
        let db = event("b", "message.delta", json!({"text": "B"}));
        assert_eq!(
            p.on_frame(&da).0,
            [Routed::to("a", Event::Delta("A".into()))]
        );
        assert_eq!(
            p.on_frame(&db).0,
            [Routed::to("b", Event::Delta("B".into()))]
        );
    }

    #[test]
    fn deltas_for_two_live_sessions_are_both_emitted_tagged() {
        let mut p = Protocol::default();
        let ca = p.on_command(fresh("a"));
        p.on_frame(&reply(&ca[0], json!({"session_id": "a"})));
        let cb = p.on_command(fresh("b"));
        p.on_frame(&reply(&cb[0], json!({"session_id": "b"})));
        // Neither is dropped: a background tab keeps streaming.
        assert_eq!(
            p.on_frame(&event("a", "message.delta", json!({"text": "x"})))
                .0,
            [Routed::to("a", Event::Delta("x".into()))]
        );
        assert_eq!(
            p.on_frame(&event("b", "message.delta", json!({"text": "y"})))
                .0,
            [Routed::to("b", Event::Delta("y".into()))]
        );
    }

    #[test]
    fn an_event_for_a_non_live_session_is_dropped() {
        let mut p = Protocol::default();
        let create = p.on_command(fresh("hi"));
        p.on_frame(&reply(&create[0], json!({"session_id": "a"})));
        // "ghost" was never created or resumed, so its events are dropped.
        assert!(p
            .on_frame(&event("ghost", "message.delta", json!({"text": "z"})))
            .0
            .is_empty());
    }

    #[test]
    fn concurrent_creates_flush_only_their_own_queued_text_in_order() {
        let mut p = Protocol::default();
        // First create in flight; queue "a2" onto it.
        let ca = p.on_command(fresh("a1"));
        assert!(p.on_command(fresh("a2")).is_empty());
        // Second create started (while the first is still in flight); queue "b2" onto it.
        p.pending.insert(
            "force".into(),
            Pending::Create {
                queued: vec!["b1".into()],
            },
        );
        p.creates.push("force".into());
        assert!(p.on_command(fresh("b2")).is_empty());
        // The second create resolves first: it flushes ONLY its own text, in order.
        let reply_b = json!({"jsonrpc": "2.0", "id": "force",
            "result": {"session_id": "b"}})
        .to_string();
        let (_, frames_b) = p.on_frame(&reply_b);
        let texts_b: Vec<_> = frames_b
            .iter()
            .map(|f| value(f)["params"]["text"].clone())
            .collect();
        assert_eq!(texts_b, [json!("b1"), json!("b2")]);
        // Then the first create resolves and flushes only ITS text.
        let (_, frames_a) = p.on_frame(&reply(&ca[0], json!({"session_id": "a"})));
        let texts_a: Vec<_> = frames_a
            .iter()
            .map(|f| value(f)["params"]["text"].clone())
            .collect();
        assert_eq!(texts_a, [json!("a1"), json!("a2")]);
    }

    #[test]
    fn an_approval_tags_its_ask_with_the_right_session() {
        let mut p = Protocol::default();
        let ca = p.on_command(fresh("a"));
        p.on_frame(&reply(&ca[0], json!({"session_id": "a"})));
        let cb = p.on_command(fresh("b"));
        p.on_frame(&reply(&cb[0], json!({"session_id": "b"})));
        // An approval for session "b" lands tagged for "b", not "a".
        let request = json!({"jsonrpc": "2.0", "id": "srq-9", "method": "approval",
            "params": {"session_id": "b", "command": "rm -r x"}})
        .to_string();
        let (events, _) = p.on_frame(&request);
        let [Routed {
            session: Some(sid),
            event: Event::Ask(card),
        }] = &events[..]
        else {
            panic!("{events:?}")
        };
        assert_eq!(sid, "b");
        assert_eq!(card.id, "srq-9");
    }

    // ── session teardown (forget on close/delete) ─────────────────────────────────────────────

    #[test]
    fn a_forgotten_session_is_not_resumed_on_reconnect() {
        let mut p = Protocol::default();
        // Open two conversations; both are remembered for resume.
        let ra = p.on_command(Command::Open {
            stored_id: "a".into(),
        });
        p.on_frame(&reply(&ra[0], json!({"session_id": "a", "messages": []})));
        let rb = p.on_command(Command::Open {
            stored_id: "b".into(),
        });
        p.on_frame(&reply(&rb[0], json!({"session_id": "b", "messages": []})));
        // The user deletes "a": the UI tells the gateway to forget it.
        p.on_command(Command::Forget {
            stored_id: "a".into(),
        });
        // A socket drop/reconnect re-resumes the remembered sessions — but NOT the forgotten one.
        let frames = p.on_connect();
        let resumed: Vec<_> = frames
            .iter()
            .map(|f| value(f))
            .filter(|f| f["method"] == "session.resume")
            .map(|f| f["params"]["session_id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(resumed, ["b"], "the forgotten session must not resume");
    }

    #[test]
    fn forgetting_a_live_session_interrupts_it_and_drops_it_from_live() {
        let mut p = Protocol::default();
        let create = p.on_command(fresh("hi"));
        p.on_frame(&reply(&create[0], json!({"session_id": "s1"})));
        // Forgetting a live session sends a session.interrupt for its runtime id.
        let frames = p.on_command(Command::Forget {
            stored_id: "s1".into(),
        });
        assert_eq!(value(&frames[0])["method"], "session.interrupt");
        assert_eq!(value(&frames[0])["params"]["session_id"], "s1");
        // After the forget its events are dropped (no longer live).
        assert!(p
            .on_frame(&event("s1", "message.delta", json!({"text": "late"})))
            .0
            .is_empty());
    }

    #[test]
    fn forgetting_an_unknown_session_is_a_no_op() {
        let mut p = Protocol::default();
        assert!(p
            .on_command(Command::Forget {
                stored_id: "ghost".into()
            })
            .is_empty());
    }
}
