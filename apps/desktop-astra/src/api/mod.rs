//! Backend API: typed models and a transport-agnostic client for the Hermes REST surface.
//!
//! - [`model`] — serde request/response types ported from `apps/desktop/src/types/hermes.ts`.
//! - [`client`] — [`client::ApiClient`] over a [`client::Transport`] seam, with a hermetic
//!   [`client::FakeTransport`] for tests. A live HTTP transport is added when the app runs against
//!   a real backend; the gateway's WebSocket canonical/prompt protocol is a later increment.

// The HTTP client (transport trait, ApiClient, FakeTransport) is built and tested ahead of the
// live fetch loop that drives panes from a real backend (next increment). The Local Models pane
// already consumes the `model` types. Allow dead code on the client until the fetch loop lands.
#[allow(dead_code)]
pub mod client;
pub mod model;
