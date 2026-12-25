//! A card for one tool the agent ran, shown inline in the transcript. While running it shows a
//! pulsing dot; when done it shows a check or a failure mark and the (bounded) result, which the
//! person can expand. Matches the Electron app's tool rows.

use std::cell::RefCell;
use std::collections::HashSet;

use astra::prelude::*;

use crate::api::gateway::ToolCall;
use crate::design::Theme;
use crate::features::chat::anim;
use crate::ui::{node, rgba};

thread_local! {
    /// Tool-call ids whose card is expanded (args + full output). Persists across frames, since
    /// the transcript is rebuilt each frame from state.
    static EXPANDED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

fn is_expanded(id: &str) -> bool {
    EXPANDED.with(|e| e.borrow().contains(id))
}

/// Expand a card by id, for the screenshot harness (and tests).
#[cfg(test)]
pub fn expand_for_screenshot(id: &str) {
    EXPANDED.with(|e| {
        e.borrow_mut().insert(id.to_owned());
    });
}

fn toggle(id: &str) {
    EXPANDED.with(|e| {
        let mut set = e.borrow_mut();
        if !set.remove(id) {
            set.insert(id.to_owned());
        }
    });
}

/// Lines shown before a result is truncated in the collapsed view.
const PEEK_LINES: usize = 12;

/// A mono text block (args or output), tinted for failures.
fn mono_block(body: String, danger: bool, width: f32, th: Theme) -> impl View {
    text(body)
        .font_size(th.t.meta + 0.5)
        .mono()
        .line_height(1.5)
        .foreground(rgba(if danger {
            th.c.danger_text
        } else {
            th.c.text_secondary
        }))
        .wrap(true)
        .max_size(width - 56.0, 100_000.0)
}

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

/// The card for `call`. The header (icon, name, context, status) is always shown and, when there
/// is more to see (args or output), toggles an expanded view: the full arguments and the full
/// result. Collapsed, a finished call shows a short peek of its output; expanding reveals the rest.
/// Running cards show only the header.
#[must_use]
pub fn card(call: &ToolCall, width: f32, th: Theme) -> impl View {
    let failed = call.error == Some(true);
    let accent = if failed {
        th.c.danger_text
    } else {
        th.c.text_tertiary
    };
    let result = call.result.trim();
    let has_args = !call.args.trim().is_empty();
    let overflow_lines = result.lines().count().saturating_sub(PEEK_LINES);
    // There is more to reveal when there are args, or the output is longer than the peek.
    let expandable = !call.running() && (has_args || overflow_lines > 0);
    let expanded = expandable && is_expanded(&call.id);

    let chevron: astra::widgets::ViewNode = if expandable {
        node(
            icon(
                if expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                14.0,
            )
            .foreground(rgba(th.c.text_tertiary)),
        )
    } else {
        node(spacer())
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
                .max_size(width - 240.0, 20.0),
        )
        .push(spacer())
        .push(chevron)
        .push(status(call, th))
        .align_items(CrossAlign::Center)
        .width(width - 28.0);

    // The whole header toggles expansion (when there is anything to expand).
    let header: astra::widgets::ViewNode = if expandable {
        let id = call.id.clone();
        node(
            header
                .role(SemanticsRoleTag::Button)
                .a11y_label(if expanded {
                    "Hide details"
                } else {
                    "Show details"
                })
                .on_click(move || toggle(&id)),
        )
    } else {
        node(header)
    };

    let mut column = VStack::new(10.0).push(header);

    if expanded && has_args {
        column = column
            .push(
                text("Arguments")
                    .font_size(th.t.micro)
                    .medium()
                    .foreground(rgba(th.c.text_quaternary)),
            )
            .push(mono_block(call.args.clone(), false, width, th));
    }

    if !call.running() && !result.is_empty() {
        if expanded && has_args {
            column = column.push(
                text("Output")
                    .font_size(th.t.micro)
                    .medium()
                    .foreground(rgba(th.c.text_quaternary)),
            );
        }
        let body = if expanded {
            result.to_owned()
        } else {
            let shown: String = result
                .lines()
                .take(PEEK_LINES)
                .collect::<Vec<_>>()
                .join("\n");
            if overflow_lines > 0 {
                format!(
                    "{shown}\n… {overflow_lines} more line{} — click to expand",
                    if overflow_lines == 1 { "" } else { "s" }
                )
            } else {
                shown
            }
        };
        column = column.push(mono_block(body, failed, width, th));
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
