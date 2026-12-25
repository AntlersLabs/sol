//! A deliberately small Markdown subset for the Notes Preview mode.
//!
//! Supported blocks: `#` / `##` / `###` headings, paragraphs, `-`/`*` bullets,
//! `1.` numbered items, `- [ ]` / `- [x]` checklists, `>` quotes, fenced code blocks and
//! `---` rules. Inline: `**bold**`, `*italic*` and `\`code\``, including nesting such as
//! `***bold italic***` or bold around inline code. Everything else stays literal text.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineSpan {
    pub start: usize,
    pub end: usize,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub spans: Vec<InlineSpan>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckItem {
    pub done: bool,
    pub text: Inline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading { level: u8, text: Inline },
    Paragraph(Inline),
    Bullet(Vec<Inline>),
    Numbered(Vec<Inline>),
    Checklist(Vec<CheckItem>),
    Quote(Inline),
    Code(String),
    Rule,
}

/// One pass over an inline string: plain text, a closed backtick code span, or a run of
/// emphasis stars with its open/close flags.
enum Tok {
    Text(String),
    Code(String),
    Stars {
        n: usize,
        can_open: bool,
        can_close: bool,
    },
}

fn tokenize(src: &str) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    let flush = |out: &mut Vec<Tok>, text: &mut String| {
        if !text.is_empty() {
            out.push(Tok::Text(std::mem::take(text)));
        }
    };
    while i < src.len() {
        let rest = &src[i..];
        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`')
                && end > 0
            {
                flush(&mut out, &mut text);
                out.push(Tok::Code(after[..end].to_string()));
                i += 1 + end + 1;
                continue;
            }
            text.push('`');
            i += 1;
            continue;
        }
        if rest.starts_with('*') {
            let n = rest.bytes().take_while(|b| *b == b'*').count();
            let before_space = i == 0
                || src[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_whitespace());
            let after_space = src[i + n..]
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace());
            flush(&mut out, &mut text);
            out.push(Tok::Stars {
                n,
                can_open: !after_space,
                can_close: !before_space,
            });
            i += n;
            continue;
        }
        let ch = rest.chars().next().unwrap_or(' ');
        text.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut out, &mut text);
    out
}

struct EmphasisMatch {
    open_tok: usize,
    close_tok: usize,
    bold: bool,
    italic: bool,
}

/// Parses inline `**bold**`, `*italic*` and `\`code\``, including nesting such as
/// `***bold italic***` and bold around inline code. Unmatched markers are kept literally.
pub fn parse_inline(src: &str) -> Inline {
    let toks = tokenize(src);
    let mut consumed = vec![0usize; toks.len()];
    // Open star runs still looking for a closer: (token index, stars remaining).
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut matches: Vec<EmphasisMatch> = Vec::new();

    for (idx, tok) in toks.iter().enumerate() {
        let Tok::Stars {
            n,
            can_open,
            can_close,
        } = tok
        else {
            continue;
        };
        let mut rem = *n;
        if *can_close {
            while rem > 0 {
                let Some(&(open_idx, open_rem)) = stack.last() else {
                    break;
                };
                // Two stars make bold; a single star makes italic. A run of three closes
                // both (e.g. ***bold italic*** or **bold *italic***).
                let take = if rem >= 2 && open_rem >= 2 { 2 } else { 1 };
                matches.push(EmphasisMatch {
                    open_tok: open_idx,
                    close_tok: idx,
                    bold: take == 2,
                    italic: take == 1,
                });
                consumed[open_idx] += take;
                consumed[idx] += take;
                rem -= take;
                stack.pop();
                if open_rem > take {
                    stack.push((open_idx, open_rem - take));
                }
            }
        }
        if rem > 0 && *can_open {
            stack.push((idx, rem));
        }
    }

    let mut out = Inline::default();
    let mut positions = vec![(0usize, 0usize); toks.len()];
    for (idx, tok) in toks.iter().enumerate() {
        let before = out.text.len();
        match tok {
            Tok::Text(s) => out.text.push_str(s),
            Tok::Code(s) => {
                let start = out.text.len();
                out.text.push_str(s);
                out.spans.push(InlineSpan {
                    start,
                    end: out.text.len(),
                    bold: false,
                    italic: false,
                    code: true,
                });
            }
            Tok::Stars { n, .. } => {
                let kept = n.saturating_sub(consumed[idx]);
                for _ in 0..kept {
                    out.text.push('*');
                }
            }
        }
        positions[idx] = (before, out.text.len());
    }
    for m in &matches {
        let start = positions[m.open_tok].1;
        let end = positions[m.close_tok].0;
        if end > start {
            out.spans.push(InlineSpan {
                start,
                end,
                bold: m.bold,
                italic: m.italic,
                code: false,
            });
        }
    }
    out.spans.sort_by_key(|s| (s.start, s.end, s.code));
    out
}

fn is_rule(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3
        && (t.chars().all(|c| c == '-')
            || t.chars().all(|c| c == '*')
            || t.chars().all(|c| c == '_'))
}

