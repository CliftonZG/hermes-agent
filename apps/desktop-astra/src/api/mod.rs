//! Backend API: typed models and a transport-agnostic client for the Hermes REST surface.
//!
//! - [`model`] — serde request/response types ported from `apps/desktop/src/types/hermes.ts`.
//! - [`client`] — [`client::ApiClient`] over a [`client::Transport`] seam, with a hermetic
//!   [`client::FakeTransport`] for tests. A live HTTP transport is added when the app runs against
//!   a real backend; the gateway's WebSocket canonical/prompt protocol is a later increment.

pub mod client;
pub mod http;
pub mod model;
// The prompt protocol (JSON-RPC prompt.submit + streamed message.* decode) is built and fully
// unit-tested ahead of the WebSocket transport that drives it (the next increment). Allow dead
// code until that adapter wires it into the chat loop. `apply_stream_event` lives in chat::message
// and is likewise exercised only by tests until then.
#[allow(dead_code)]
pub mod prompt;
pub mod refresh;
