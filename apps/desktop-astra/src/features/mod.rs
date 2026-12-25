//! Feature areas. One module per top-level [`crate::shell::nav::Destination`].
//!
//! Each area starts as a titled placeholder view and is filled in over successive increments as
//! the corresponding Electron feature is ported. The dispatch function [`view_for`] returns the
//! active area's view for the shell content region.

pub mod chat;
pub mod local_models;
pub mod models;
pub mod settings;

use astra::prelude::*;
use astra::widgets::ViewNode;

use crate::shell::nav::Destination;
use crate::theme::Palette;

/// The feature view for `dest`, painted with `palette`. Returns a `ViewNode` (the type-erasure
/// path) so the four arms, each a different `impl View` type, unify into one return type.
#[must_use]
pub fn view_for(dest: Destination, palette: Palette) -> ViewNode {
    let mut next = 0;
    match dest {
        Destination::Chat => chat::view(palette).into_node(&mut next),
        Destination::Models => models::view(palette).into_node(&mut next),
        // The Local Models pane renders live backend status; until the app wires an ApiClient +
        // refresh loop, the shell shows its loading state. Panels with data are driven from `app`.
        Destination::LocalModels => local_models::loading_view(palette).into_node(&mut next),
        Destination::Settings => settings::view(palette).into_node(&mut next),
    }
}

/// Shared heading used by every area until it has a real header. Keeps a consistent, testable
/// `label` so area tests can assert which view is mounted.
#[must_use]
pub(crate) fn area_heading(title: &str, subtitle: &str, palette: Palette) -> impl View {
    VStack::new(6.0)
        .push(text(title).font_size(24.0).bold().foreground(palette.text))
        .push(
            text(subtitle)
                .font_size(14.0)
                .foreground(palette.text_muted),
        )
}
