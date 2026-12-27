//! A deliberately small Markdown subset for the Notes Preview mode.
//!
//! Supported blocks: `#` / `##` / `###` headings, paragraphs, `-`/`*` bullets,
//! `1.` numbered items, `- [ ]` / `- [x]` checklists, `>` quotes, fenced code blocks and
//! `---` rules. Inline: `**bold**`, `*italic*`, `\`code\``, `[label](url)` links and bare
//! `http(s)://` URLs, including nesting such as `***bold italic***` or bold around inline code.
//! Everything else stays literal text.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineSpan {
    pub start: usize,
    pub end: usize,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineLink {
    pub start: usize,
    pub end: usize,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub spans: Vec<InlineSpan>,
    pub links: Vec<InlineLink>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub depth: u8,
    pub text: Inline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberedItem {
    pub depth: u8,
    pub number: usize,
    pub text: Inline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckItem {
    pub depth: u8,
    pub done: bool,
    pub text: Inline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        text: Inline,
    },
    Paragraph(Inline),
    Bullet(Vec<ListItem>),
    Numbered(Vec<NumberedItem>),
    Checklist(Vec<CheckItem>),
    Quote(Inline),
    Code {
        language: Option<String>,
        code: String,
    },
    Rule,
    /// A GFM pipe table with header cells, body rows and per-column alignment.
    Table {
        headers: Vec<Inline>,
        rows: Vec<Vec<Inline>>,
        aligns: Vec<TableAlign>,
    },
    /// A standalone local attachment image: `![alt](sol-attachment://<id>)`.
    Image {
        alt: String,
        attachment_id: String,
    },
}

/// One pass over an inline string: plain text, a closed backtick code span, a run of
/// emphasis stars with its open/close flags, a markdown [label](url) link, or a bare
/// http(s):// URL.
enum Tok {
    Text(String),
    Code(String),
    Stars {
        n: usize,
        can_open: bool,
        can_close: bool,
    },
    BareUrl(String),
    Link {
        label: String,
        url: String,
    },
    Strike,
}

/// Only web and mail links become clickable; Rune's opener refuses other schemes anyway.
fn is_allowed_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let min = if lower.starts_with("https://") {
        "https://".len()
    } else if lower.starts_with("http://") {
        "http://".len()
    } else if lower.starts_with("mailto:") {
        "mailto:".len()
    } else {
        return false;
    };
    url.len() > min && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Matches [label](url) at byte i (which must be an opening bracket). Returns
/// (next_index, label, url) when brackets are balanced and the URL is allowed.
fn match_markdown_link(src: &str, i: usize) -> Option<(usize, String, String)> {
    let rest = src[i..].strip_prefix('[')?;
    let mut depth = 1usize;
    let mut close = None;
    for (off, ch) in rest.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i + 1 + off);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let after = src.get(close + 1..)?.strip_prefix('(')?;
    let mut pdepth = 1usize;
    let mut end = None;
    for (off, ch) in after.char_indices() {
        match ch {
            '(' => pdepth += 1,
            ')' => {
                pdepth -= 1;
                if pdepth == 0 {
                    end = Some(off);
                    break;
                }
            }
            c if c.is_whitespace() => return None,
            _ => {}
        }
    }
    let end = end?;
    let label = &src[i + 1..close];
    let url = &after[..end];
    if label.is_empty() || !is_allowed_url(url) {
        return None;
    }
    Some((close + 2 + end + 1, label.to_string(), url.to_string()))
}

