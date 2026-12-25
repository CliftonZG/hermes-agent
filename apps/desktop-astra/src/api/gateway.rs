//! The JSON-RPC protocol on `/api/ws`, without the socket.
//!
//! [`Protocol`] turns UI [`Command`]s into outbound frames and inbound frames into [`Event`]s. A
//! chat is: `session.create` (or `session.resume`) → `prompt.submit` → `event` notifications of
//! type `message.start` / `message.delta` / `message.complete`. The backend may also send its own
//! requests (approval, clarify) that must be answered with the same id.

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
        text: String,
    },
    Respond {
        id: String,
        result: Value,
    },
    Interrupt,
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

#[derive(Debug, Clone)]
enum Pending {
    Create { then_submit: Option<String> },
    Resume,
    Submit,
    Other,
}

/// Connection state: the live session and the calls awaiting a reply.
#[derive(Default)]
pub struct Protocol {
    next_id: u64,
    pending: HashMap<String, Pending>,
    live: Option<String>,
    stored: Option<String>,
    /// A message typed while `session.create` was still in flight.
    creating: bool,
    queued: Vec<String>,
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
        self.live = None;
        self.creating = false;
        let mut frames = vec![self.call(
            "client.capabilities",
            json!({"server_requests": true}),
            Pending::Other,
        )];
        if let Some(stored) = self.stored.clone() {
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

    pub fn on_command(&mut self, command: Command) -> Vec<String> {
        match command {
            Command::NewChat => {
                self.live = None;
                self.stored = None;
                self.creating = false;
                self.queued.clear();
                Vec::new()
            }
            Command::RetrySetup => Vec::new(),
            Command::Open { stored_id } => {
                self.live = None;
                self.stored = Some(stored_id.clone());
                vec![self.resume(&stored_id)]
            }
            Command::Submit { text } => match self.live.clone() {
                Some(live) => vec![self.submit(&live, &text)],
                None if self.creating || self.stored.is_some() => {
                    self.queued.push(text);
                    Vec::new()
                }
                None => {
                    self.creating = true;
                    vec![self.call(
                        "session.create",
                        json!({"source": "desktop"}),
                        Pending::Create {
                            then_submit: Some(text),
                        },
                    )]
                }
            },
            Command::Respond { id, result } => {
                vec![json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()]
            }
            Command::Interrupt => match self.live.clone() {
                Some(live) => vec![self.call(
                    "session.interrupt",
                    json!({"session_id": live}),
                    Pending::Other,
                )],
                None => Vec::new(),
            },
        }
    }

    /// Handle one inbound frame, returning events for the UI and frames to send back.
    pub fn on_frame(&mut self, raw: &str) -> (Vec<Event>, Vec<String>) {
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
            if matches!(pending, Pending::Create { .. }) {
                self.creating = false;
            }
            return (
                vec![Event::Error(str_of(error, "message").to_owned())],
                Vec::new(),
            );
        }
        let result = frame.get("result").cloned().unwrap_or(Value::Null);
        match pending {
            Pending::Create { then_submit } => {
                // `NewChat` while this was in flight abandons it.
                if !self.creating {
                    return (Vec::new(), Vec::new());
                }
                self.opened(&result, then_submit, false)
            }
            Pending::Resume => self.opened(&result, None, true),
            Pending::Submit | Pending::Other => (Vec::new(), Vec::new()),
        }
    }

