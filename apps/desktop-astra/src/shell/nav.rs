//! Navigation model: the top-level destinations in the Hermes desktop and the selection state.
//!
//! The Electron app routes between feature areas (chat, models, settings, …) through its sidebar.
//! This ports that as a flat enum of destinations plus a reactive selection signal, so the shell
//! highlights the active item and the content area renders the matching feature view.

/// A top-level navigation destination, one per sidebar entry. Ordering here is the sidebar order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Destination {
    Chat,
    Models,
    LocalModels,
    Settings,
}

impl Destination {
    /// Every destination, in sidebar order.
    pub const ALL: [Destination; 4] = [
        Destination::Chat,
        Destination::Models,
        Destination::LocalModels,
        Destination::Settings,
    ];

    /// The sidebar label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Destination::Chat => "Chat",
            Destination::Models => "Models",
            Destination::LocalModels => "Local Models",
            Destination::Settings => "Settings",
        }
    }

    /// The sidebar icon (an astra SDF icon name).
    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Destination::Chat => "sparkles",
            Destination::Models => "layers",
            Destination::LocalModels => "download",
            Destination::Settings => "settings",
        }
    }

    /// The menu shortcut that opens it, as shown in the sidebar.
    #[must_use]
    pub const fn shortcut(self) -> &'static str {
        match self {
            Destination::Chat => "⌘1",
            Destination::Models => "⌘2",
            Destination::LocalModels => "⌘3",
            Destination::Settings => "⌘4",
        }
    }

    /// A stable action id for this destination, used by deep-link / command-palette routing
    /// (see `shell::destination_for_action`). The live sidebar navigates via closures.
    #[allow(dead_code)]
    #[must_use]
    pub const fn action_id(self) -> &'static str {
        match self {
            Destination::Chat => "nav.chat",
            Destination::Models => "nav.models",
            Destination::LocalModels => "nav.local_models",
            Destination::Settings => "nav.settings",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_destinations_have_distinct_labels_and_action_ids() {
        let labels: Vec<_> = Destination::ALL.iter().map(|d| d.label()).collect();
        let ids: Vec<_> = Destination::ALL.iter().map(|d| d.action_id()).collect();
        for i in 0..labels.len() {
            for j in (i + 1)..labels.len() {
                assert_ne!(labels[i], labels[j], "labels must be unique");
                assert_ne!(ids[i], ids[j], "action ids must be unique");
            }
        }
    }

    #[test]
    fn chat_is_the_first_destination() {
        assert_eq!(Destination::ALL[0], Destination::Chat);
    }
}
