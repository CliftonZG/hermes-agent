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

use api::client::ApiClient;
use api::http::HttpTransport;
use app::{load_into, root_view, AppState};
use astra_app::{run_app, AppConfig};

fn main() {
    let state = AppState::new();

    // Best-effort initial load from a local backend when one is pointed at via HERMES_API
    // (host:port), optionally with HERMES_API_KEY. Absent or unreachable → the app opens empty and
    // the panes render their loading/empty states. A live app would poll on a refresh tick and run
    // this off the UI thread; here it is a one-shot best-effort at startup.
    if let Ok(authority) = std::env::var("HERMES_API") {
        let bearer = std::env::var("HERMES_API_KEY").ok();
        let client = ApiClient::new(HttpTransport::new(authority, bearer));
        for err in load_into(&client, state) {
            eprintln!("hermes: initial backend load: {err}");
        }
    }

    // Start with the Hermes palette's tokens so widget painting (scroll surfaces, controls) matches
    // the app, not stock dark. Runtime theme flips go through set_app_theme in root_view.
    let config = AppConfig::default()
        .title("Hermes")
        .size(1180.0, 760.0)
        .theme(state.mode.get().palette().to_tokens());

    run_app(config, move || root_view(state));
}