fn bullet_text(line: &str) -> Option<&str> {
    let t = line.trim_start();
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(marker) {
            return Some(rest.trim());
        }
    }
    None
}

fn numbered_text(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    t[digits..].strip_prefix(". ").map(str::trim)
}

fn quote_text(line: &str) -> Option<&str> {
    line.trim_start()
        .strip_prefix("> ")
        .map(str::trim)
        .or_else(|| {
            let t = line.trim_start();
            (t == ">").then_some("")
        })
}

fn check_item(text: &str) -> Option<(bool, &str)> {
    let lower = text.get(..3)?.to_ascii_lowercase();
    match lower.as_str() {
        "[ ]" => Some((false, text[3..].trim())),
        "[x]" => Some((true, text[3..].trim())),
        _ => None,
    }
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let t = line.trim_start();
    let hashes = t.chars().take_while(|c| *c == '#').count();
    if !(1..=3).contains(&hashes) {
        return None;
    }
    let rest = t[hashes..].strip_prefix(' ')?;
    Some((hashes as u8, rest.trim().trim_end_matches('#').trim()))
}

/// Parses a document into preview blocks.
pub fn parse(src: &str) -> Vec<Block> {
    let lines: Vec<&str> = src.lines().collect();
    let mut blocks: Vec<Block> = Vec::new();
    let mut i = 0;
    let mut paragraph: Vec<&str> = Vec::new();

    fn flush_paragraph(blocks: &mut Vec<Block>, paragraph: &mut Vec<&str>) {
        if !paragraph.is_empty() {
            let joined = paragraph.join(" ");
            blocks.push(Block::Paragraph(parse_inline(&joined)));
            paragraph.clear();
        }
    }

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        // Fenced code block.
        if let Some(fence_rest) = trimmed.strip_prefix("```") {
            flush_paragraph(&mut blocks, &mut paragraph);
            let mut code: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() {
                if lines[i].trim().starts_with("```") {
                    i += 1;
                    break;
                }
                code.push(lines[i]);
                i += 1;
            }
            let _ = fence_rest; // language tag is accepted and ignored
            blocks.push(Block::Code(code.join("\n")));
            continue;
        }

        if trimmed.is_empty() {
            flush_paragraph(&mut blocks, &mut paragraph);
            i += 1;
            continue;
        }

        if is_rule(line) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(Block::Rule);
            i += 1;
            continue;
        }

        if let Some((level, text)) = heading(line) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(Block::Heading {
                level,
                text: parse_inline(text),
            });
            i += 1;
            continue;
        }

        if let Some(text) = bullet_text(line) {
            flush_paragraph(&mut blocks, &mut paragraph);
            if let Some((done, item)) = check_item(text) {
                let entry = CheckItem {
                    done,
                    text: parse_inline(item),
                };
                if let Some(Block::Checklist(items)) = blocks.last_mut() {
                    items.push(entry);
                } else {
                    blocks.push(Block::Checklist(vec![entry]));
                }
            } else if let Some(Block::Bullet(items)) = blocks.last_mut() {
                items.push(parse_inline(text));
            } else {
                blocks.push(Block::Bullet(vec![parse_inline(text)]));
            }
            i += 1;
            continue;
        }

        if let Some(text) = numbered_text(line) {
            flush_paragraph(&mut blocks, &mut paragraph);
            if let Some(Block::Numbered(items)) = blocks.last_mut() {
                items.push(parse_inline(text));
            } else {
                blocks.push(Block::Numbered(vec![parse_inline(text)]));
            }
            i += 1;
            continue;
        }

        if let Some(first) = quote_text(line) {
            flush_paragraph(&mut blocks, &mut paragraph);
            let mut parts = vec![first.to_string()];
            i += 1;
            while i < lines.len() {
                if let Some(more) = quote_text(lines[i]) {
                    parts.push(more.to_string());
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block::Quote(parse_inline(&parts.join(" "))));
            continue;
        }

        paragraph.push(trimmed);
        i += 1;
    }
    flush_paragraph(&mut blocks, &mut paragraph);
    blocks
}

