//! Hermes desktop — native Rust UI on the Astra framework.
//!
//! A from-scratch port of `apps/desktop` (Electron + React). `main` opens a real GPU window and
//! mounts the reactive root view; all UI logic lives in the modules below and is covered by
//! headless `astra::testing::TestScene` tests.

mod api;
mod app;
mod features;
mod shell;
mod theme;

use std::time::Duration;

use api::client::ApiClient;
use api::http::HttpTransport;
use api::refresh::{drain_latest, Poller};
use app::{apply_snapshot, root_view, AppState, SESSIONS_LIMIT};
use astra_app::{run_app, AppConfig};

/// How often the background poller refreshes backend data.
const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

fn main() {
    let state = AppState::new();

    // When pointed at a local backend via HERMES_API (host:port, + optional HERMES_API_KEY), spawn
    // a background poller: it fetches off the UI thread and sends snapshots over a channel the
    // build closure drains each frame (signals are thread-local, so they're written here on the UI
    // thread). Absent/unreachable → the app opens empty and panes show their loading/empty states.
    // `_poller` is held for the process lifetime; dropping it stops the thread.
    let mut poller_rx = None;
    let mut _poller = None;
    if let Ok(authority) = std::env::var("HERMES_API") {
        let bearer = std::env::var("HERMES_API_KEY").ok();
        let client = ApiClient::new(HttpTransport::new(authority, bearer));
        let (poller, rx) = Poller::spawn(client, SESSIONS_LIMIT, REFRESH_INTERVAL);
        _poller = Some(poller);
        poller_rx = Some(rx);
    }

    // Start with the Hermes palette's tokens so widget painting (scroll surfaces, controls) matches
    // the app, not stock dark. Runtime theme flips go through set_app_theme in root_view.
    let config = AppConfig::default()
        .title("Hermes")
        .size(1180.0, 760.0)
        .theme(state.mode.get().palette().to_tokens());

    run_app(config, move || {
        // Drain the newest backend snapshot (if any) and apply it on the UI thread before building.
        if let Some(rx) = poller_rx.as_ref() {
            if let Some(snapshot) = drain_latest(rx) {
                for err in &snapshot.errors {
                    eprintln!("hermes: backend refresh: {err}");
                }
                apply_snapshot(snapshot, state);
            }
        }
        root_view(state)
    });
}
