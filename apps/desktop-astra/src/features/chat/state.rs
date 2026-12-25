//! The open conversation, updated from gateway events.

use crate::api::gateway::{Ask, Event, ToolCall};

/// One item in the transcript, in arrival order. An assistant turn can interleave text and tool
/// calls (text → run a tool → more text), so the transcript is a flat sequence rather than a
/// user/assistant pair list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Something the person said.
    User(String),
    /// A chunk of the agent's reply (Markdown).
    Assistant(String),
    /// A tool the agent ran, shown as a card.
    Tool(ToolCall),
}

impl Message {
    #[must_use]
    pub fn user(text: &str) -> Self {
        Message::User(text.to_owned())
    }

    /// The text of a user or assistant message (empty for a tool card).
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Message::User(t) | Message::Assistant(t) => t,
            Message::Tool(_) => "",
        }
    }

    /// Whether this is the person's message (for bubble alignment and a11y).
    #[must_use]
    pub fn is_user(&self) -> bool {
        matches!(self, Message::User(_))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Starting,
    Up,
    Down(String),
    /// First-run setup could not install or start Hermes.
    SetupFailed(String),
}

#[derive(Debug, Clone, Default)]
pub struct ChatState {
    pub connection: Connection,
    /// Stored session id of an opened conversation.
    pub session: Option<String>,
    pub messages: Vec<Message>,
    pub ask: Option<Ask>,
    pub busy: bool,
    /// What the agent is doing right now.
    pub activity: String,
    /// The latest first-run setup lines, newest last.
    pub setup: Vec<String>,
    /// A message held until the local model server is up.
    pub waiting_for_local: Option<String>,
}

impl ChatState {
    /// The current assistant text item to append to, starting a new one when the last item is a
    /// user message or a tool card (so text after a tool becomes its own paragraph block).
    fn reply(&mut self) -> &mut String {
        if !matches!(self.messages.last(), Some(Message::Assistant(_))) {
            self.messages.push(Message::Assistant(String::new()));
        }
        match self.messages.last_mut() {
            Some(Message::Assistant(text)) => text,
            _ => unreachable!("just pushed an assistant item"),
        }
    }

    /// Record a tool starting, or (if its id is already present) a tool completing.
    fn apply_tool(&mut self, call: ToolCall) {
        if let Some(Message::Tool(existing)) = self
            .messages
            .iter_mut()
            .rev()
            .find(|m| matches!(m, Message::Tool(c) if c.id == call.id && !call.id.is_empty()))
        {
            *existing = call;
        } else {
            self.messages.push(Message::Tool(call));
        }
    }

    fn settle(&mut self) {
        self.busy = false;
        self.activity.clear();
        self.ask = None;
    }

    pub fn apply(&mut self, event: Event) {
        match event {
            Event::Setup(line) => {
                self.setup.push(line);
                if self.setup.len() > 6 {
                    self.setup.remove(0);
                }
            }
            Event::SetupFailed(why) => {
                self.connection = Connection::SetupFailed(why);
            }
            Event::Connected => {
                self.connection = Connection::Up;
                self.setup.clear();
            }
            Event::Disconnected(why) => {
                self.settle();
                self.connection = Connection::Down(why);
            }
            Event::Opened { messages, .. } => {
                self.messages = messages
                    .into_iter()
                    .map(|m| {
                        if m.user {
                            Message::User(m.text)
                        } else {
                            Message::Assistant(m.text)
                        }
                    })
                    .collect();
                self.activity.clear();
            }
            Event::ReplyStarted => {
                self.busy = true;
                self.activity = "Thinking…".into();
            }
            Event::Delta(text) => {
                self.activity.clear();
                self.reply().push_str(&text);
            }
            Event::ReplyDone { text, failed } => {
                // Streamed text stands; the final text fills a reply that never streamed (last item
                // is not assistant text) and shows the failure message.
                let needs_text =
                    !matches!(self.messages.last(), Some(Message::Assistant(_))) || failed;
                if !text.is_empty() && needs_text {
                    *self.reply() = text;
                }
                self.settle();
            }
            Event::ToolStart(call) | Event::ToolComplete(call) => {
                self.busy = true;
                self.activity.clear();
                self.apply_tool(call);
            }
            Event::Activity(text) => self.activity = text,
            Event::Ask(ask) => self.ask = Some(ask),
            Event::AskClosed(id) => {
                if self.ask.as_ref().is_some_and(|a| a.id == id) {
                    self.ask = None;
                }
            }
            Event::Error(why) => {
                self.settle();
                self.activity = why;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas_build_one_reply_and_the_final_text_is_not_duplicated() {
        let mut chat = ChatState::default();
        chat.messages.push(Message::user("hi"));
        for event in [
            Event::ReplyStarted,
            Event::Delta("Hel".into()),
            Event::Delta("lo".into()),
        ] {
            chat.apply(event);
        }
        chat.apply(Event::ReplyDone {
            text: "Hello".into(),
            failed: false,
        });
        assert_eq!(chat.messages.len(), 2);
        assert_eq!(chat.messages[1].text(), "Hello");
        assert!(!chat.busy);
    }

    #[test]
    fn a_reply_that_never_streamed_still_appears() {
        let mut chat = ChatState::default();
        chat.messages.push(Message::user("hi"));
        chat.apply(Event::ReplyDone {
            text: "provider unavailable".into(),
            failed: true,
        });
        assert_eq!(chat.messages[1].text(), "provider unavailable");
    }

    #[test]
    fn a_tool_call_interleaves_between_text_and_updates_in_place() {
        let mut chat = ChatState::default();
        chat.messages.push(Message::user("fix it"));
        chat.apply(Event::ReplyStarted);
        chat.apply(Event::Delta("Let me look.".into()));
        chat.apply(Event::ToolStart(ToolCall {
            id: "t1".into(),
            name: "bash".into(),
            context: "ls".into(),
            ..ToolCall::default()
        }));
        // Text after the tool is its own assistant block, not appended to the pre-tool text.
        chat.apply(Event::Delta("Found it.".into()));
        chat.apply(Event::ToolComplete(ToolCall {
            id: "t1".into(),
            name: "bash".into(),
            context: "ls".into(),
            result: "a\nb".into(),
            error: Some(false),
            args: String::new(),
        }));
        chat.apply(Event::ReplyDone {
            text: String::new(),
            failed: false,
        });

        // user, "Let me look.", tool(t1), "Found it."
        assert_eq!(chat.messages.len(), 4);
        assert_eq!(chat.messages[1].text(), "Let me look.");
        match &chat.messages[2] {
            Message::Tool(call) => {
                assert_eq!(call.result, "a\nb");
                assert!(
                    !call.running(),
                    "the start was updated to the completed call in place"
                );
            }
            other => panic!("expected a tool card, got {other:?}"),
        }
        assert_eq!(chat.messages[3].text(), "Found it.");
    }
}
