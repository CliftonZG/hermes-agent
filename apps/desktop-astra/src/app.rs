//! The root application view: reactive navigation state wired into the shell.
//!
//! Holds the current [`Destination`] and theme [`Mode`] as signals. The build closure reads them,
//! renders the shell with the active feature view, and the sidebar's `on_select` callback writes
//! the selection signal — so clicking a nav row swaps the content area on the next frame.

use astra::prelude::*;
use astra::reactive::CxSignal;

use crate::api::model::LocalModelsStatus;
use crate::features;
use crate::features::local_models::Action as LocalModelsAction;
use crate::shell::nav::Destination;
use crate::shell::shell;
use crate::theme::{Mode, Palette};

/// Reactive application state shared across frames. `CxSignal` is a `Copy` handle into the current
/// reactive runtime, so `AppState` is cheap to copy into build closures.
///
/// Per-feature data lives here as signals. `local_models` is `None` until the first status load,
/// which drives the pane's loading-vs-loaded rendering. A real app populates it from the API
/// client on a refresh tick; tests set it directly.
#[derive(Clone, Copy)]
pub struct AppState {
    pub destination: CxSignal<Destination>,
    pub mode: CxSignal<Mode>,
    pub local_models: CxSignal<Option<LocalModelsStatus>>,
}

impl AppState {
    /// Initial state: Chat selected, dark mode, no data loaded yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            destination: signal(Destination::Chat),
            mode: signal(Mode::Dark),
            local_models: signal(None),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Build the root view for `state`. Pure in `state`: given the same signals it produces the same
/// tree, so it can be mounted by `run_app` or driven headlessly in tests.
#[must_use]
pub fn root_view(state: AppState) -> impl View {
    let dest = state.destination.get();
    let palette = state.mode.get().palette();
    let destination = state.destination;

    shell(
        dest,
        palette,
        move |picked| destination.set(picked),
        content_for(state, dest, palette),
    )
}

/// The content view for `dest`. Data-backed areas read their signal from `state`; the rest defer
/// to the stateless [`features::view_for`] dispatcher.
fn content_for(state: AppState, dest: Destination, palette: Palette) -> astra::widgets::ViewNode {
    use astra::widgets::View;
    let mut next = 0;
    match dest {
        Destination::LocalModels => local_models_content(state, palette).into_node(&mut next),
        other => features::view_for(other, palette),
    }
}

/// Local Models pane bound to the status signal: its loaded view when status is present (actions
/// write intent back through `on_action`), otherwise the loading placeholder.
fn local_models_content(state: AppState, palette: Palette) -> astra::widgets::ViewNode {
    use astra::widgets::View;
    let mut next = 0;
    match state.local_models.get() {
        Some(status) => features::local_models::status_view(status, palette, move |action| {
            apply_local_models_action(state, action);
        })
        .into_node(&mut next),
        None => features::local_models::loading_view(palette).into_node(&mut next),
    }
}

/// Handle a Local Models pane action. The mutating API calls (install/start/stop/update) land in a
/// later increment; for now the optimistic local-state transitions keep the pane responsive and
/// testable. Returns nothing; it writes the status signal.
fn apply_local_models_action(state: AppState, action: LocalModelsAction) {
    let Some(mut status) = state.local_models.get() else {
        return;
    };
    match action {
        LocalModelsAction::StartServer => status.server_running = true,
        LocalModelsAction::StopServer => {
            status.server_running = false;
            status.active_model_id = None;
        }
        LocalModelsAction::InstallRuntime => status.runtime_installed = true,
        LocalModelsAction::ApplyUpdate => status.update_available = false,
    }
    state.local_models.set(Some(status));
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: 1100.0,
            max_height: 720.0,
        })
    }

    #[test]
    fn starts_on_the_chat_area() {
        let state = AppState::new();
        let mut s = scene();
        let frame = s.render_with(move || root_view(state));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == features::chat::AREA_LABEL),
            "the app should open on the Chat area"
        );
    }

    #[test]
    fn clicking_a_nav_row_switches_the_content_area() {
        let state = AppState::new();
        let mut s = scene();
        s.render_with(move || root_view(state));

        // Click "Local Models" in the rail, then rebuild and confirm its area is mounted.
        assert!(s.click_label_action(Destination::LocalModels.label()));
        let frame = s.render_with(move || root_view(state));
        assert_eq!(state.destination.get(), Destination::LocalModels);
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == features::local_models::AREA_LABEL),
            "content area should switch to Local Models after clicking its nav row"
        );
    }

    #[test]
    fn local_models_pane_shows_loading_until_status_arrives_then_renders_it() {
        let state = AppState::new();
        state.destination.set(Destination::LocalModels);
        let mut s = scene();

        // No status yet → loading placeholder, no action button.
        let frame = s.render_with(move || root_view(state));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label.contains("Loading runtime status")),
            "pane should show its loading state before status loads"
        );

        // Status arrives: runtime installed, server stopped → Start action appears.
        state.local_models.set(Some(LocalModelsStatus {
            enabled: true,
            tag: "b4242".into(),
            runtime_installed: true,
            runtime_backend: Some("cuda".into()),
            server_running: false,
            server_base_url: None,
            active_model_id: None,
            update_available: false,
        }));
        let frame = s.render_with(move || root_view(state));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == features::local_models::Action::StartServer.label()),
            "loaded, stopped runtime should offer Start"
        );
    }

    #[test]
    fn starting_the_server_from_the_pane_flips_status_to_running() {
        let state = AppState::new();
        state.destination.set(Destination::LocalModels);
        state.local_models.set(Some(LocalModelsStatus {
            enabled: true,
            tag: "b4242".into(),
            runtime_installed: true,
            runtime_backend: Some("cuda".into()),
            server_running: false,
            server_base_url: None,
            active_model_id: None,
            update_available: false,
        }));
        let mut s = scene();
        s.render_with(move || root_view(state));

        assert!(s.click_label_action(features::local_models::Action::StartServer.label()));
        assert!(
            state
                .local_models
                .get()
                .expect("status present")
                .server_running,
            "clicking Start should transition the runtime to running"
        );

        // Rebuild: the pane now offers Stop.
        let frame = s.render_with(move || root_view(state));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == features::local_models::Action::StopServer.label()),
            "a running runtime should offer Stop"
        );
    }

    #[test]
    fn switching_theme_mode_repaints_with_the_other_palette() {
        let state = AppState::new();
        let mut s = scene();
        s.render_with(move || root_view(state));
        state.mode.set(Mode::Light);
        let frame = s.render_with(move || root_view(state));
        // The Chat area is still mounted; the palette change is a repaint, not a remount.
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label == features::chat::AREA_LABEL));
    }
}