/// Matches a bare http:// or https:// URL starting at byte i, ending before whitespace,
/// emphasis stars, brackets/quotes or trailing sentence punctuation. Unbalanced closing
/// parentheses are trimmed; balanced ones inside the URL stay.
fn match_bare_url(src: &str, i: usize) -> Option<&str> {
    let rest = &src[i..];
    let bytes = rest.as_bytes();
    let scheme_len = if bytes.len() >= 8 && bytes[..8].eq_ignore_ascii_case(b"https://") {
        8
    } else if bytes.len() >= 7 && bytes[..7].eq_ignore_ascii_case(b"http://") {
        7
    } else {
        return None;
    };
    if i > 0 {
        let prev = src[..i].chars().next_back()?;
        if !(prev.is_whitespace() || matches!(prev, '*' | '_' | '(' | '[' | '{' | '<' | '"' | '\''))
        {
            return None;
        }
    }
    let mut end = src.len();
    for (off, ch) in rest.char_indices() {
        if ch.is_whitespace()
            || ch.is_control()
            || matches!(
                ch,
                '<' | '>' | '"' | '\'' | '`' | '*' | '[' | ']' | '{' | '}'
            )
        {
            end = i + off;
            break;
        }
    }
    loop {
        let url = &src[i..end];
        let Some(last) = url.chars().next_back() else {
            break;
        };
        if matches!(last, '.' | ',' | ';' | ':' | '!' | '?') {
            end -= last.len_utf8();
            continue;
        }
        if last == ')' && url.matches(')').count() > url.matches('(').count() {
            end -= 1;
            continue;
        }
        break;
    }
    let url = &src[i..end];
    if url.len() <= scheme_len || !is_allowed_url(url) {
        return None;
    }
    Some(url)
}

fn tokenize(src: &str, depth: usize) -> Vec<Tok> {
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
        if rest.starts_with("~~") {
            flush(&mut out, &mut text);
            out.push(Tok::Strike);
            i += 2;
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
        if rest.starts_with('[')
            && depth < 4
            && let Some((next, label, url)) = match_markdown_link(src, i)
        {
            flush(&mut out, &mut text);
            out.push(Tok::Link { label, url });
            i = next;
            continue;
        }
        if let Some(url) = match_bare_url(src, i) {
            flush(&mut out, &mut text);
            out.push(Tok::BareUrl(url.to_string()));
            i += url.len();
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

/// Parses inline styles: bold, italic, code, markdown links and bare URLs. Unmatched markers
/// are kept literally.
pub fn parse_inline(src: &str) -> Inline {
    parse_inline_depth(src, 0)
}

fn parse_inline_depth(src: &str, depth: usize) -> Inline {
    let toks = tokenize(src, depth);
    let mut consumed = vec![0usize; toks.len()];
    let mut strike_markers = vec![false; toks.len()];
    let mut strike_pairs: Vec<(usize, usize)> = Vec::new();
    let mut strike_open: Option<usize> = None;
    for (idx, tok) in toks.iter().enumerate() {
        if matches!(tok, Tok::Strike) {
            if let Some(open) = strike_open.take() {
                strike_markers[open] = true;
                strike_markers[idx] = true;
                strike_pairs.push((open, idx));
            } else {
                strike_open = Some(idx);
            }
        }
    }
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
                    strike: false,
                });
            }
            Tok::Stars { n, .. } => {
                let kept = n.saturating_sub(consumed[idx]);
                for _ in 0..kept {
                    out.text.push('*');
                }
            }
            Tok::Strike => {
                if !strike_markers[idx] {
                    out.text.push_str("~~");
                }
            }
            Tok::BareUrl(url) => {
                let start = out.text.len();
                out.text.push_str(url);
                out.links.push(InlineLink {
                    start,
                    end: out.text.len(),
                    url: url.clone(),
                });
            }
            Tok::Link { label, url } => {
                let start = out.text.len();
                if depth < 4 {
                    let inner = parse_inline_depth(label, depth + 1);
                    for sp in inner.spans {
                        out.spans.push(InlineSpan {
                            start: start + sp.start,
                            end: start + sp.end,
                            bold: sp.bold,
                            italic: sp.italic,
                            code: sp.code,
                            strike: sp.strike,
                        });
                    }
                    out.text.push_str(&inner.text);
                } else {
                    out.text.push_str(label);
                }
                let end = out.text.len();
                if end > start {
                    out.links.push(InlineLink {
                        start,
                        end,
                        url: url.clone(),
                    });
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
                strike: false,
            });
        }
    }
    for (open, close) in strike_pairs {
        let start = positions[open].1;
        let end = positions[close].0;
        if end > start {
            out.spans.push(InlineSpan {
                start,
                end,
                bold: false,
                italic: false,
                code: false,
                strike: true,
            });
        }
    }
    out.spans
        .sort_by_key(|s| (s.start, s.end, s.code, s.strike));
    out.links.sort_by_key(|l| (l.start, l.end));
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

