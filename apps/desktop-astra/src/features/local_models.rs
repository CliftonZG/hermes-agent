//! Local Models area — the managed local inference runtime pane.
//!
//! Ported from `apps/desktop/src/app/settings/local-models-runtime-section.tsx`. Renders the
//! runtime's live state from [`LocalModelsStatus`]: a readiness pill, the installed build tag and
//! hardware backend, the server endpoint and active model, an update hint, and the primary action
//! (Install when the runtime is missing, Start/Stop otherwise).
//!
//! This is the first pane to consume the backend API client. The view itself is a pure function of
//! `(status, palette, on_action)` so it renders deterministically in tests with a fabricated
//! status; wiring it to a live `ApiClient` + refresh loop is the next step.

use astra::prelude::*;

use crate::api::model::LocalModelsStatus;
use crate::features::area_heading;
use crate::theme::Palette;

pub const AREA_LABEL: &str = "Local Models";

/// The actions the pane can request. The shell/app maps these to API client calls (POST endpoints
/// land in a following increment); the view only reports intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    InstallRuntime,
    StartServer,
    StopServer,
    ApplyUpdate,
}

impl Action {
    /// A stable label used both as the button caption and the a11y label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Action::InstallRuntime => "Install runtime",
            Action::StartServer => "Start server",
            Action::StopServer => "Stop server",
            Action::ApplyUpdate => "Apply update",
        }
    }
}

/// The placeholder shown before the first status load. Kept distinct from an empty/disabled state.
#[must_use]
pub fn loading_view(palette: Palette) -> impl View {
    VStack::new(16.0)
        .push(area_heading(
            AREA_LABEL,
            "Run models on this machine with the managed local runtime.",
            palette,
        ))
        .push(
            text("Loading runtime status…")
                .font_size(14.0)
                .foreground(palette.text_muted),
        )
        .fill_max_size()
}

/// The pane for a loaded `status`. `on_action` fires when the primary action button is clicked.
#[must_use]
pub fn status_view(
    status: LocalModelsStatus,
    palette: Palette,
    on_action: impl Fn(Action) + 'static,
) -> impl View {
    VStack::new(16.0)
        .push(area_heading(
            AREA_LABEL,
            "Run models on this machine with the managed local runtime.",
            palette,
        ))
        .push(readiness_pill(&status, palette))
        .push(detail_rows(&status, palette))
        .push(primary_action(&status, palette, on_action))
        .fill_max_size()
}

/// A colored pill summarizing runtime readiness (the `readiness_label` plus a tone color).
fn readiness_pill(status: &LocalModelsStatus, palette: Palette) -> impl View {
    let (tone, label) = if !status.enabled {
        (palette.text_muted, status.readiness_label())
    } else if status.server_running {
        (palette.success, status.readiness_label())
    } else if !status.runtime_installed {
        (palette.warning, status.readiness_label())
    } else {
        (palette.text_muted, status.readiness_label())
    };

    HStack::new(8.0)
        .push(dot(8.0).background(tone))
        .push(text(label).font_size(13.0).semibold().foreground(tone))
        .align_items(CrossAlign::Center)
        .pad_xy(12.0, 6.0)
        .rounded(999.0)
        .background(palette.hover_bg)
}

/// Build tag, backend, endpoint, and active model as labeled rows (only the known ones render).
fn detail_rows(status: &LocalModelsStatus, palette: Palette) -> impl View {
    let mut col = VStack::new(6.0);
    if !status.tag.is_empty() {
        col = col.push(detail_row("Build", &status.tag, palette));
    }
    if let Some(backend) = &status.runtime_backend {
        col = col.push(detail_row("Backend", backend, palette));
    }
    if let Some(url) = &status.server_base_url {
        col = col.push(detail_row("Endpoint", url, palette));
    }
    if let Some(model) = &status.active_model_id {
        col = col.push(detail_row("Active model", model, palette));
    } else {
        col = col.push(detail_row("Active model", "none", palette));
    }
    if status.update_available {
        col = col.push(detail_row("Update", "available", palette));
    }
    col
}

/// One "Label: value" row with muted label and primary value.
fn detail_row(label: &str, value: &str, palette: Palette) -> impl View {
    HStack::new(8.0)
        .push(
            text(label)
                .font_size(13.0)
                .foreground(palette.text_muted)
                .width(110.0),
        )
        .push(text(value).font_size(13.0).foreground(palette.text))
        .align_items(CrossAlign::Center)
}

/// The primary action button, chosen from the runtime's state.
fn primary_action(
    status: &LocalModelsStatus,
    palette: Palette,
    on_action: impl Fn(Action) + 'static,
) -> impl View {
    let action = if !status.runtime_installed {
        Action::InstallRuntime
    } else if status.update_available {
        Action::ApplyUpdate
    } else if status.server_running {
        Action::StopServer
    } else {
        Action::StartServer
    };

    let style = match action {
        Action::StopServer => ButtonStyle::Destructive,
        Action::InstallRuntime | Action::ApplyUpdate => ButtonStyle::Primary,
        Action::StartServer => ButtonStyle::Primary,
    };
    let _ = palette; // reserved for future per-tone styling of the action row
    button(action.label())
        .style(style)
        .a11y_label(action.label())
        .on_click(move || on_action(action))
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: 800.0,
            max_height: 600.0,
        })
    }

    fn status(enabled: bool, installed: bool, running: bool) -> LocalModelsStatus {
        LocalModelsStatus {
            enabled,
            tag: "b4242".into(),
            runtime_installed: installed,
            runtime_backend: Some("cuda".into()),
            server_running: running,
            server_base_url: running.then(|| "http://127.0.0.1:18434/v1".to_owned()),
            active_model_id: running.then(|| "hermes-4-llama".to_owned()),
            update_available: false,
        }
    }

    #[test]
    fn shows_install_when_runtime_missing() {
        let mut s = scene();
        let frame = s.render(status_view(
            status(true, false, false),
            Palette::dark(),
            |_| {},
        ));
        assert!(
            frame
                .semantics
                .iter()
                .any(|n| n.label == Action::InstallRuntime.label()),
            "missing runtime should offer Install"
        );
    }

    #[test]
    fn shows_start_when_installed_and_stopped() {
        let mut s = scene();
        let frame = s.render(status_view(
            status(true, true, false),
            Palette::dark(),
            |_| {},
        ));
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label == Action::StartServer.label()));
    }

    #[test]
    fn shows_stop_when_running_and_lists_endpoint_and_model() {
        let mut s = scene();
        let frame = s.render(status_view(
            status(true, true, true),
            Palette::dark(),
            |_| {},
        ));
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label == Action::StopServer.label()));
        // The running endpoint and active model are shown.
        assert!(frame.semantics.iter().any(|n| n.label.contains("18434")));
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label.contains("hermes-4-llama")));
    }

    #[test]
    fn clicking_the_primary_action_reports_it() {
        let got: Rc<RefCell<Option<Action>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&got);
        let mut s = scene();
        s.render_with(move || {
            status_view(status(true, true, false), Palette::dark(), {
                let sink = Rc::clone(&sink);
                move |a| *sink.borrow_mut() = Some(a)
            })
        });
        assert!(s.click_label_action(Action::StartServer.label()));
        assert_eq!(*got.borrow(), Some(Action::StartServer));
    }

    #[test]
    fn update_available_offers_apply_update_over_start_stop() {
        let mut st = status(true, true, false);
        st.update_available = true;
        let mut s = scene();
        let frame = s.render(status_view(st, Palette::dark(), |_| {}));
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label == Action::ApplyUpdate.label()));
    }
}
