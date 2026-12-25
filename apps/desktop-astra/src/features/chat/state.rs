//! The open conversation, updated from gateway events.

use crate::api::gateway::{Ask, Event};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub user: bool,
    pub text: String,
}

impl Message {
    #[must_use]
    pub fn user(text: &str) -> Self {
        Self {
            user: true,
            text: text.to_owned(),
        }
    }

    fn assistant(text: String) -> Self {
        Self { user: false, text }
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
    fn reply(&mut self) -> &mut String {
        if self.messages.last().is_none_or(|m| m.user) {
            self.messages.push(Message::assistant(String::new()));
        }
        let last = self.messages.len() - 1;
        &mut self.messages[last].text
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
                    .map(|m| Message {
                        user: m.user,
                        text: m.text,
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
                // Streamed text stands; the final text fills a reply that never streamed and
                // shows the failure message.
                if !text.is_empty() && (failed || self.messages.last().is_none_or(|m| m.user)) {
                    *self.reply() = text;
                }
                self.settle();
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
        assert_eq!(chat.messages[1].text, "Hello");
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
        assert_eq!(chat.messages[1].text, "provider unavailable");
    }
}
