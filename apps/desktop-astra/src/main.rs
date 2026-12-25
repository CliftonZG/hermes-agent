//! Hermes desktop — native Rust UI on the Astra framework.
//!
//! A from-scratch port of `apps/desktop` (Electron + React). `main` opens a real GPU window and
//! mounts the reactive root view; all UI logic lives in the modules below and is covered by
//! headless `astra::testing::TestScene` tests.

// The API client is built ahead of its first UI consumer (the status/Local Models panes, next
// increment). It is fully covered by its own tests; allow dead code until a pane wires it in.
#[allow(dead_code)]
mod api;
mod app;
mod features;
mod shell;
mod theme;

use app::{root_view, AppState};
use astra_app::{run_app, AppConfig};

fn main() {
    let state = AppState::new();
    let dark = matches!(state.mode.get(), theme::Mode::Dark);
    let config = AppConfig::default()
        .title("Hermes")
        .size(1180.0, 760.0)
        .dark_mode(dark);

    run_app(config, move || root_view(state));
}