fn numbered_text(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_start();
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let text = t[digits..].strip_prefix(". ")?.trim();
    let number = t[..digits].parse::<usize>().unwrap_or(1).max(1);
    Some((number, text))
}

/// Maps leading indentation to a visual nesting depth (roughly two spaces per level).
fn indent_depth(line: &str) -> u8 {
    let mut spaces = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => spaces += 1,
            '\t' => spaces += 4,
            _ => break,
        }
    }
    ((spaces / 2).min(3)) as u8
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

fn attachment_image(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    let rest = t.strip_prefix("![")?;
    let close = rest.find("](")?;
    let alt = rest[..close].trim().to_string();
    let url = rest[close + 2..].strip_suffix(')')?.trim();
    let id = url.strip_prefix("sol-attachment://")?;
    if id.is_empty() || id.chars().any(|c| c.is_whitespace()) {
        return None;
    }
    Some((alt, id.to_string()))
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
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = t[hashes..].strip_prefix(' ')?;
    Some((hashes as u8, rest.trim().trim_end_matches('#').trim()))
}

fn split_table_row(line: &str) -> Vec<String> {
    let mut t = line.trim();
    if let Some(rest) = t.strip_prefix('|') {
        t = rest;
    }
    if let Some(rest) = t.strip_suffix('|') {
        t = rest;
    }
    t.split('|').map(|cell| cell.trim().to_string()).collect()
}