/// Total words in the document (for the "N words" metadata line).
pub fn word_count(src: &str) -> usize {
    src.split_whitespace().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inline(s: &str) -> Inline {
        parse_inline(s)
    }

    #[test]
    fn inline_bold_and_code_spans_have_valid_byte_ranges() {
        let v = inline("A **bold** and `code` end");
        assert_eq!(v.text, "A bold and code end");
        assert_eq!(v.spans.len(), 2);
        let bold = &v.spans[0];
        assert!(bold.bold && !bold.italic && !bold.code);
        assert_eq!(&v.text[bold.start..bold.end], "bold");
        let code = &v.spans[1];
        assert!(code.code && !code.italic && !code.bold);
        assert_eq!(&v.text[code.start..code.end], "code");
    }

    #[test]
    fn inline_handles_unicode_and_unmatched_markers() {
        let v = inline("héllo **wörld** and `oops and **open");
        assert_eq!(v.text, "héllo wörld and `oops and **open");
        assert_eq!(v.spans.len(), 1);
        assert_eq!(&v.text[v.spans[0].start..v.spans[0].end], "wörld");
        assert!(
            v.text.is_char_boundary(v.spans[0].start) && v.text.is_char_boundary(v.spans[0].end)
        );
        let literal = inline("2 ** 3 = 8");
        assert_eq!(literal.text, "2 ** 3 = 8");
        assert!(literal.spans.is_empty());
        assert_eq!(inline("**a** **b**").spans.len(), 2);
    }

    #[test]
    fn inline_italic_and_nested_markers() {
        let v = inline("an *italic* word");
        assert_eq!(v.text, "an italic word");
        assert_eq!(v.spans.len(), 1);
        assert!(v.spans[0].italic && !v.spans[0].bold);
        assert_eq!(&v.text[v.spans[0].start..v.spans[0].end], "italic");

        // Bold + italic via triple stars (what the toolbar produces when both are applied).
        let v = inline("hello ***brave*** world");
        assert_eq!(v.text, "hello brave world");
        assert!(
            v.spans
                .iter()
                .any(|s| s.bold && &v.text[s.start..s.end] == "brave")
        );
        assert!(
            v.spans
                .iter()
                .any(|s| s.italic && &v.text[s.start..s.end] == "brave")
        );

        // Italic nested inside bold: **bold *and italic***.
        let v = inline("**bold *and italic***");
        assert_eq!(v.text, "bold and italic");
        let bold = v.spans.iter().find(|s| s.bold && !s.italic).unwrap();
        assert_eq!(&v.text[bold.start..bold.end], "bold and italic");
        let ital = v.spans.iter().find(|s| s.italic && !s.bold).unwrap();
        assert_eq!(&v.text[ital.start..ital.end], "and italic");

        // Bold around inline code; the renderer merges the overlapping styles.
        let v = inline("**use `cargo run` now**");
        assert_eq!(v.text, "use cargo run now");
        let code = v.spans.iter().find(|s| s.code).unwrap();
        assert_eq!((code.start, code.end), (4, 13));
        assert!(
            v.spans
                .iter()
                .any(|s| s.bold && s.start <= code.start && s.end >= code.end)
        );
    }

    #[test]
    fn blocks_headings_paragraphs_and_rule() {
        let blocks = parse(
            "# Title\n\nSome **bold** text\nwraps here.\n\n## Sub\n### Deep\n---\n#### Not a heading",
        );
        assert_eq!(blocks.len(), 6);
        assert!(matches!(&blocks[0], Block::Heading { level: 1, text } if text.text == "Title"));
        assert!(
            matches!(&blocks[1], Block::Paragraph(t) if t.text == "Some bold text wraps here." && t.spans.len() == 1)
        );
        assert!(matches!(&blocks[2], Block::Heading { level: 2, .. }));
        assert!(matches!(&blocks[3], Block::Heading { level: 3, .. }));
        assert_eq!(blocks[4], Block::Rule);
        assert!(matches!(&blocks[5], Block::Paragraph(t) if t.text == "#### Not a heading"));
    }

    #[test]
    fn blocks_lists_and_mixing_flushes_groups() {
        let blocks =
            parse("- one\n- two\n1. first\n2. second\n- [ ] todo\n- [x] done\n- back to bullet");
        assert_eq!(blocks.len(), 4);
        assert!(matches!(&blocks[0], Block::Bullet(v) if v.len() == 2 && v[1].text == "two"));
        assert!(matches!(&blocks[1], Block::Numbered(v) if v.len() == 2 && v[0].text == "first"));
        match &blocks[2] {
            Block::Checklist(items) => {
                assert_eq!(items.len(), 2);
                assert!(!items[0].done && items[0].text.text == "todo");
                assert!(items[1].done && items[1].text.text == "done");
            }
            other => panic!("expected checklist, got {other:?}"),
        }
        assert!(
            matches!(&blocks[3], Block::Bullet(v) if v.len() == 1 && v[0].text == "back to bullet")
        );
    }

    #[test]
    fn blocks_quote_and_code_fence() {
        let blocks = parse(
            "> first line\n> second `part`\n\n```rust\nfn main() {}\n// **not bold**\n```\nafter",
        );
        assert_eq!(blocks.len(), 3);
        match &blocks[0] {
            Block::Quote(q) => {
                assert_eq!(q.text, "first line second part");
                assert_eq!(q.spans.len(), 1);
            }
            other => panic!("expected quote, got {other:?}"),
        }
        assert_eq!(
            blocks[1],
            Block::Code("fn main() {}\n// **not bold**".into())
        );
        assert!(matches!(&blocks[2], Block::Paragraph(t) if t.text == "after"));
    }

    #[test]
    fn unterminated_fence_runs_to_end_and_empty_input_is_empty() {
        assert_eq!(parse(""), vec![]);
        assert_eq!(parse("   \n\n"), vec![]);
        assert_eq!(
            parse("```\ncode only"),
            vec![Block::Code("code only".into())]
        );
    }

    #[test]
    fn word_count_splits_on_whitespace() {
        assert_eq!(word_count("  one two\nthree  "), 3);
        assert_eq!(word_count(""), 0);
    }
}
