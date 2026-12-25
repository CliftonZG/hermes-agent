//! Native host integration: the application menu bar and its action routing.
//!
//! Ports the Electron app's application menu to astra-app's declarative menu. Menu clicks arrive
//! on a platform thread (not the UI/reactive thread), so — like the backend poller — they are
//! mapped to a `Send` [`AppIntent`] and sent over a channel the build closure drains and applies
//! on the UI thread via [`apply_intent`].
//!
//! The menu *model* and the action→intent mapping are pure and unit-tested; installing the native
//! menu bar is macOS-only (astra-app's `install_macos_menu_bar`) and lives in `main`.

use astra_app::MenuItem;

use crate::app::AppState;
use crate::shell::nav::Destination;

/// Menu action ids. Stable strings the native menu carries and [`intent_for_action`] maps back.
pub mod action {
    pub const NEW_CHAT: &str = "app.new_chat";
    pub const GO_CHAT: &str = "nav.chat";
    pub const GO_MODELS: &str = "nav.models";
    pub const GO_LOCAL_MODELS: &str = "nav.local_models";
    pub const GO_SETTINGS: &str = "nav.settings";
    pub const TOGGLE_THEME: &str = "view.toggle_theme";
    pub const QUIT: &str = "app.quit";
}

/// A `Send` instruction produced by a menu click, applied on the UI thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppIntent {
    NewChat,
    Navigate(Destination),
    ToggleTheme,
    Quit,
}

/// The Hermes application menu. Grouped like the Electron app: an app menu (Quit), a File menu
/// (New Chat), a View menu (navigation + theme).
#[must_use]
pub fn app_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::submenu(
            "Hermes",
            vec![MenuItem::action_with_key(
                action::QUIT,
                "Quit Hermes",
                "CmdOrCtrl+Q",
            )],
        ),
        MenuItem::submenu(
            "File",
            vec![MenuItem::action_with_key(
                action::NEW_CHAT,
                "New Chat",
                "CmdOrCtrl+N",
            )],
        ),
        MenuItem::submenu(
            "View",
            vec![
                MenuItem::action_with_key(action::GO_CHAT, "Chat", "CmdOrCtrl+1"),
                MenuItem::action_with_key(action::GO_MODELS, "Models", "CmdOrCtrl+2"),
                MenuItem::action_with_key(action::GO_LOCAL_MODELS, "Local Models", "CmdOrCtrl+3"),
                MenuItem::action_with_key(action::GO_SETTINGS, "Settings", "CmdOrCtrl+4"),
                MenuItem::Separator,
                MenuItem::action_with_key(action::TOGGLE_THEME, "Toggle Theme", "CmdOrCtrl+T"),
            ],
        ),
    ]
}

/// Map a menu action id to an [`AppIntent`], or `None` for an unknown id.
#[must_use]
pub fn intent_for_action(action_id: &str) -> Option<AppIntent> {
    match action_id {
        action::NEW_CHAT => Some(AppIntent::NewChat),
        action::GO_CHAT => Some(AppIntent::Navigate(Destination::Chat)),
        action::GO_MODELS => Some(AppIntent::Navigate(Destination::Models)),
        action::GO_LOCAL_MODELS => Some(AppIntent::Navigate(Destination::LocalModels)),
        action::GO_SETTINGS => Some(AppIntent::Navigate(Destination::Settings)),
        action::TOGGLE_THEME => Some(AppIntent::ToggleTheme),
        action::QUIT => Some(AppIntent::Quit),
        _ => None,
    }
}

/// Apply an intent on the UI thread. Returns `true` when the app should quit.
#[must_use]
pub fn apply_intent(intent: AppIntent, state: AppState) -> bool {
    match intent {
        AppIntent::NewChat => state.new_chat(),
        AppIntent::Navigate(destination) => state.destination.set(destination),
        AppIntent::ToggleTheme => state.toggle_theme(),
        AppIntent::Quit => return true,
    }
    false
}