    fn opened(
        &mut self,
        result: &Value,
        first: Option<String>,
        history: bool,
    ) -> (Vec<Event>, Vec<String>) {
        self.creating = false;
        let live = str_of(result, "session_id").to_owned();
        let stored = match str_of(result, "stored_session_id") {
            "" => live.clone(),
            s => s.to_owned(),
        };
        self.live = Some(live.clone());
        self.stored = Some(stored.clone());
        let mut frames = Vec::new();
        for text in first.into_iter().chain(std::mem::take(&mut self.queued)) {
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
            events.push(Event::Opened {
                stored_id: stored,
                messages,
            });
            for open in result
                .get("open_requests")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let params = open.get("params").cloned().unwrap_or(Value::Null);
                events.extend(
                    ask(str_of(open, "id"), str_of(open, "method"), &params).map(Event::Ask),
                );
            }
        }
        (events, frames)
    }

    fn on_event(&mut self, params: &Value) -> Vec<Event> {
        let kind = str_of(params, "type");
        let payload = params.get("payload").cloned().unwrap_or(Value::Null);
        if kind == "request.cancel" {
            return vec![Event::AskClosed(str_of(&payload, "id").to_owned())];
        }
        if self.live.as_deref() != Some(str_of(params, "session_id")) {
            return Vec::new();
        }
        let text = str_of(&payload, "text").to_owned();
        match kind {
            "message.start" => vec![Event::ReplyStarted],
            "message.delta" if !text.is_empty() => vec![Event::Delta(text)],
            "message.complete" => vec![Event::ReplyDone {
                text,
                failed: str_of(&payload, "status") == "error",
            }],
            "thinking.delta" | "status.update" => vec![Event::Activity(text)],
            "tool.start" => vec![Event::ToolStart(ToolCall::start(&payload))],
            "tool.complete" => vec![Event::ToolComplete(ToolCall::complete(&payload))],
            "error" => vec![Event::Error(str_of(&payload, "message").to_owned())],
            _ => Vec::new(),
        }
    }

    fn on_request(&mut self, id: &str, method: &str, params: &Value) -> (Vec<Event>, Vec<String>) {
        if self.live.as_deref() == Some(str_of(params, "session_id")) {
            if let Some(ask) = ask(id, method, params) {
                return (vec![Event::Ask(ask)], Vec::new());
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

    #[test]
    fn a_first_message_creates_the_session_then_submits_it() {
        let mut p = Protocol::default();
        let create = p.on_command(Command::Submit { text: "hi".into() });
        assert_eq!(value(&create[0])["method"], "session.create");
        assert!(p
            .on_command(Command::Submit {
                text: "again".into()
            })
            .is_empty());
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
        let create = p.on_command(Command::Submit { text: "hi".into() });
        p.on_frame(&reply(&create[0], json!({"session_id": "s1"})));
        let delta = |sid| event(sid, "message.delta", json!({"text": "He", "segment": 0}));
        assert_eq!(p.on_frame(&delta("s1")).0, [Event::Delta("He".into())]);
        assert!(p.on_frame(&delta("other")).0.is_empty());
        let done = event(
            "s1",
            "message.complete",
            json!({"text": "Hello", "status": "complete"}),
        );
        assert_eq!(
            p.on_frame(&done).0,
            [Event::ReplyDone {
                text: "Hello".into(),
                failed: false
            }]
        );
    }

    #[test]
    fn tool_start_and_complete_become_tool_events() {
        let mut p = Protocol::default();
        let create = p.on_command(Command::Submit { text: "hi".into() });
        p.on_frame(&reply(&create[0], json!({"session_id": "s1"})));
        let start = event(
            "s1",
            "tool.start",
            json!({"tool_id": "t1", "name": "bash", "context": "ls -la", "args": {}}),
        );
        match &p.on_frame(&start).0[..] {
            [Event::ToolStart(call)] => {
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
            [Event::ToolComplete(call)] => {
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
            [Event::Opened {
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
            }]
        );
    }

    #[test]
    fn approvals_surface_and_unknown_requests_are_declined() {
        let mut p = Protocol::default();
        let create = p.on_command(Command::Submit { text: "hi".into() });
        p.on_frame(&reply(&create[0], json!({"session_id": "s1"})));
        let request = |method| {
            json!({"jsonrpc": "2.0", "id": "srq-1", "method": method,
            "params": {"session_id": "s1", "command": "rm -r x"}})
            .to_string()
        };
        let (events, _) = p.on_frame(&request("approval"));
        let Event::Ask(card) = &events[0] else {
            panic!("{events:?}")
        };
        assert_eq!(
            card.options[0],
            ("Allow once".into(), json!({"choice": "once"}))
        );
        let (events, frames) = p.on_frame(&request("sudo"));
        assert!(events.is_empty());
        assert_eq!(value(&frames[0])["error"]["code"], -32601);
    }
}
