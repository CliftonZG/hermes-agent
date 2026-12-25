//! Models area — the model picker and provider catalog.
//!
//! Ported from the Electron model picker. Lists available [`ModelOption`]s as a selectable list;
//! the active model is highlighted and `aria-selected`. Selecting a row reports its qualified id
//! (`provider/model`) so the app can set the global model.

use std::rc::Rc;

use astra::prelude::*;

use crate::api::model::ModelOption;
use crate::features::area_heading;
use crate::theme::Palette;

pub const AREA_LABEL: &str = "Models";

/// Approximate per-row height for sizing the scroll content.
const APPROX_ROW_HEIGHT: f32 = 52.0;

/// The live models view: the picker list. `active` is the current global model's qualified id;
/// `on_select` fires with a qualified id when a row is clicked.
#[must_use]
pub fn models_view(
    models: &[ModelOption],
    active: Option<&str>,
    width: f32,
    height: f32,
    palette: Palette,
    on_select: impl Fn(String) + 'static,
) -> impl View {
    let on_select: Rc<dyn Fn(String)> = Rc::new(on_select);
    let heading = area_heading(
        AREA_LABEL,
        "Choose and configure the models your agent uses.",
        palette,
    );

    if models.is_empty() {
        return VStack::new(16.0)
            .push(heading)
            .push(
                text("No models available. Configure a provider to get started.")
                    .font_size(14.0)
                    .foreground(palette.text_muted),
            )
            .fill_max_size();
    }

    let list_h = (height - 72.0).max(160.0);
    let content_h = (models.len() as f32 * APPROX_ROW_HEIGHT).max(list_h);
    let mut list = scroll_view(width, list_h, content_h).scroll_id("models.picker");
    let mut col = VStack::new(4.0);
    for model in models {
        let is_active = active == Some(model.qualified_id().as_str());
        col = col.push(model_row(model, is_active, palette, Rc::clone(&on_select)));
    }
    list = list.push(col.pad(4.0));

    VStack::new(16.0).push(heading).push(list).fill_max_size()
}

/// One model row: `provider/model` with a context-length caption and a configured marker.
fn model_row(
    model: &ModelOption,
    active: bool,
    palette: Palette,
    on_select: Rc<dyn Fn(String)>,
) -> impl View {
    let fg = if active { palette.accent } else { palette.text };
    let bg = if active {
        palette.selected_bg
    } else {
        palette.surface_bg
    };
    let id = model.qualified_id();
    let caption = {
        let ctx = model.context_label();
        if model.configured {
            if ctx.is_empty() {
                model.provider.clone()
            } else {
                format!("{} · {ctx}", model.provider)
            }
        } else if ctx.is_empty() {
            format!("{} · not configured", model.provider)
        } else {
            format!("{} · {ctx} · not configured", model.provider)
        }
    };

    VStack::new(2.0)
        .push(
            text(model.model.clone())
                .font_size(14.0)
                .semibold()
                .foreground(fg),
        )
        .push(text(caption).font_size(11.0).foreground(palette.text_muted))
        .fill_width()
        .pad_xy(12.0, 10.0)
        .rounded(8.0)
        .background(bg)
        .selected(active)
        .role(SemanticsRoleTag::ListItem)
        .a11y_label(id.clone())
        .on_click(move || on_select(id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;
    use std::cell::RefCell;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: 800.0,
            max_height: 600.0,
        })
    }

    fn models() -> Vec<ModelOption> {
        vec![
            ModelOption {
                provider: "openai".into(),
                model: "gpt-4o".into(),
                effective_context_length: Some(128_000),
                configured: true,
            },
            ModelOption {
                provider: "anthropic".into(),
                model: "claude-sonnet".into(),
                effective_context_length: Some(200_000),
                configured: true,
            },
        ]
    }

    #[test]
    fn empty_catalog_prompts_to_configure_a_provider() {
        let mut s = scene();
        let frame = s.render(models_view(
            &[],
            None,
            800.0,
            600.0,
            Palette::dark(),
            |_| {},
        ));
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label.contains("No models available")));
    }

    #[test]
    fn lists_models_by_qualified_id() {
        let list = models();
        let mut s = scene();
        let frame = s.render(models_view(
            &list,
            None,
            800.0,
            600.0,
            Palette::dark(),
            |_| {},
        ));
        assert!(frame.semantics.iter().any(|n| n.label == "openai/gpt-4o"));
        assert!(frame
            .semantics
            .iter()
            .any(|n| n.label == "anthropic/claude-sonnet"));
    }

    #[test]
    fn the_active_model_is_marked_selected() {
        let list = models();
        let mut s = scene();
        let frame = s.render(models_view(
            &list,
            Some("anthropic/claude-sonnet"),
            800.0,
            600.0,
            Palette::dark(),
            |_| {},
        ));
        let active = frame
            .get_by_label("anthropic/claude-sonnet")
            .expect("active model node");
        assert_eq!(active.state.selected, Some(true));
    }

    #[test]
    fn selecting_a_model_reports_its_qualified_id() {
        let picked: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&picked);
        let list = models();
        let mut s = scene();
        s.render_with(move || {
            let sink = Rc::clone(&sink);
            models_view(&list, None, 800.0, 600.0, Palette::dark(), move |id| {
                *sink.borrow_mut() = Some(id)
            })
        });
        assert!(s.click_label_action("openai/gpt-4o"));
        assert_eq!(picked.borrow().as_deref(), Some("openai/gpt-4o"));
    }
}
