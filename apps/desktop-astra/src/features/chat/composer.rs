//! The message composer: a multiline input plus a Send button.
//!
//! Ported from the Electron chat composer. The input uses a stable `field_id` so its text survives
//! layout changes and can be read/cleared by the app. Send reports through an `on_send` callback;
//! the app reads the field value, appends a message, and clears the field.

use astra::prelude::*;

use crate::theme::Palette;

/// Stable field id for the composer input, so the app can read and clear its value.
pub const COMPOSER_FIELD_ID: &str = "chat.composer";

/// Build the composer. `on_submit` fires with the message text when the user presses Enter in the
/// input. A single-line [`text_field`] is used so Enter submits via `on_text_submit`.
///
/// Enter-to-send is the working submit path today. A Send *button* needs to read the field from a
/// click handler, which the framework cannot yet do (click closures have no app access) — that is
/// the next astra-ui gap to close; until then the composer is keyboard-submit only, which is the
/// primary interaction anyway.
#[must_use]
pub fn composer(width: f32, palette: Palette, on_submit: impl Fn(String) + 'static) -> impl View {
    let input = text_field("Message Hermes…  (press Enter to send)")
        .field_id(COMPOSER_FIELD_ID)
        .width(width - 24.0)
        .foreground(palette.text)
        .background(palette.window_bg)
        .rounded(10.0)
        .pad(10.0)
        .a11y_label("Message composer")
        .on_text_submit(on_submit);

    HStack::new(10.0)
        .push(input)
        .fill_width()
        .pad(12.0)
        .background(palette.surface_bg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra::testing::TestScene;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn scene() -> TestScene {
        TestScene::new(Constraints {
            max_width: 700.0,
            max_height: 160.0,
        })
    }

    use astra::events::{KeyMods, UiEvent};

    #[test]
    fn the_input_field_is_addressable_by_id() {
        // The app reads/clears the composer by this id; prove it is mounted and focusable.
        let mut s = scene();
        s.render(composer(700.0, Palette::dark(), |_| {}));
        assert!(
            s.focus_field(COMPOSER_FIELD_ID),
            "composer field should be focusable"
        );
        assert!(s.set_field_value(COMPOSER_FIELD_ID, "hello"));
        assert_eq!(s.field_value(COMPOSER_FIELD_ID).as_deref(), Some("hello"));
    }

    #[test]
    fn pressing_enter_submits_the_current_text() {
        let submitted: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&submitted);
        let mut s = scene();
        s.render_with(move || {
            let sink = Rc::clone(&sink);
            composer(700.0, Palette::dark(), move |text| {
                sink.borrow_mut().push(text)
            })
        });
        s.focus_field(COMPOSER_FIELD_ID);
        s.set_field_value(COMPOSER_FIELD_ID, "hello hermes");
        let outcome = s.dispatch(UiEvent::KeyDown {
            key: "Enter".into(),
            mods: KeyMods::default(),
        });
        assert!(outcome.handled);
        assert_eq!(&*submitted.borrow(), &["hello hermes".to_string()]);
    }
}
