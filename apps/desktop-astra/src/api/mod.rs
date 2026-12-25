//! Everything that talks to the Hermes backend, matched against `hermes serve`.
//!
//! - [`backend`] finds or starts the backend; [`setup`] installs it on first launch.
//! - [`gateway`] is the JSON-RPC protocol on `/api/ws` (chat, history, approvals).
//! - [`socket`] is the thread that owns that WebSocket.
//! - [`client`], [`model`], [`http`] are the REST calls behind the panes.
//! - [`rest`] is the thread that polls and writes over REST.

pub mod backend;
pub mod client;
pub mod gateway;
pub mod http;
pub mod model;
pub mod rest;
pub mod setup;
pub mod socket;
