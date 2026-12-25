//! Hermes desktop — a native Rust UI on the Astra framework.

mod api;
mod app;
mod design;
mod features;
// The native menu exists only on macOS.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod native;
mod shell;
mod ui;

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod screenshots;
#[cfg(test)]
mod ui_tests;

use std::sync::mpsc;

use api::backend::BackendProcess;
use app::{connect_outbox, root_view, AppState, Appearance, Outbox};
use astra_app::{run_app, AppConfig, FontStyle};
use design::FontSlot;

fn main() {
    let appearance = Appearance::load();
    let fonts = appearance.system().font_bindings();
    let state = AppState::with_appearance(appearance);
    let process = BackendProcess::default();

    let (commands, command_rx) = mpsc::channel();
    let (writes, write_rx) = mpsc::channel();
    let (event_tx, events) = mpsc::channel();
    let (snapshot_tx, snapshots) = mpsc::channel();
    let (endpoint_tx, endpoint_rx) = mpsc::channel();
    connect_outbox(Outbox { commands, writes });
    api::socket::spawn(
        process.clone(),
        command_rx,
        event_tx,
        endpoint_tx,
        astra_app::wake,
    );
    api::rest::spawn(endpoint_rx, write_rx, snapshot_tx, astra_app::wake);

    let (intent_tx, intents) = mpsc::channel();
    install_native_menu(intent_tx);

    let mut config = AppConfig::default()
        .title("Hermes")
        .size(1280.0, 820.0)
        .theme(state.theme().to_tokens());
    for (slot, bytes, weight) in fonts {
        let style = match slot {
            FontSlot::Sans => FontStyle::Sans,
            FontSlot::SansMedium => FontStyle::SansMedium,
            FontSlot::SansBold => FontStyle::SansBold,
            FontSlot::Display => FontStyle::Display,
        };
        config = config.font(style, bytes, weight);
    }

    let backend = process.clone();
    run_app(config, move || {
        while let Ok(event) = events.try_recv() {
            state.apply_routed(event);
        }
        while let Ok(snapshot) = snapshots.try_recv() {
            state.apply_snapshot(snapshot);
        }
        while let Ok(intent) = intents.try_recv() {
            if native::apply_intent(intent, state) {
                backend.stop();
                std::process::exit(0);
            }
        }
        astra_app::set_app_theme(state.theme().to_tokens());
        root_view(state, astra_app::window_size())
    });
    process.stop();
}

#[cfg(target_os = "macos")]
fn install_native_menu(intents: mpsc::Sender<native::AppIntent>) {
    astra_app::set_menu_action_handler(move |id| {
        if let Some(intent) = native::intent_for_action(id) {
            let _ = intents.send(intent);
            astra_app::wake();
        }
    });
    // SAFETY: called once on the main thread before the event loop starts.
    unsafe {
        astra_app::install_macos_menu_bar("Hermes", &native::app_menu());
    }
}

#[cfg(not(target_os = "macos"))]
fn install_native_menu(_intents: mpsc::Sender<native::AppIntent>) {}
