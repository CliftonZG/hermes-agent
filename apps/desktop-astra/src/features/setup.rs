//! The first-launch screen while the app installs and starts Hermes, and what failed if it could
//! not, with a retry. Nothing here asks the person to open a terminal.

use astra::prelude::*;

use crate::app::AppState;
use crate::design::Theme;
use crate::features::chat::Connection;
use crate::ui::{banner, btn, display, rgba, Tone, Variant};

#[must_use]
pub fn view(state: AppState, size: (f32, f32), th: Theme) -> impl View {
    let chat = state.active_chat();
    let width = 560.0_f32.min(size.0 - 64.0);
    let mut column = VStack::new(16.0)
        .push(display("Setting up Hermes", th.t.display_xl, th))
        .push(
            text(
                "The first launch installs Hermes and the Python it runs on. It takes a minute \
                 or two and only happens once.",
            )
            .font_size(th.t.body)
            .foreground(rgba(th.c.text_secondary))
            .wrap(true)
            .max_size(width, 200.0),
        );
    let mut log = VStack::new(4.0);
    for line in &chat.setup {
        log = log.push(
            text(line.clone())
                .font_size(th.t.meta)
                .mono()
                .foreground(rgba(th.c.text_tertiary))
                .max_lines(1)
                .ellipsis()
                .max_size(width - 32.0, 20.0),
        );
    }
    column = column.push(
        log.width(width)
            .pad(16.0)
            .rounded(th.r.surface)
            .background(rgba(th.c.code))
            .border(1.0, rgba(th.c.hairline))
            .a11y_label("Setup log"),
    );
    if let Connection::SetupFailed(why) = &chat.connection {
        // The full reason (often a Python traceback from the backend) as wrapped mono text, so it
        // is readable rather than clipped — this is what diagnoses a crash.
        column = column
            .push(banner("Hermes could not start.", Tone::Bad, width, th))
            .push(
                text(why.clone())
                    .font_size(th.t.meta)
                    .mono()
                    .foreground(rgba(th.c.danger_text))
                    .wrap(true)
                    .max_size(width - 32.0, 400.0)
                    .pad(16.0)
                    .rounded(th.r.surface)
                    .background(rgba(th.c.code))
                    .border(1.0, rgba(th.c.danger_stroke)),
            )
            .push(btn("Try again", Variant::Primary, th, move || {
                state.retry_setup()
            }));
    } else {
        column = column.push(
            HStack::new(10.0)
                .push(
                    box_view()
                        .size(8.0, 8.0)
                        .rounded(1.0)
                        .background(rgba(th.c.brand_ink)),
                )
                .push(
                    text(
                        chat.setup
                            .last()
                            .cloned()
                            .unwrap_or_else(|| "Starting…".into()),
                    )
                    .font_size(th.t.body)
                    .foreground(rgba(th.c.text))
                    .max_lines(1)
                    .ellipsis()
                    .max_size(width - 24.0, 22.0),
                )
                .align_items(CrossAlign::Center),
        );
    }
    HStack::new(0.0)
        .push(column.width(width))
        .size(size.0, size.1)
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .background(rgba(th.c.canvas))
}
