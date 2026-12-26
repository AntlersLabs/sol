//! Markdown formatting commands behind the Notes editor toolbar and keyboard shortcuts.
//!
//! Every command edits the note body's `TextEdit` directly (keeping undo history via
//! `amend_text`) and leaves a sensible selection so the same button or shortcut can toggle the
//! style off again.

use rune::{KeyEvent, TextEdit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatAction {
    Bold,
    Italic,
    Code,
    CodeBlock,
    Heading1,
    Heading2,
    Heading3,
    Bullet,
    Numbered,
    Checklist,
    Quote,
}

impl FormatAction {
    /// Buttons shown in the Notes formatting bar, in display order.
    pub const TOOLBAR: [FormatAction; 11] = [
        FormatAction::Bold,
        FormatAction::Italic,
        FormatAction::Code,
        FormatAction::Heading1,
        FormatAction::Heading2,
        FormatAction::Heading3,
        FormatAction::Quote,
        FormatAction::CodeBlock,
        FormatAction::Bullet,
        FormatAction::Numbered,
        FormatAction::Checklist,
    ];

    /// Element key of the toolbar button.
    pub fn key(self) -> &'static str {
        match self {
            FormatAction::Bold => "fmt-bold",
            FormatAction::Italic => "fmt-italic",
            FormatAction::Code => "fmt-code",
            FormatAction::CodeBlock => "fmt-codeblock",
            FormatAction::Heading1 => "fmt-h1",
            FormatAction::Heading2 => "fmt-h2",
            FormatAction::Heading3 => "fmt-h3",
            FormatAction::Bullet => "fmt-bullet",
            FormatAction::Numbered => "fmt-numbered",
            FormatAction::Checklist => "fmt-checklist",
            FormatAction::Quote => "fmt-quote",
        }
    }

    /// Human name used for buttons, tooltips and announcements.
    pub fn label(self) -> &'static str {
        match self {
            FormatAction::Bold => "Bold",
            FormatAction::Italic => "Italic",
            FormatAction::Code => "Inline code",
            FormatAction::CodeBlock => "Code block",
            FormatAction::Heading1 => "Heading 1",
            FormatAction::Heading2 => "Heading 2",
            FormatAction::Heading3 => "Heading 3",
            FormatAction::Bullet => "Bullet list",
            FormatAction::Numbered => "Numbered list",
            FormatAction::Checklist => "Checklist",
            FormatAction::Quote => "Quote",
        }
    }

    /// Keyboard shortcut as shown in `kbd` chips and read by assistive tech.
    pub fn shortcut(self) -> &'static str {
        match self {
            FormatAction::Bold => "Ctrl+B",
            FormatAction::Italic => "Ctrl+I",
            FormatAction::Code => "Ctrl+E",
            FormatAction::CodeBlock => "Ctrl+Shift+E",
            FormatAction::Heading1 => "Ctrl+Shift+1",
            FormatAction::Heading2 => "Ctrl+Shift+2",
            FormatAction::Heading3 => "Ctrl+Shift+3",
            FormatAction::Bullet => "Ctrl+Shift+8",
            FormatAction::Numbered => "Ctrl+Shift+7",
            FormatAction::Checklist => "Ctrl+Shift+9",
            FormatAction::Quote => "Ctrl+Shift+Q",
        }
    }

    pub fn description(self) -> String {
        format!("{} ({})", self.label(), self.shortcut())
    }
}

/// Matches the Notes editor's formatting shortcuts. Other keys (and AltGr / Alt chords) are
/// left to the text field and the app-level keymap.
pub fn shortcut_action(ev: &KeyEvent) -> Option<FormatAction> {
    if ev.mods.alt {
        return None;
    }
    let shift = ev.mods.shift;
    if !shift {
        if ev.is_command('b') {
            return Some(FormatAction::Bold);
        }
        if ev.is_command('i') {
            return Some(FormatAction::Italic);
        }
        if ev.is_command('e') {
            return Some(FormatAction::Code);
        }
        return None;
    }
    // Shifted digits may arrive as the digit (physical key) or the shifted punctuation
    // (logical key), depending on the layout/host; accept both.
    if ev.is_command('e') {
        return Some(FormatAction::CodeBlock);
    }
    if ev.is_command('q') {
        return Some(FormatAction::Quote);
    }
    if ev.is_command('1') || ev.is_command('!') {
        return Some(FormatAction::Heading1);
    }
    if ev.is_command('2') || ev.is_command('@') {
        return Some(FormatAction::Heading2);
    }
    if ev.is_command('3') || ev.is_command('#') {
        return Some(FormatAction::Heading3);
    }
    if ev.is_command('7') || ev.is_command('&') {
        return Some(FormatAction::Numbered);
    }
    if ev.is_command('8') || ev.is_command('*') {
        return Some(FormatAction::Bullet);
    }
    if ev.is_command('9') || ev.is_command('(') {
        return Some(FormatAction::Checklist);
    }
    None
}

