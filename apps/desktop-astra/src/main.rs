//! Hermes desktop — native Rust UI on the Astra framework.
//!
//! A from-scratch port of `apps/desktop` (Electron + React). `main` opens a real GPU window and
//! mounts the reactive root view; all UI logic lives in the modules below and is covered by
//! headless `astra::testing::TestScene` tests.

mod api;
mod app;
mod features;
// The native menu is installed only on macOS (astra-app's menu backend is macOS-only), so its
// surface reads as dead code when building for other platforms. It is fully live on macOS and
// unit-tested on every platform.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod native;
mod shell;
mod theme;

use std::sync::mpsc;
use std::time::Duration;

use api::client::ApiClient;
use api::http::HttpTransport;
use api::refresh::{drain_latest, Poller};
use app::{apply_snapshot, root_view, AppState, SESSIONS_LIMIT};
use astra_app::{run_app, AppConfig};
use native::{apply_intent, AppIntent};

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
    // Native application menu. Clicks arrive on a platform thread, so the handler maps the action
    // id to a Send AppIntent and sends it over a channel the build closure drains on the UI thread
    // (menus can't touch the thread-local signals directly). macOS installs the NS menu bar; other
    // platforms keep the channel wired (no-op until their menu backend lands).
    let (intent_tx, intent_rx) = mpsc::channel::<AppIntent>();
    install_native_menu(intent_tx);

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
        // Apply any menu intents queued since the last frame.
        while let Ok(intent) = intent_rx.try_recv() {
            if apply_intent(intent, state) {
                // Quit: run_app owns the event loop and exposes no exit hook, so exit the process.
                std::process::exit(0);
            }
        }
        root_view(state)
    });
}

/// Install the native application menu and route its clicks into `intent_tx`. astra-app's menu
/// backend is macOS-only today, so this is macOS-only; elsewhere the menu isn't installed (the
/// channel stays idle) until other platform backends exist.
#[cfg(target_os = "macos")]
fn install_native_menu(intent_tx: mpsc::Sender<AppIntent>) {
    astra_app::set_menu_action_handler(move |action_id| {
        if let Some(intent) = native::intent_for_action(action_id) {
            let _ = intent_tx.send(intent);
        }
    });
    // SAFETY: called once on the main thread before the event loop starts, per the
    // install_macos_menu_bar contract.
    unsafe {
        astra_app::install_macos_menu_bar("Hermes", &native::app_menu());
    }
}

#[cfg(not(target_os = "macos"))]
fn install_native_menu(_intent_tx: mpsc::Sender<AppIntent>) {
    // No native menu backend on this platform yet; the app menu is macOS-only for now.
}
