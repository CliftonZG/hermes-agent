//! Backend API: typed models and a transport-agnostic client for the Hermes REST surface.
//!
//! - [`model`] — serde request/response types ported from `apps/desktop/src/types/hermes.ts`.
//! - [`client`] — [`client::ApiClient`] over a [`client::Transport`] seam, with a hermetic
//!   [`client::FakeTransport`] for tests. A live HTTP transport is added when the app runs against
//!   a real backend; the gateway's WebSocket canonical/prompt protocol is a later increment.

pub mod client;
pub mod http;
pub mod model;
pub mod prompt;
pub mod refresh;
pub mod ws;
