//! The subset of Markdown replies actually use: paragraphs, headings, bullet and numbered lists,
//! block quotes and fenced code. Inline marks (`**bold**`, `` `code` ``) are stripped to plain
//! text, since a text run has one style. Anything else stays a paragraph, so nothing is lost.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Paragraph(String),
    Heading(String),
    /// A list item; `marker` is "•" or "1." and so on.
    Item {
        marker: String,
        text: String,
    },
    Quote(String),
    Code {
        language: String,
        code: String,
    },
}

/// Removes `**`, `__`, and single backticks, keeping the text between them.
#[must_use]
pub fn strip_inline(line: &str) -> String {
    line.replace("**", "").replace("__", "").replace('`', "")
}

fn numbered(line: &str) -> Option<(&str, &str)> {
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    if digits == 0 || digits > 3 {
        return None;
    }
    let rest = &line[digits..];
    let body = rest
        .strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))?;
    Some((&line[..=digits], body))
}

/// Splits `source` into blocks. An unclosed fence (a reply still streaming) runs to the end.
#[must_use]
pub fn parse(source: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut lines = source.lines();

    let flush = |paragraph: &mut Vec<&str>, blocks: &mut Vec<Block>| {
        if !paragraph.is_empty() {
            blocks.push(Block::Paragraph(strip_inline(&paragraph.join(" "))));
            paragraph.clear();
        }
    };

    while let Some(raw) = lines.next() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if let Some(language) = trimmed.strip_prefix("```") {
            flush(&mut paragraph, &mut blocks);
            let mut code = Vec::new();
            for inner in lines.by_ref() {
                if inner.trim_start().starts_with("```") {
                    break;
                }
                code.push(inner);
            }
            blocks.push(Block::Code {
                language: language.trim().to_owned(),
                code: code.join("\n"),
            });
        } else if trimmed.is_empty() {
            flush(&mut paragraph, &mut blocks);
        } else if let Some(heading) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block::Heading(strip_inline(heading)));
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block::Item {
                marker: "•".into(),
                text: strip_inline(item),
            });
        } else if let Some((marker, item)) = numbered(trimmed) {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block::Item {
                marker: marker.to_owned(),
                text: strip_inline(item),
            });
        } else if let Some(quote) = trimmed.strip_prefix("> ").or(trimmed.strip_prefix(">")) {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block::Quote(strip_inline(quote)));
        } else {
            paragraph.push(trimmed);
        }
    }
    flush(&mut paragraph, &mut blocks);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_common_reply_shapes() {
        let blocks = parse(
            "## Plan\nFirst we **read** the `config`,\nthen write it.\n\n- one\n2. two\n> careful\n\
             ```rust\nfn main() {}\n```\nDone.",
        );
        assert_eq!(
            blocks,
            vec![
                Block::Heading("Plan".into()),
                Block::Paragraph("First we read the config, then write it.".into()),
                Block::Item {
                    marker: "•".into(),
                    text: "one".into()
                },
                Block::Item {
                    marker: "2.".into(),
                    text: "two".into()
                },
                Block::Quote("careful".into()),
                Block::Code {
                    language: "rust".into(),
                    code: "fn main() {}".into()
                },
                Block::Paragraph("Done.".into()),
            ]
        );
    }

    #[test]
    fn a_fence_still_streaming_keeps_its_code() {
        assert_eq!(
            parse("Here:\n```\nlet x = 1;"),
            vec![
                Block::Paragraph("Here:".into()),
                Block::Code {
                    language: String::new(),
                    code: "let x = 1;".into()
                }
            ]
        );
    }

    #[test]
    fn plain_text_is_one_paragraph_and_numbers_alone_are_not_lists() {
        assert_eq!(
            parse("2024 was a year"),
            vec![Block::Paragraph("2024 was a year".into())]
        );
        assert_eq!(parse(""), Vec::<Block>::new());
    }
}
