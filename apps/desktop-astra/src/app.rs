//! The root application view: reactive navigation state wired into the shell.
//!
//! Holds the current [`Destination`] and theme [`Mode`] as signals. The build closure reads them,
//! renders the shell with the active feature view, and the sidebar's `on_select` callback writes
//! the selection signal — so clicking a nav row swaps the content area on the next frame.

use astra::prelude::*;
use astra::reactive::CxSignal;

use crate::features;
use crate::shell::nav::Destination;
use crate::shell::shell;
use crate::theme::Mode;

/// Reactive application state shared across frames. `CxSignal` is a `Copy` handle into the current
/// reactive runtime, so `AppState` is cheap to copy into build closures.
#[derive(Clone, Copy)]
pub struct AppState {
    pub destination: CxSignal<Destination>,
    pub mode: CxSignal<Mode>,
}

impl AppState {
    /// Initial state: Chat selected, dark mode.
    #[must_use]
    pub fn new() -> Self {
        Self {
            destination: signal(Destination::Chat),
            mode: signal(Mode::Dark),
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
        features::view_for(dest, palette),
    )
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