fn parse_table_separator(line: &str) -> Option<Vec<TableAlign>> {
    let cells = split_table_row(line);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in cells {
        let cell = cell.trim();
        if cell.is_empty() || !cell.contains('-') {
            return None;
        }
        let left = cell.starts_with(':');
        let right = cell.ends_with(':');
        let inner = cell.trim_start_matches(':').trim_end_matches(':');
        if inner.is_empty() || !inner.chars().all(|c| c == '-') {
            return None;
        }
        aligns.push(if left && right {
            TableAlign::Center
        } else if right {
            TableAlign::Right
        } else {
            TableAlign::Left
        });
    }
    Some(aligns)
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

        // Fenced code block (backticks or tildes, optional language tag).
        if let Some((fence, fence_rest)) = trimmed
            .strip_prefix("```")
            .map(|rest| ("```", rest))
            .or_else(|| trimmed.strip_prefix("~~~").map(|rest| ("~~~", rest)))
        {
            flush_paragraph(&mut blocks, &mut paragraph);
            let language = fence_rest
                .split_whitespace()
                .next()
                .map(|tag| tag.trim_matches(|c| c == '{' || c == '}' || c == '.'))
                .filter(|tag| !tag.is_empty())
                .map(str::to_ascii_lowercase);
            let mut code: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() {
                if lines[i].trim().starts_with(fence) {
                    i += 1;
                    break;
                }
                code.push(lines[i]);
                i += 1;
            }
            blocks.push(Block::Code {
                language,
                code: code.join("\n"),
            });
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

        // GFM pipe table: header + separator row + body rows.
        if line.contains('|')
            && i + 1 < lines.len()
            && let Some(aligns) = parse_table_separator(lines[i + 1])
        {
            flush_paragraph(&mut blocks, &mut paragraph);
            let header_cells = split_table_row(line);
            let columns = header_cells.len().max(aligns.len());
            let headers: Vec<Inline> = (0..columns)
                .map(|c| parse_inline(header_cells.get(c).map(String::as_str).unwrap_or("")))
                .collect();
            let mut normalized_aligns = aligns;
            normalized_aligns.resize(columns, TableAlign::Left);
            i += 2;
            let mut rows: Vec<Vec<Inline>> = Vec::new();
            while i < lines.len()
                && !lines[i].trim().is_empty()
                && lines[i].contains('|')
                && !lines[i].trim().starts_with("```")
            {
                let cells = split_table_row(lines[i]);
                rows.push(
                    (0..columns)
                        .map(|c| parse_inline(cells.get(c).map(String::as_str).unwrap_or("")))
                        .collect(),
                );
                i += 1;
            }
            blocks.push(Block::Table {
                headers,
                rows,
                aligns: normalized_aligns,
            });
            continue;
        }

        if let Some((alt, attachment_id)) = attachment_image(line) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(Block::Image { alt, attachment_id });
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
            let depth = indent_depth(line);
            if let Some((done, item)) = check_item(text) {
                let entry = CheckItem {
                    depth,
                    done,
                    text: parse_inline(item),
                };
                if let Some(Block::Checklist(items)) = blocks.last_mut() {
                    items.push(entry);
                } else {
                    blocks.push(Block::Checklist(vec![entry]));
                }
            } else {
                let entry = ListItem {
                    depth,
                    text: parse_inline(text),
                };
                if let Some(Block::Bullet(items)) = blocks.last_mut() {
                    items.push(entry);
                } else {
                    blocks.push(Block::Bullet(vec![entry]));
                }
            }
            i += 1;
            continue;
        }

        if let Some((number, text)) = numbered_text(line) {
            flush_paragraph(&mut blocks, &mut paragraph);
            let entry = NumberedItem {
                depth: indent_depth(line),
                number,
                text: parse_inline(text),
            };
            if let Some(Block::Numbered(items)) = blocks.last_mut() {
                items.push(entry);
            } else {
                blocks.push(Block::Numbered(vec![entry]));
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
            "# Title\n\nSome **bold** text\nwraps here.\n\n## Sub\n### Deep\n---\n#### Also a heading\n\n###### Smallest",
        );
        assert_eq!(blocks.len(), 7);
        assert!(matches!(&blocks[0], Block::Heading { level: 1, text } if text.text == "Title"));
        assert!(
            matches!(&blocks[1], Block::Paragraph(t) if t.text == "Some bold text wraps here." && t.spans.len() == 1)
        );
        assert!(matches!(&blocks[2], Block::Heading { level: 2, .. }));
        assert!(matches!(&blocks[3], Block::Heading { level: 3, .. }));
        assert_eq!(blocks[4], Block::Rule);
        assert!(
            matches!(&blocks[5], Block::Heading { level: 4, text } if text.text == "Also a heading")
        );
        assert!(matches!(&blocks[6], Block::Heading { level: 6, text } if text.text == "Smallest"));
    }

    #[test]
    fn blocks_lists_and_mixing_flushes_groups() {
        let blocks =
            parse("- one\n- two\n1. first\n2. second\n- [ ] todo\n- [x] done\n- back to bullet");
        assert_eq!(blocks.len(), 4);
        assert!(matches!(&blocks[0], Block::Bullet(v) if v.len() == 2 && v[1].text.text == "two"));
        assert!(
            matches!(&blocks[1], Block::Numbered(v) if v.len() == 2 && v[0].text.text == "first" && v[1].number == 2)
        );
        match &blocks[2] {
            Block::Checklist(items) => {
                assert_eq!(items.len(), 2);
                assert!(!items[0].done && items[0].text.text == "todo");
                assert!(items[1].done && items[1].text.text == "done");
            }
            other => panic!("expected checklist, got {other:?}"),
        }
        assert!(
            matches!(&blocks[3], Block::Bullet(v) if v.len() == 1 && v[0].text.text == "back to bullet")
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
            Block::Code {
                language: Some("rust".into()),
                code: "fn main() {}\n// **not bold**".into(),
            }
        );
        assert!(matches!(&blocks[2], Block::Paragraph(t) if t.text == "after"));
    }

    #[test]
    fn unterminated_fence_runs_to_end_and_empty_input_is_empty() {
        assert_eq!(parse(""), vec![]);
        assert_eq!(parse("   \n\n"), vec![]);
        assert_eq!(
            parse("```\ncode only"),
            vec![Block::Code {
                language: None,
                code: "code only".into(),
            }]
        );
    }

    #[test]
    fn inline_links_bare_and_markdown_links() {
        // Bare URL inside bold prose: link range and overlapping bold span.
        let v = inline("Apply at **https://signpath.org/apply** now.");
        assert_eq!(v.text, "Apply at https://signpath.org/apply now.");
        assert_eq!(v.links.len(), 1);
        let link = &v.links[0];
        assert_eq!(link.url, "https://signpath.org/apply");
        assert_eq!(&v.text[link.start..link.end], "https://signpath.org/apply");
        assert!(
            v.spans
                .iter()
                .any(|s| s.bold && s.start <= link.start && s.end >= link.end)
        );

        // Markdown links with labels, plus a bare URL in parentheses: trailing punctuation and
        // the wrapper paren are trimmed, balanced parens inside the URL stay.
        let v =
            inline("Read [the docs](https://example.com/docs) and (https://example.org/a_(b)).");
        assert_eq!(v.text, "Read the docs and (https://example.org/a_(b)).");
        assert_eq!(v.links.len(), 2);
        assert_eq!(&v.text[v.links[0].start..v.links[0].end], "the docs");
        assert_eq!(v.links[0].url, "https://example.com/docs");
        assert_eq!(
            &v.text[v.links[1].start..v.links[1].end],
            "https://example.org/a_(b)"
        );
        assert_eq!(v.links[1].url, "https://example.org/a_(b)");

        // Trailing sentence punctuation is not part of a bare URL.
        let v = inline("Go to https://example.com/path, then stop.");
        assert_eq!(v.links.len(), 1);
        assert_eq!(v.links[0].url, "https://example.com/path");
        assert_eq!(
            &v.text[v.links[0].start..v.links[0].end],
            "https://example.com/path"
        );
        assert_eq!(v.text, "Go to https://example.com/path, then stop.");

        // mailto links and emphasis inside a markdown label.
        let v = inline("[**Mail** us](mailto:dev@example.com)");
        assert_eq!(v.text, "Mail us");
        assert_eq!(v.links[0].url, "mailto:dev@example.com");
        assert!(
            v.spans
                .iter()
                .any(|s| s.bold && &v.text[s.start..s.end] == "Mail")
        );

        // Non-web schemes and relative targets stay literal; code spans never become links.
        let v = inline("[file](file:///tmp/x) and [rel](notes/x) and `https://in.code`");
        assert_eq!(v.links.len(), 0);
        assert_eq!(
            v.text,
            "[file](file:///tmp/x) and [rel](notes/x) and https://in.code"
        );
        assert!(v.spans.iter().any(|s| s.code));

        // Links inside blocks (bullets, headings) are found too.
        let blocks = parse(
            "## [Docs](https://example.com/docs)

- see https://example.org",
        );
        match &blocks[0] {
            Block::Heading { text, .. } => {
                assert_eq!(text.links.len(), 1);
                assert_eq!(text.links[0].url, "https://example.com/docs");
            }
            other => panic!("expected heading, got {other:?}"),
        }
        match &blocks[1] {
            Block::Bullet(items) => {
                assert_eq!(items[0].text.links.len(), 1);
                assert_eq!(items[0].text.links[0].url, "https://example.org");
            }
            other => panic!("expected bullet, got {other:?}"),
        }
    }

    #[test]
    fn word_count_splits_on_whitespace() {
        assert_eq!(word_count("  one two\nthree  "), 3);
        assert_eq!(word_count(""), 0);
    }
    #[test]
    fn strikethrough_and_tables_parse() {
        let v = parse_inline("keep ~~old~~ and **bold ~~gone~~**");
        assert_eq!(v.text, "keep old and bold gone");
        assert!(
            v.spans
                .iter()
                .any(|s| s.strike && &v.text[s.start..s.end] == "old")
        );
        let gone = v
            .spans
            .iter()
            .find(|s| s.strike && &v.text[s.start..s.end] == "gone")
            .expect("struck gone");
        assert!(
            v.spans
                .iter()
                .any(|s| s.bold && s.start <= gone.start && s.end >= gone.end)
        );
        assert_eq!(parse_inline("~~open").text, "~~open");
        assert!(parse_inline("~~open").spans.is_empty());

        let blocks = parse(
            "| Name | Count | Note |\n| :--- | ---: | :---: |\n| **Sol** | 12 | `rust` |\n| Rune | 5 | ok |\n\nafter",
        );
        assert_eq!(blocks.len(), 2);
        match &blocks[0] {
            Block::Table {
                headers,
                rows,
                aligns,
            } => {
                assert_eq!(headers.len(), 3);
                assert_eq!(headers[0].text, "Name");
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0][0].text, "Sol");
                assert!(rows[0][0].spans.iter().any(|s| s.bold));
                assert!(rows[0][2].spans.iter().any(|s| s.code));
                assert_eq!(
                    aligns,
                    &vec![TableAlign::Left, TableAlign::Right, TableAlign::Center]
                );
            }
            other => panic!("expected table, got {other:?}"),
        }
        assert!(matches!(&blocks[1], Block::Paragraph(t) if t.text == "after"));
        assert!(matches!(
            &parse("a | b\n--- | ---\n1 | 2")[0],
            Block::Table { .. }
        ));
        assert!(
            parse("a | b\nnot a separator")
                .iter()
                .all(|b| !matches!(b, Block::Table { .. }))
        );
        assert_eq!(
            parse("~~~js\nconst x = 1;\n~~~")[0],
            Block::Code {
                language: Some("js".into()),
                code: "const x = 1;".into()
            }
        );
    }

    #[test]
    fn nested_lists_track_depth_and_numbers() {
        let blocks = parse(
            "- parent\n  - child\n    - grandchild\n- sibling\n  1. first nested\n  2. second nested",
        );
        assert_eq!(blocks.len(), 2);
        match &blocks[0] {
            Block::Bullet(items) => {
                assert_eq!(items.len(), 4);
                assert_eq!(items[0].depth, 0);
                assert_eq!(items[1].depth, 1);
                assert_eq!(items[1].text.text, "child");
                assert_eq!(items[2].depth, 2);
                assert_eq!(items[3].depth, 0);
            }
            other => panic!("expected nested bullets, got {other:?}"),
        }
        match &blocks[1] {
            Block::Numbered(items) => {
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].depth, 1);
                assert_eq!(items[0].number, 1);
                assert_eq!(items[1].number, 2);
                assert_eq!(items[1].text.text, "second nested");
            }
            other => panic!("expected nested numbers, got {other:?}"),
        }
        let checks = parse("- [ ] parent\n  - [x] nested done");
        match &checks[0] {
            Block::Checklist(items) => {
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].depth, 0);
                assert_eq!(items[1].depth, 1);
                assert!(items[1].done);
            }
            other => panic!("expected nested checklist, got {other:?}"),
        }
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;

    #[test]
    fn standalone_attachment_images_parse_as_blocks() {
        let blocks = parse(
            "Intro\n\n![Sunset photo](sol-attachment://11111111-2222-4333-8444-555555555555)\n\nAfter",
        );
        assert_eq!(blocks.len(), 3);
        assert!(matches!(&blocks[1], Block::Image { alt, attachment_id }
            if alt == "Sunset photo" && attachment_id == "11111111-2222-4333-8444-555555555555"));
        assert!(matches!(&blocks[0], Block::Paragraph(p) if p.text == "Intro"));
        // Inline image syntax in a paragraph is left as literal text (only standalone lines are blocks).
        let inline = parse("See ![x](sol-attachment://abc) here");
        assert!(
            matches!(&inline[0], Block::Paragraph(p) if p.text.contains("sol-attachment://abc"))
        );
        // Other image URLs do not become local attachment blocks.
        let remote = parse("![x](https://example.com/x.png)");
        assert!(!matches!(&remote[0], Block::Image { .. }));
    }
}