/// Applies a formatting command to the current selection/caret of `edit`.
pub fn apply(edit: &mut TextEdit, action: FormatAction) {
    match action {
        FormatAction::Bold => toggle_inline(edit, "**"),
        FormatAction::Italic => toggle_inline(edit, "*"),
        FormatAction::Code => toggle_inline(edit, "`"),
        FormatAction::CodeBlock => toggle_code_block(edit),
        FormatAction::Heading1 => toggle_block(edit, BlockKind::Heading(1)),
        FormatAction::Heading2 => toggle_block(edit, BlockKind::Heading(2)),
        FormatAction::Heading3 => toggle_block(edit, BlockKind::Heading(3)),
        FormatAction::Bullet => toggle_block(edit, BlockKind::Bullet),
        FormatAction::Numbered => toggle_block(edit, BlockKind::Numbered),
        FormatAction::Checklist => toggle_block(edit, BlockKind::Checklist),
        FormatAction::Quote => toggle_block(edit, BlockKind::Quote),
    }
}

fn set_text_and_selection(edit: &mut TextEdit, text: String, anchor: usize, focus: usize) {
    edit.amend_text(text);
    edit.set_selection(anchor, focus);
}

fn leading_byte(text: &str, byte: u8) -> usize {
    text.as_bytes().iter().take_while(|b| **b == byte).count()
}

fn trailing_byte(text: &str, byte: u8) -> usize {
    text.as_bytes()
        .iter()
        .rev()
        .take_while(|b| **b == byte)
        .count()
}

/// Whether the selection/caret at `start..end` sits directly inside `marker` markers.
/// Italic markers only count when the stars around the range are odd in number, so bold's
/// `**` is never mistaken for an italic wrapper (while `***text***` counts as both).
fn surrounded_by_marker(text: &str, start: usize, end: usize, marker: &str) -> bool {
    let m = marker.len();
    if start < m || text.len() < end + m {
        return false;
    }
    let before = &text[..start];
    let after = &text[end..];
    if marker == "*" {
        trailing_byte(before, b'*') % 2 == 1 && leading_byte(after, b'*') % 2 == 1
    } else {
        before.as_bytes().ends_with(marker.as_bytes())
            && after.as_bytes().starts_with(marker.as_bytes())
    }
}

/// Whether the selected text itself begins and ends with `marker` (so the markers can be
/// removed from inside the selection).
fn selection_wrapped(selected: &str, marker: &str) -> bool {
    let m = marker.len();
    if selected.len() <= 2 * m {
        return false;
    }
    if marker == "*" {
        let lead = leading_byte(selected, b'*');
        let trail = trailing_byte(selected, b'*');
        lead % 2 == 1
            && trail % 2 == 1
            && selected.len() > lead + trail
            && selected[lead..selected.len() - trail]
                .chars()
                .any(|c| c != '*')
    } else {
        selected.as_bytes().starts_with(marker.as_bytes())
            && selected.as_bytes().ends_with(marker.as_bytes())
            && selected[m..selected.len() - m].chars().any(|c| c != '*')
    }
}

