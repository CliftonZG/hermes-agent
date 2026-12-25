//! The message composer: a multiline input plus a Send button.
//!
//! Ported from the Electron chat composer. The input uses a stable `field_id` so its text survives
//! layout changes and can be read/cleared by the app. Send reports through an `on_send` callback;
//! the app reads the field value, appends a message, and clears the field.

use astra::prelude::*;
use astra::widgets::{current_field_value, request_set_field_value};

use crate::theme::Palette;

use std::rc::Rc;

/// Stable field id for the composer input, so the app and the Send button can read and clear it.
pub const COMPOSER_FIELD_ID: &str = "chat.composer";

/// Build the composer. `on_submit` fires with the message text when the user presses Enter in the
/// input or clicks Send. A single-line [`text_field`] submits on Enter via `on_text_submit`; the
/// Send button reads the field's live value through the field-value bus and routes it to the same
/// handler. Both paths clear the input afterward by queueing a field write.
#[must_use]
pub fn composer(width: f32, palette: Palette, on_submit: impl Fn(String) + 'static) -> impl View {
    let on_submit = Rc::new(on_submit);
    let enter_submit = Rc::clone(&on_submit);

    let input = text_field("Message Hermes…  (Enter to send)")
        .field_id(COMPOSER_FIELD_ID)
        .width(width - 110.0)
        .foreground(palette.text)
        .background(palette.window_bg)
        .rounded(10.0)
        .pad(10.0)
        .a11y_label("Message composer")
        .on_text_submit(move |text| {
            enter_submit(text);
            // Clear the input after an Enter submission.
            request_set_field_value(COMPOSER_FIELD_ID, "");
        });

    let button_submit = Rc::clone(&on_submit);
    let send = button("Send")
        .style(ButtonStyle::Primary)
        .a11y_label("Send")
        .on_click(move || {
            // A click handler can't receive the field text as an argument; read it from the bus.
            let text = current_field_value(COMPOSER_FIELD_ID).unwrap_or_default();
            button_submit(text);
            request_set_field_value(COMPOSER_FIELD_ID, "");
        });

    HStack::new(10.0)
        .push(input)
        .push(send)
        .align_items(CrossAlign::End)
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
    fn has_a_send_button() {
        let mut s = scene();
        let frame = s.render(composer(700.0, Palette::dark(), |_| {}));
        assert!(frame.semantics.iter().any(|n| n.label == "Send"));
    }

    #[test]
    fn pressing_enter_submits_then_clears_the_input() {
        let submitted: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&submitted);
        let mut s = scene();
        let build = move || {
            let sink = Rc::clone(&sink);
            composer(700.0, Palette::dark(), move |text| {
                sink.borrow_mut().push(text)
            })
        };
        s.render_with(build.clone());
        s.focus_field(COMPOSER_FIELD_ID);
        s.set_field_value(COMPOSER_FIELD_ID, "hello hermes");
        let outcome = s.dispatch(UiEvent::KeyDown {
            key: "Enter".into(),
            mods: KeyMods::default(),
        });
        assert!(outcome.handled);
        assert_eq!(&*submitted.borrow(), &["hello hermes".to_string()]);
        s.render_with(build);
        assert_eq!(s.field_value(COMPOSER_FIELD_ID).as_deref(), Some(""));
    }

    #[test]
    fn clicking_send_submits_the_live_field_text_then_clears() {
        let submitted: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&submitted);
        let mut s = scene();
        let build = move || {
            let sink = Rc::clone(&sink);
            composer(700.0, Palette::dark(), move |text| {
                sink.borrow_mut().push(text)
            })
        };
        s.render_with(build.clone());
        s.set_field_value(COMPOSER_FIELD_ID, "via the button");
        s.render_with(build.clone()); // publish the field value to the bus
        assert!(s.click_label_action("Send"));
        assert_eq!(&*submitted.borrow(), &["via the button".to_string()]);
        s.render_with(build);
        assert_eq!(s.field_value(COMPOSER_FIELD_ID).as_deref(), Some(""));
    }
}
