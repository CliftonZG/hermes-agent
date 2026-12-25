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

/// The pane for a loaded `status`. `on_action` fires for the primary action button;
/// `on_select_engine` fires with an engine name when a different engine is chosen.
#[must_use]
pub fn status_view(
    status: LocalModelsStatus,
    palette: Palette,
    on_action: impl Fn(Action) + 'static,
    on_select_engine: impl Fn(String) + 'static,
) -> impl View {
    VStack::new(16.0)
        .push(area_heading(
            AREA_LABEL,
            "Run models on this machine with the managed local runtime.",
            palette,
        ))
        .push(readiness_pill(&status, palette))
        .push(detail_rows(&status, palette))
        .push(engine_selector(&status, palette, on_select_engine))
        .push(primary_action(&status, palette, on_action))
        .fill_max_size()
}

/// The inference-engine selector: one selectable row per available engine, the active one marked
/// `aria-selected`. Renders empty (zero-height) when the backend reports no engines (older
/// backend or the pluggable-engine support is off). Consumes the Python engine registry's catalog.
fn engine_selector(
    status: &LocalModelsStatus,
    palette: Palette,
    on_select_engine: impl Fn(String) + 'static,
) -> impl View {
    use std::rc::Rc;
    let on_select: Rc<dyn Fn(String)> = Rc::new(on_select_engine);
    let mut col = VStack::new(6.0);
    if status.available_engines.is_empty() {
        return col; // nothing to choose; section collapses
    }
    col = col.push(
        text("Inference engine")
            .font_size(13.0)
            .semibold()
            .foreground(palette.text_muted),
    );
    for engine in &status.available_engines {
        let active = status.engine.as_deref() == Some(engine.name.as_str());
        col = col.push(engine_row(engine, active, palette, Rc::clone(&on_select)));
    }
    col
}

/// One engine row: display name + availability caption, selectable and clickable. Returns a
/// `ViewNode` so the clickable and disabled branches (different modifier types) unify.
fn engine_row(
    engine: &crate::api::model::EngineInfo,
    active: bool,
    palette: Palette,
    on_select: std::rc::Rc<dyn Fn(String)>,
) -> astra::widgets::ViewNode {
    use astra::widgets::View;
    let fg = if active { palette.accent } else { palette.text };
    let bg = if active {
        palette.selected_bg
    } else {
        palette.surface_bg
    };
    let name = engine.name.clone();
    let caption = if engine.available {
        "installed"
    } else {
        "not installed"
    };

    let row = HStack::new(10.0)
        .push(
            text(engine.display_name())
                .font_size(13.0)
                .foreground(fg)
                .fill_width(),
        )
        .push(text(caption).font_size(11.0).foreground(palette.text_muted))
        .align_items(CrossAlign::Center)
        .fill_width()
        .pad_xy(12.0, 9.0)
        .rounded(8.0)
        .background(bg)
        .selected(active)
        .role(SemanticsRoleTag::ListItem)
        .a11y_label(engine.display_name());

    let mut next = 0;
    // Only an installed, non-active engine is actionable; others render inert.
    if engine.available && !active {
        row.on_click(move || on_select(name.clone()))
            .into_node(&mut next)
    } else {
        row.disabled(!engine.available).into_node(&mut next)
    }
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
            engine: None,
            available_engines: Vec::new(),
        }
    }

    /// Status with a two-engine catalog (llamacpp active+installed, uzu not installed).
    fn status_with_engines() -> LocalModelsStatus {
        LocalModelsStatus {
            engine: Some("llamacpp".into()),
            available_engines: vec![
                crate::api::model::EngineInfo {
                    name: "llamacpp".into(),
                    available: true,
                },
                crate::api::model::EngineInfo {
                    name: "uzu".into(),
                    available: false,
                },
            ],
            ..status(true, true, true)
        }
    }

    #[test]
    fn shows_install_when_runtime_missing() {
        let mut s = scene();
        let frame = s.render(status_view(
            status(true, false, false),
            Palette::dark(),
            |_| {},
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
            status_view(
                status(true, true, false),
                Palette::dark(),
                {
                    let sink = Rc::clone(&sink);
                    move |a| *sink.borrow_mut() = Some(a)
                },
                |_| {},
            )
        });
        assert!(s.click_label_action(Action::StartServer.label()));
        assert_eq!(*got.borrow(), Some(Action::StartServer));
    }

    #[test]
    fn update_available_offers_apply_update_over_start_stop() {
        let mut st = status(true, true, false);
        st.update_available = true;
        let mut s = scene();
        let frame = s.render(status_view(st, Palette::dark(), |_| {}, |_| {}));
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label == Action::ApplyUpdate.label()));
    }

    #[test]
    fn engine_selector_lists_engines_and_marks_the_active_one() {
        let mut s = scene();
        let frame = s.render(status_view(
            status_with_engines(),
            Palette::dark(),
            |_| {},
            |_| {},
        ));
        assert!(frame.semantics.iter().any(|n| n.label == "llama.cpp"));
        assert!(frame.semantics.iter().any(|n| n.label == "Mirai Uzu"));
        let active = frame.get_by_label("llama.cpp").expect("active engine node");
        assert_eq!(active.state.selected, Some(true));
    }

    #[test]
    fn selecting_an_installed_engine_reports_its_name() {
        // Make uzu installed and llamacpp active; click uzu.
        let mut st = status_with_engines();
        st.available_engines[1].available = true;
        let picked: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&picked);
        let mut s = scene();
        s.render_with(move || {
            let sink = Rc::clone(&sink);
            status_view(
                st.clone(),
                Palette::dark(),
                |_| {},
                move |name| *sink.borrow_mut() = Some(name),
            )
        });
        assert!(s.click_label_action("Mirai Uzu"));
        assert_eq!(picked.borrow().as_deref(), Some("uzu"));
    }

    #[test]
    fn engine_selector_is_absent_without_a_catalog() {
        let mut s = scene();
        // status() has no engines → no engine rows.
        let frame = s.render(status_view(
            status(true, true, true),
            Palette::dark(),
            |_| {},
            |_| {},
        ));
        assert!(!frame.semantics.iter().any(|n| n.label == "llama.cpp"));
        assert!(!frame
            .semantics
            .iter()
            .any(|n| n.label == "Inference engine"));
    }
}