fn toggle_inline(edit: &mut TextEdit, marker: &str) {
    let text = edit.text.clone();
    let (start, end) = edit.range();
    let m = marker.len();

    // Empty selection: toggle an empty pair around the caret, or insert one to type inside.
    if start == end {
        if surrounded_by_marker(&text, start, end, marker) {
            let mut new_text = String::with_capacity(text.len() - 2 * m);
            new_text.push_str(&text[..start - m]);
            new_text.push_str(&text[end + m..]);
            let caret = start - m;
            set_text_and_selection(edit, new_text, caret, caret);
        } else {
            let mut new_text = String::with_capacity(text.len() + 2 * m);
            new_text.push_str(&text[..start]);
            new_text.push_str(marker);
            new_text.push_str(marker);
            new_text.push_str(&text[start..]);
            let caret = start + m;
            set_text_and_selection(edit, new_text, caret, caret);
        }
        return;
    }

    // Non-empty selection: toggle off when already wrapped (outside or inside the selection).
    if surrounded_by_marker(&text, start, end, marker) {
        let mut new_text = String::with_capacity(text.len() - 2 * m);
        new_text.push_str(&text[..start - m]);
        new_text.push_str(&text[start..end]);
        new_text.push_str(&text[end + m..]);
        set_text_and_selection(edit, new_text, start - m, end - m);
        return;
    }
    if selection_wrapped(&text[start..end], marker) {
        let mut new_text = String::with_capacity(text.len() - 2 * m);
        new_text.push_str(&text[..start]);
        new_text.push_str(&text[start + m..end - m]);
        new_text.push_str(&text[end..]);
        set_text_and_selection(edit, new_text, start, end - 2 * m);
        return;
    }

    let mut new_text = String::with_capacity(text.len() + 2 * m);
    new_text.push_str(&text[..start]);
    new_text.push_str(marker);
    new_text.push_str(&text[start..end]);
    new_text.push_str(marker);
    new_text.push_str(&text[end..]);
    set_text_and_selection(edit, new_text, start + m, end + m);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockKind {
    Heading(u8),
    Bullet,
    Numbered,
    Checklist,
    Quote,
}

/// Splits a line into `(indent, existing block prefix, content)`.
fn split_block_prefix(line: &str) -> (&str, Option<BlockKind>, &str) {
    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let (indent, rest) = line.split_at(indent_len);

    let hashes = rest.bytes().take_while(|b| *b == b'#').count();
    if (1..=3).contains(&hashes) && rest[hashes..].starts_with(' ') {
        return (
            indent,
            Some(BlockKind::Heading(hashes as u8)),
            &rest[hashes + 1..],
        );
    }
    if let Some(after) = rest.strip_prefix("> ") {
        return (indent, Some(BlockKind::Quote), after);
    }
    if rest.trim_end() == ">" {
        return (indent, Some(BlockKind::Quote), "");
    }
    for marker in ["- ", "* ", "+ "] {
        if let Some(tail) = rest.strip_prefix(marker) {
            let bytes = tail.as_bytes();
            if bytes.len() >= 4
                && bytes[0] == b'['
                && bytes[2] == b']'
                && bytes[3] == b' '
                && matches!(bytes[1], b' ' | b'x' | b'X')
            {
                return (indent, Some(BlockKind::Checklist), &tail[4..]);
            }
            return (indent, Some(BlockKind::Bullet), tail);
        }
    }
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 && rest[digits..].starts_with(". ") {
        return (indent, Some(BlockKind::Numbered), &rest[digits + 2..]);
    }
    (indent, None, rest)
}

fn toggle_block(edit: &mut TextEdit, target: BlockKind) {
    let text = edit.text.clone();
    let (sel_start, sel_end) = edit.range();
    let collapsed = sel_start == sel_end;
    let first = edit.line_of_byte(sel_start);
    let mut last = edit.line_of_byte(sel_end);
    if !collapsed && last > first && edit.line_range(last).start == sel_end {
        last -= 1;
    }
    let ranges: Vec<std::ops::Range<usize>> = (first..=last).map(|i| edit.line_range(i)).collect();
    let lines: Vec<&str> = ranges.iter().map(|r| &text[r.clone()]).collect();
    let all_match = lines.iter().all(|line| {
        let (_, kind, _) = split_block_prefix(line);
        match (kind, target) {
            (Some(BlockKind::Heading(a)), BlockKind::Heading(b)) => a == b,
            (Some(a), b) => a == b,
            _ => false,
        }
    });

    let mut new_lines = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let (indent, _, content) = split_block_prefix(line);
        let prefix = if all_match {
            String::new()
        } else {
            match target {
                BlockKind::Heading(level) => format!("{} ", "#".repeat(level as usize)),
                BlockKind::Bullet => "- ".to_string(),
                BlockKind::Numbered => format!("{}. ", i + 1),
                BlockKind::Checklist => "- [ ] ".to_string(),
                BlockKind::Quote => "> ".to_string(),
            }
        };
        new_lines.push(format!("{indent}{prefix}{content}"));
    }

    let first_start = ranges[0].start;
    let last_end = ranges.last().map(|r| r.end).unwrap_or(first_start);
    let replacement = new_lines.join("\n");
    let mut new_text = String::with_capacity(text.len() + replacement.len());
    new_text.push_str(&text[..first_start]);
    new_text.push_str(&replacement);
    new_text.push_str(&text[last_end..]);
    let inner_end = first_start + replacement.len();
    let (anchor, focus) = if collapsed {
        (inner_end, inner_end)
    } else {
        (first_start, inner_end)
    };
    set_text_and_selection(edit, new_text, anchor, focus);
}

