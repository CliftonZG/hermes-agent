//! A card for one tool the agent ran, shown inline in the transcript. While running it shows a
//! pulsing dot; when done it shows a check or a failure mark and the (bounded) result, which the
//! person can expand. Matches the Electron app's tool rows.

use astra::prelude::*;

use crate::api::gateway::ToolCall;
use crate::design::Theme;
use crate::features::chat::anim;
use crate::ui::{node, rgba};

/// An icon for a tool, by name. Unknown tools get a generic one.
fn glyph(name: &str) -> &'static str {
    let n = name.to_ascii_lowercase();
    if n.contains("web") || n.contains("fetch") || n.contains("http") || n.contains("browser") {
        "globe"
    } else if n.contains("bash")
        || n.contains("shell")
        || n.contains("terminal")
        || n.contains("run")
    {
        "terminal"
    } else if n.contains("search") || n.contains("grep") || n.contains("find") {
        "search"
    } else if n.contains("edit") || n.contains("patch") || n.contains("replace") {
        "edit"
    } else if n.contains("write")
        || n.contains("create")
        || n.contains("read")
        || n.contains("open")
        || n.contains("view")
        || n.contains("file")
    {
        "file"
    } else {
        "sparkles"
    }
}

/// A readable title from the tool name: `write_file` -> "Write file".
fn title(name: &str) -> String {
    let mut words = name.replace(['_', '-'], " ");
    if let Some(first) = words.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    if words.is_empty() {
        "Tool".into()
    } else {
        words
    }
}

/// The status mark on the right of the header: a pulsing dot while running, a tick or a cross when
/// done.
fn status(call: &ToolCall, th: Theme) -> astra::widgets::ViewNode {
    if call.running() {
        let beat = 0.4 + anim::pulse(1.1) * 0.6;
        return node(dot(8.0).background(rgba(th.c.brand_ink)).opacity(beat));
    }
    let failed = call.error == Some(true);
    let (g, ink) = if failed {
        ("close", th.c.danger_text)
    } else {
        ("check", th.c.online)
    };
    node(icon(g, 14.0).foreground(rgba(ink)))
}

/// The card for `call`. Running: header only. Done: header plus the result in a mono block
/// (failures tinted). The result is shown trimmed; the backend already bounds its length.
#[must_use]
pub fn card(call: &ToolCall, width: f32, th: Theme) -> impl View {
    let failed = call.error == Some(true);
    let accent = if failed {
        th.c.danger_text
    } else {
        th.c.text_tertiary
    };
    let header = HStack::new(10.0)
        .push(icon(glyph(&call.name), 15.0).foreground(rgba(accent)))
        .push(
            text(title(&call.name))
                .font_size(th.t.body - 0.5)
                .medium()
                .foreground(rgba(th.c.text)),
        )
        .push(
            text(call.context.clone())
                .font_size(th.t.meta)
                .mono()
                .foreground(rgba(th.c.text_tertiary))
                .max_lines(1)
                .ellipsis()
                .max_size(width - 220.0, 20.0),
        )
        .push(spacer())
        .push(status(call, th))
        .align_items(CrossAlign::Center)
        .width(width - 28.0);

    let mut column = VStack::new(10.0).push(header);
    let result = call.result.trim();
    if !call.running() && !result.is_empty() {
        let shown: String = result.lines().take(12).collect::<Vec<_>>().join("\n");
        let more = result.lines().count().saturating_sub(12);
        let body = if more > 0 {
            format!(
                "{shown}\n… {more} more line{}",
                if more == 1 { "" } else { "s" }
            )
        } else {
            shown
        };
        column = column.push(
            text(body)
                .font_size(th.t.meta + 0.5)
                .mono()
                .line_height(1.5)
                .foreground(rgba(if failed {
                    th.c.danger_text
                } else {
                    th.c.text_secondary
                }))
                .wrap(true)
                .max_size(width - 56.0, 100_000.0),
        );
    }

    let a11y = format!(
        "{} {}{}",
        title(&call.name),
        call.context,
        match call.error {
            None => " (running)".into(),
            Some(true) => format!(": failed — {result}"),
            Some(false) => format!(": {result}"),
        }
    );
    container(column)
        .width(width)
        .pad(14.0)
        .rounded(th.r.surface)
        .background(rgba(th.c.code))
        .border(
            1.0,
            rgba(if failed {
                th.c.danger_stroke
            } else {
                th.c.hairline
            }),
        )
        .role(SemanticsRoleTag::Group)
        .a11y_label(a11y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_glyphs_read_from_the_tool_name() {
        assert_eq!(title("write_file"), "Write file");
        assert_eq!(title("bash"), "Bash");
        assert_eq!(title(""), "Tool");
        assert_eq!(glyph("bash"), "terminal");
        assert_eq!(glyph("edit_file"), "edit");
        assert_eq!(glyph("web_search"), "globe");
        assert_eq!(glyph("mystery_tool"), "sparkles");
    }
}