fn toggle_code_block(edit: &mut TextEdit) {
    let text = edit.text.clone();
    let (sel_start, sel_end) = edit.range();
    let collapsed = sel_start == sel_end;
    let first = edit.line_of_byte(sel_start);
    let mut last = edit.line_of_byte(sel_end);
    if !collapsed && last > first && edit.line_range(last).start == sel_end {
        last -= 1;
    }
    let first_range = edit.line_range(first);
    let last_range = edit.line_range(last);

    // Case 1: the selection itself is a complete fenced block (opening and closing fence lines).
    let selected = &text[first_range.start..last_range.end];
    let selected_lines: Vec<&str> = selected.split('\n').collect();
    if selected_lines.len() >= 2
        && selected_lines[0].trim_start().starts_with("```")
        && selected_lines[selected_lines.len() - 1].trim() == "```"
    {
        let inner = selected_lines[1..selected_lines.len() - 1].join("\n");
        let mut new_text = String::with_capacity(text.len());
        new_text.push_str(&text[..first_range.start]);
        new_text.push_str(&inner);
        new_text.push_str(&text[last_range.end..]);
        let end = first_range.start + inner.len();
        set_text_and_selection(edit, new_text, first_range.start, end);
        return;
    }

    // Case 2: the selected lines sit between an opening fence line above and a closing fence
    // line below — remove both fences to toggle the block back to plain text.
    if first > 0 && last < edit.line_of_byte(text.len()) {
        let prev_range = edit.line_range(first - 1);
        let next_range = edit.line_range(last + 1);
        let prev = text[prev_range.clone()].trim_start();
        let next = text[next_range.clone()].trim();
        if prev.starts_with("```") && next == "```" {
            let inner_start = prev_range.end + 1;
            let inner_end = next_range.start.saturating_sub(1);
            if inner_start <= inner_end && inner_end <= text.len() {
                let inner = &text[inner_start..inner_end];
                let mut new_text = String::with_capacity(text.len());
                new_text.push_str(&text[..prev_range.start]);
                new_text.push_str(inner);
                new_text.push_str(&text[next_range.end..]);
                let delta = prev_range.len() + 1;
                let lower = prev_range.start;
                let upper = lower + inner.len();
                let (anchor, focus) = if collapsed {
                    let c = sel_start.saturating_sub(delta).clamp(lower, upper);
                    (c, c)
                } else {
                    let a = sel_start.saturating_sub(delta).clamp(lower, upper);
                    let b = sel_end.saturating_sub(delta).clamp(lower, upper);
                    (a, b)
                };
                set_text_and_selection(edit, new_text, anchor, focus);
                return;
            }
        }
    }

    // Case 3: wrap the selected lines (or the caret's line) in a fenced block.
    let replacement = if selected.is_empty() {
        "```\n\n```".to_string()
    } else {
        format!("```\n{selected}\n```")
    };
    let mut new_text = String::with_capacity(text.len() + replacement.len());
    new_text.push_str(&text[..first_range.start]);
    new_text.push_str(&replacement);
    new_text.push_str(&text[last_range.end..]);
    let inner_start = first_range.start + 4;
    let inner_len = selected.len();
    let (anchor, focus) = if collapsed && inner_len > 0 {
        (inner_start + inner_len, inner_start + inner_len)
    } else {
        (inner_start, inner_start + inner_len)
    };
    set_text_and_selection(edit, new_text, anchor, focus);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Key, Mods};

    fn edit(text: &str, start: usize, end: usize) -> TextEdit {
        let mut e = TextEdit::new(text);
        e.set_selection(start, end);
        e
    }

    fn key(c: char, mods: Mods) -> KeyEvent {
        KeyEvent {
            key: Key::Command(c),
            mods,
        }
    }

    #[test]
    fn bold_and_italic_shortcuts_are_distinct() {
        assert_eq!(
            shortcut_action(&key('b', Mods::CMD)),
            Some(FormatAction::Bold)
        );
        assert_eq!(
            shortcut_action(&key('i', Mods::CMD)),
            Some(FormatAction::Italic)
        );
        assert_eq!(
            shortcut_action(&key('e', Mods::CMD)),
            Some(FormatAction::Code)
        );
        assert_eq!(
            shortcut_action(&key('e', Mods::CMD | Mods::SHIFT)),
            Some(FormatAction::CodeBlock)
        );
        assert_eq!(
            shortcut_action(&key('1', Mods::CMD | Mods::SHIFT)),
            Some(FormatAction::Heading1)
        );
        assert_eq!(
            shortcut_action(&key('!', Mods::CMD | Mods::SHIFT)),
            Some(FormatAction::Heading1)
        );
        assert_eq!(
            shortcut_action(&key('7', Mods::CMD | Mods::SHIFT)),
            Some(FormatAction::Numbered)
        );
        assert_eq!(
            shortcut_action(&key('8', Mods::CMD | Mods::SHIFT)),
            Some(FormatAction::Bullet)
        );
        assert_eq!(
            shortcut_action(&key('9', Mods::CMD | Mods::SHIFT)),
            Some(FormatAction::Checklist)
        );
        assert_eq!(
            shortcut_action(&key('q', Mods::CMD | Mods::SHIFT)),
            Some(FormatAction::Quote)
        );
        // Plain letters and Alt chords are not formatting commands.
        assert_eq!(shortcut_action(&key('b', Mods::SHIFT)), None);
        assert_eq!(shortcut_action(&key('b', Mods::CMD | Mods::ALT)), None);
        assert_eq!(shortcut_action(&key('1', Mods::CMD)), None);
    }

    #[test]
    fn bold_selection_wraps_and_toggles_off() {
        let mut e = edit("hello world", 6, 11);
        apply(&mut e, FormatAction::Bold);
        assert_eq!(e.text, "hello **world**");
        assert_eq!(e.range(), (8, 13));
        apply(&mut e, FormatAction::Bold);
        assert_eq!(e.text, "hello world");
        assert_eq!(e.range(), (6, 11));
    }

    #[test]
    fn inline_without_selection_inserts_and_removes_an_empty_pair() {
        let mut e = edit("hi ", 3, 3);
        apply(&mut e, FormatAction::Bold);
        assert_eq!(e.text, "hi ****");
        assert_eq!(e.range(), (5, 5));
        apply(&mut e, FormatAction::Bold);
        assert_eq!(e.text, "hi ");
        assert_eq!(e.range(), (3, 3));

        let mut e = edit("x", 1, 1);
        apply(&mut e, FormatAction::Italic);
        assert_eq!(e.text, "x**");
        assert_eq!(e.range(), (2, 2));
        apply(&mut e, FormatAction::Italic);
        assert_eq!(e.text, "x");
    }

    #[test]
    fn italic_does_not_confuse_bold_markers() {
        // Selecting the word inside bold adds italic around it -> ***word***.
        let mut e = edit("hello **world**", 8, 13);
        apply(&mut e, FormatAction::Italic);
        assert_eq!(e.text, "hello ***world***");
        apply(&mut e, FormatAction::Italic);
        assert_eq!(e.text, "hello **world**");
        assert_eq!(e.range(), (8, 13));
        apply(&mut e, FormatAction::Bold);
        assert_eq!(e.text, "hello world");
        assert_eq!(e.range(), (6, 11));

        // Selecting the whole bold phrase and pressing Italic wraps it -> ***word***.
        let mut e = edit("hello **world**", 6, 15);
        apply(&mut e, FormatAction::Italic);
        assert_eq!(e.text, "hello ***world***");
        apply(&mut e, FormatAction::Italic);
        assert_eq!(e.text, "hello **world**");
        assert_eq!(e.range(), (6, 15));
    }

    #[test]
    fn inline_code_selection_wraps_and_toggles_off() {
        let mut e = edit("run cargo test", 4, 14);
        apply(&mut e, FormatAction::Code);
        assert_eq!(e.text, "run `cargo test`");
        assert_eq!(e.range(), (5, 15));
        apply(&mut e, FormatAction::Code);
        assert_eq!(e.text, "run cargo test");
        assert_eq!(e.range(), (4, 14));
    }

    #[test]
    fn selection_already_containing_markers_strips_them() {
        let mut e = edit("a **bold** b", 2, 10);
        apply(&mut e, FormatAction::Bold);
        assert_eq!(e.text, "a bold b");
        assert_eq!(e.range(), (2, 6));

        let mut e = edit("a *ital* b", 2, 8);
        apply(&mut e, FormatAction::Italic);
        assert_eq!(e.text, "a ital b");
        assert_eq!(e.range(), (2, 6));
    }

    #[test]
    fn headings_toggle_and_replace_each_other() {
        let mut e = edit("Title", 0, 5);
        apply(&mut e, FormatAction::Heading1);
        assert_eq!(e.text, "# Title");
        assert_eq!(e.range(), (0, 7));
        apply(&mut e, FormatAction::Heading2);
        assert_eq!(e.text, "## Title");
        assert_eq!(e.range(), (0, 8));
        apply(&mut e, FormatAction::Heading2);
        assert_eq!(e.text, "Title");
        assert_eq!(e.range(), (0, 5));

        // Caret on an empty line: insert the prefix and leave the caret after it.
        let mut e = edit("", 0, 0);
        apply(&mut e, FormatAction::Heading3);
        assert_eq!(e.text, "### ");
        assert_eq!(e.range(), (4, 4));
        apply(&mut e, FormatAction::Heading3);
        assert_eq!(e.text, "");
        assert_eq!(e.range(), (0, 0));
    }

    #[test]
    fn bullet_numbered_checklist_and_quote_apply_to_all_selected_lines() {
        let mut e = edit("one\ntwo", 0, 7);
        apply(&mut e, FormatAction::Bullet);
        assert_eq!(e.text, "- one\n- two");
        assert_eq!(e.range(), (0, 11));
        apply(&mut e, FormatAction::Numbered);
        assert_eq!(e.text, "1. one\n2. two");
        apply(&mut e, FormatAction::Checklist);
        assert_eq!(e.text, "- [ ] one\n- [ ] two");
        apply(&mut e, FormatAction::Quote);
        assert_eq!(e.text, "> one\n> two");
        apply(&mut e, FormatAction::Quote);
        assert_eq!(e.text, "one\ntwo");
        assert_eq!(e.range(), (0, 7));
    }

    #[test]
    fn block_commands_preserve_indent_and_other_text() {
        let mut e = edit("before\n  item\nafter", 7, 13);
        apply(&mut e, FormatAction::Heading2);
        assert_eq!(e.text, "before\n  ## item\nafter");
        apply(&mut e, FormatAction::Heading2);
        assert_eq!(e.text, "before\n  item\nafter");
    }

    #[test]
    fn code_block_wraps_and_unwraps_selected_lines() {
        let mut e = edit("let x = 1;", 0, 10);
        apply(&mut e, FormatAction::CodeBlock);
        assert_eq!(e.text, "```\nlet x = 1;\n```");
        assert_eq!(e.range(), (4, 14));
        apply(&mut e, FormatAction::CodeBlock);
        assert_eq!(e.text, "let x = 1;");
        assert_eq!(e.range(), (0, 10));

        // Caret on an empty line inserts fences and places the caret on the blank line.
        let mut e = edit("", 0, 0);
        apply(&mut e, FormatAction::CodeBlock);
        assert_eq!(e.text, "```\n\n```");
        assert_eq!(e.range(), (4, 4));
    }
}
