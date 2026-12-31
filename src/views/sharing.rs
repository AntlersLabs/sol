//! Sharing dialog, sidebar "Shared with me" list and live presence UI.

use rune::tok::TextStyle;
use rune::{
    Align, Color, Cursor, El, Side, Span, TextHighlight, Tx, col, el, row, text, text_input,
};

use crate::app::State;
use crate::icons::{Icon, icon};
use crate::sharing::{CollabSession, CollabStatus, ShareKind};
use crate::sync::{CollabPresence, ShareRecord, normalize_permission, permission_label};
use crate::theme::*;
use crate::widgets::{
    button, divider, ghost_button, icon_button, modal_backdrop, modal_card, section_label,
};

const CURSOR_FLAG: TextStyle = TextStyle::new(11.0, 600.0);

fn initial_of(name: &str, email: &str) -> String {
    name.trim()
        .chars()
        .next()
        .or_else(|| email.trim().chars().next())
        .unwrap_or('?')
        .to_uppercase()
        .to_string()
}

/// Stable, flat collaborator colour derived from the account id (never a glow).
pub fn user_color(user_id: i64, p: &Palette) -> Color {
    let colors: [u32; 6] = if p.dark {
        [0x4a78db, 0x2d8f63, 0xb6731b, 0x755dce, 0xc05283, 0x228393]
    } else {
        [0x3566cf, 0x267f57, 0xa56312, 0x6750bf, 0xb04273, 0x1a7687]
    };
    Color::srgb(colors[(user_id.unsigned_abs() as usize) % colors.len()])
}

fn initial_avatar(initial: String, fill: Color, size: f32, ink: Color) -> El {
    el().size(size, size)
        .center()
        .radius(size / 2.0)
        .fill(fill)
        .child(
            text(initial)
                .font(if size >= 28.0 { LABEL } else { CAPTION })
                .color(ink),
        )
}

fn collapse_whitespace(input: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim_end().to_string()
}

fn clean_markup(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|ch| {
            if matches!(
                ch,
                '*' | '_' | '`' | '#' | '>' | '[' | ']' | '(' | ')' | '~'
            ) {
                ' '
            } else {
                ch
            }
        })
        .collect();
    collapse_whitespace(&cleaned)
}

fn head_chars(input: &str, max_chars: usize) -> (String, bool) {
    let mut out = String::new();
    for (count, ch) in input.chars().enumerate() {
        if count >= max_chars {
            return (out, true);
        }
        out.push(ch);
    }
    (out, false)
}

fn tail_chars(input: &str, max_chars: usize) -> (String, bool) {
    let mut chars: Vec<char> = input.chars().collect();
    if chars.len() <= max_chars {
        return (chars.into_iter().collect(), false);
    }
    let start = chars.len() - max_chars;
    let out: String = chars.drain(start..).collect();
    (out, true)
}

fn normalized_words(input: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        } else {
            pending_space = true;
        }
    }
    out
}

fn floor_boundary(text: &str, mut index: usize) -> usize {
    index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// Character-safe normalized selection range `(start, end)` for a collaborator's cursor.
fn selection_range(text: &str, presence: &CollabPresence) -> (usize, usize) {
    let cursor = floor_boundary(text, presence.cursor.unwrap_or(0).max(0) as usize);
    let other = floor_boundary(
        text,
        presence
            .selection_end
            .unwrap_or(presence.cursor.unwrap_or(0))
            .max(0) as usize,
    );
    (cursor.min(other), cursor.max(other))
}

/// Human-friendly phrase describing what a collaborator is doing.
pub fn presence_action(presence: &CollabPresence) -> &'static str {
    match (presence.typing, presence.field.as_deref()) {
        (true, Some("title")) => "Typing in the title",
        (true, Some("body")) => "Typing in the body",
        (true, _) => "Typing",
        (false, Some("title")) => "Editing the title",
        (false, Some("body")) => "Editing the body",
        (false, _) => "Viewing",
    }
}

/// A short quoted context around the collaborator's selection or cursor.
pub fn presence_context(presence: &CollabPresence, title: &str, body: &str) -> Option<String> {
    let field = presence.field.as_deref()?;
    let content = match field {
        "title" => title,
        "body" => body,
        _ => return None,
    };
    if content.is_empty() {
        return None;
    }
    let (start, end) = selection_range(content, presence);
    if end > start {
        let selected = collapse_whitespace(&content[start..end]);
        if !selected.is_empty() {
            let (preview, cut) = head_chars(&selected, 30);
            return Some(format!("“{preview}{}”", if cut { "…" } else { "" }));
        }
    }
    let before_raw = collapse_whitespace(&content[..start]);
    let after_raw = collapse_whitespace(&content[start..]);
    let (before, before_cut) = tail_chars(&before_raw, 18);
    let (after, after_cut) = head_chars(&after_raw, 24);
    let mut combined = String::new();
    if before_cut && !before.is_empty() {
        combined.push('…');
    }
    combined.push_str(before.trim());
    if !before.is_empty() && !after.is_empty() {
        combined.push(' ');
    }
    combined.push_str(after.trim());
    if after_cut && !after.is_empty() {
        combined.push('…');
    }
    let combined = collapse_whitespace(&combined);
    if combined.is_empty() {
        None
    } else {
        let (preview, cut) = head_chars(&combined, 44);
        Some(format!("“{preview}{}”", if cut { "…" } else { "" }))
    }
}

/// Paint-only selection backgrounds for text fields (title/body).
pub fn input_presence_spans(
    session: Option<&CollabSession>,
    field: &str,
    text: &str,
    p: &Palette,
) -> Vec<Span> {
    let Some(session) = session else {
        return Vec::new();
    };
    let mut spans = Vec::new();
    for presence in &session.presence {
        if presence.field.as_deref() != Some(field) {
            continue;
        }
        let (start, end) = selection_range(text, presence);
        if end <= start {
            continue;
        }
        let color = user_color(presence.user_id, p);
        spans.push(Span::new(start, end).bg(color.alpha(0.26), 1.0));
    }
    spans
}

/// Colored remote caret bars for text fields (title/body), placed at the collaborator's focus.
pub fn input_presence_carets(
    session: Option<&CollabSession>,
    field: &str,
    text: &str,
    p: &Palette,
) -> Vec<TextHighlight> {
    let Some(session) = session else {
        return Vec::new();
    };
    let mut carets = Vec::new();
    for presence in &session.presence {
        if presence.field.as_deref() != Some(field) {
            continue;
        }
        let at = floor_boundary(text, presence.cursor.unwrap_or(0).max(0) as usize);
        let color = user_color(presence.user_id, p);
        carets.push(
            TextHighlight::caret(at, color)
                .caret_width(2.5)
                .key(format!(
                    "remote-caret-{field}-{}-{}",
                    presence.user_id, presence.device_id
                )),
        );
    }
    carets
}

fn locate_caret_in_rendered(body: &str, offset: usize, rendered: &str) -> Option<usize> {
    if rendered.is_empty() {
        return None;
    }
    if offset == 0 {
        return Some(0);
    }
    let before = clean_markup(&body[..offset]);
    let after = clean_markup(&body[offset..]);
    let after_words: Vec<&str> = after
        .split_whitespace()
        .filter(|word| word.chars().filter(|c| c.is_alphanumeric()).count() >= 2)
        .collect();
    let before_words: Vec<&str> = before
        .split_whitespace()
        .filter(|word| word.chars().filter(|c| c.is_alphanumeric()).count() >= 2)
        .collect();
    if let (Some(prev), Some(next)) = (before_words.last(), after_words.first()) {
        let pair = format!("{prev} {next}");
        if let Some(pos) = rendered.find(&pair) {
            return Some(pos + prev.len() + 1);
        }
    }
    if let Some(next) = after_words.first()
        && let Some(pos) = rendered.find(next)
    {
        return Some(pos);
    }
    if let Some(prev) = before_words.last()
        && let Some(pos) = rendered.rfind(prev)
    {
        return Some(pos + prev.len());
    }
    if after.trim().is_empty() {
        return Some(rendered.len());
    }
    None
}

/// Paint-only selection backgrounds and remote caret bars for rendered Preview text.
pub fn inline_body_highlights(
    session: Option<&CollabSession>,
    body: &str,
    rendered_text: &str,
    p: &Palette,
) -> Vec<TextHighlight> {
    let Some(session) = session else {
        return Vec::new();
    };
    if rendered_text.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for presence in &session.presence {
        if presence.field.as_deref() != Some("body") {
            continue;
        }
        let color = user_color(presence.user_id, p);
        let (start, end) = selection_range(body, presence);
        if end > start {
            let raw = collapse_whitespace(&body[start..end]);
            let cleaned = clean_markup(&raw);
            let mut matched: Option<std::ops::Range<usize>> = None;
            for candidate in [raw.as_str(), cleaned.as_str()] {
                if !candidate.is_empty()
                    && let Some(pos) = rendered_text.find(candidate)
                {
                    matched = Some(pos..pos + candidate.len());
                    break;
                }
            }
            if matched.is_none()
                && let Some(word) = cleaned
                    .split_whitespace()
                    .filter(|word| word.chars().filter(|c| c.is_alphanumeric()).count() >= 3)
                    .max_by_key(|word| word.len())
                && let Some(pos) = rendered_text.find(word)
            {
                matched = Some(pos..pos + word.len());
            }
            if let Some(range) = matched {
                out.push(TextHighlight::new(range.clone(), color.alpha(0.24)).pad(2.0));
                out.push(TextHighlight::caret(range.end, color).caret_width(2.2));
            }
        } else if let Some(pos) = locate_caret_in_rendered(body, start, rendered_text) {
            out.push(TextHighlight::caret(pos, color).caret_width(2.5));
        }
    }
    out
}

fn cursor_flag(presence: &CollabPresence, color: Color, key: String, _p: &Palette) -> El {
    let name = if presence.name.trim().is_empty() {
        presence.email.clone()
    } else {
        presence.name.trim().to_string()
    };
    row()
        .key(key)
        .h(19.0)
        .px(7.0)
        .center_y()
        .radius(6.0)
        .fill(color)
        .child(text(name).font(CURSOR_FLAG).color(Color::WHITE))
}

/// Small colored name flags for the field currently being edited (above the title/body field).
pub fn field_cursor_flags(session: Option<&CollabSession>, field: &str, p: &Palette) -> Option<El> {
    let session = session?;
    let presences: Vec<&CollabPresence> = session
        .presence
        .iter()
        .filter(|presence| presence.field.as_deref() == Some(field))
        .collect();
    if presences.is_empty() {
        return None;
    }
    let mut flags = row()
        .key(format!("field-flags-{field}"))
        .w_full()
        .gap(5.0)
        .flex_wrap();
    for presence in presences {
        flags = flags.child(cursor_flag(
            presence,
            user_color(presence.user_id, p),
            format!(
                "field-flag-{field}-{}-{}",
                presence.user_id, presence.device_id
            ),
            p,
        ));
    }
    Some(flags)
}

/// A marker attached to the Preview block a collaborator is editing.
#[derive(Clone, Debug)]
pub struct BlockMarker {
    pub key: String,
    pub color: Color,
    pub name: String,
}

fn presence_candidates(body: &str, presence: &CollabPresence) -> Vec<(String, f32)> {
    let (start, end) = selection_range(body, presence);
    let mut out = Vec::new();
    if end > start {
        let raw = collapse_whitespace(&body[start..end]);
        for candidate in [raw.clone(), clean_markup(&raw)] {
            let normalized = normalized_words(&candidate);
            if normalized.chars().count() >= 2 {
                out.push((normalized, 1000.0));
            }
        }
        return out;
    }
    // Cursor context: words around the caret, plus the longer surrounding phrase.
    let before_start = floor_boundary(body, start.saturating_sub(48));
    let (after_raw, _) = head_chars(&body[start..], 52);
    let after_end = start + after_raw.len();
    let before = &body[before_start..start];
    let after = &body[start..after_end.min(body.len())];
    let window = clean_markup(&format!("{before} {after}"));
    let window_norm = normalized_words(&window);
    if window_norm.chars().count() >= 2 {
        out.push((window_norm, 350.0));
    }
    let before_clean = clean_markup(before);
    let after_clean = clean_markup(after);
    let before_words: Vec<&str> = before_clean
        .split_whitespace()
        .filter(|word| word.chars().filter(|c| c.is_alphanumeric()).count() >= 2)
        .collect();
    let after_words: Vec<&str> = after_clean
        .split_whitespace()
        .filter(|word| word.chars().filter(|c| c.is_alphanumeric()).count() >= 2)
        .collect();
    if let (Some(prev), Some(next)) = (before_words.last(), after_words.first()) {
        let pair = normalized_words(&format!("{prev} {next}"));
        if pair.chars().count() >= 3 {
            out.push((pair, 90.0));
        }
    }
    for (index, word) in before_words.iter().rev().take(3).enumerate() {
        let normalized = normalized_words(word);
        if normalized.chars().count() >= 2 {
            out.push((normalized, 36.0 - index as f32 * 6.0));
        }
    }
    for (index, word) in after_words.iter().take(3).enumerate() {
        let normalized = normalized_words(word);
        if normalized.chars().count() >= 2 {
            out.push((normalized, 34.0 - index as f32 * 6.0));
        }
    }
    out
}

/// Maps each body collaborator to the rendered Preview block that best matches their cursor /
/// selection, so their coloured name flag sits on the exact paragraph or list item they are on.
pub fn body_block_markers(
    session: Option<&CollabSession>,
    blocks: &[String],
    body: &str,
    p: &Palette,
) -> Vec<Vec<BlockMarker>> {
    let mut markers: Vec<Vec<BlockMarker>> = vec![Vec::new(); blocks.len()];
    let Some(session) = session else {
        return markers;
    };
    if blocks.is_empty() {
        return markers;
    }
    let block_norms: Vec<String> = blocks.iter().map(|block| normalized_words(block)).collect();
    for presence in &session.presence {
        if presence.field.as_deref() != Some("body") {
            continue;
        }
        let candidates = presence_candidates(body, presence);
        if candidates.is_empty() {
            continue;
        }
        let mut best: Option<(usize, f32)> = None;
        for (index, block_norm) in block_norms.iter().enumerate() {
            if block_norm.is_empty() {
                continue;
            }
            let mut score = 0.0f32;
            for (candidate, weight) in &candidates {
                if candidate.chars().count() >= 2 && block_norm.contains(candidate.as_str()) {
                    score += *weight + candidate.chars().count() as f32 * 2.0;
                }
            }
            if score > 0.0 && best.is_none_or(|(_, best_score)| score > best_score) {
                best = Some((index, score));
            }
        }
        let Some((index, _)) = best else {
            continue;
        };
        let name = if presence.name.trim().is_empty() {
            presence.email.clone()
        } else {
            presence.name.trim().to_string()
        };
        markers[index].push(BlockMarker {
            key: format!("preview-cursor-{}-{}", presence.user_id, presence.device_id),
            color: user_color(presence.user_id, p),
            name,
        });
    }
    markers
}

/// Compact live status + overlapping collaborator avatars shown in the page header.
pub fn presence_cluster(_s: &State, p: &Palette, session: Option<&CollabSession>) -> El {
    let status = session
        .map(|session| session.status)
        .unwrap_or(CollabStatus::Connecting);
    let others: Vec<&CollabPresence> = session
        .map(|session| session.presence.iter().collect())
        .unwrap_or_default();
    let (dot_color, status_text, label) = match status {
        CollabStatus::Live => {
            let label = if others.is_empty() {
                "Live — only you here. Show who's here".to_string()
            } else {
                format!(
                    "Live — {} other {}. Show who's here",
                    others.len(),
                    if others.len() == 1 {
                        "person"
                    } else {
                        "people"
                    }
                )
            };
            (p.success, Some("Live"), label)
        }
        CollabStatus::Connecting => (
            p.text_tertiary,
            Some("Connecting…"),
            "Connecting to live updates".to_string(),
        ),
        CollabStatus::Reconnecting => (
            p.accent,
            Some("Reconnecting…"),
            "Reconnecting live updates".to_string(),
        ),
        CollabStatus::Ended => (
            p.danger,
            Some("Offline"),
            "Live updates are offline".to_string(),
        ),
    };
    let mut cluster = row()
        .key("presence-cluster")
        .role("button")
        .label(label)
        .help("Who's here")
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(9.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .hover_fill(p.panel_hover)
        .press_fill(p.panel_press)
        .on_press(|s: &mut State| s.toggle_people_popover())
        .child(el().size(7.0, 7.0).radius(3.5).fill(dot_color));
    if let Some(status_text) = status_text {
        cluster = cluster.child(text(status_text).font(CAPTION).color(p.text_secondary));
    }
    if status == CollabStatus::Live && !others.is_empty() {
        for (index, presence) in others.iter().take(3).enumerate() {
            let color = user_color(presence.user_id, p);
            let initial = initial_of(&presence.name, &presence.email);
            let mut avatar =
                initial_avatar(initial, color, 22.0, Color::WHITE).border(2.0, p.panel);
            if index > 0 {
                avatar = avatar.ml(-7.0);
            }
            cluster = cluster.child(avatar);
        }
        if others.len() > 3 {
            cluster = cluster.child(
                text(format!("+{}", others.len() - 3))
                    .font(CAPTION)
                    .color(p.text_secondary),
            );
        }
    }
    cluster
}

/// Invisible press catcher behind the "Who's here" popover.
pub fn people_backdrop(p: &Palette) -> El {
    let _ = p;
    el().key("people-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.001))
        .on_press(|s: &mut State| s.shared.people_open = false)
}

/// Anchored popover listing everyone on the page with what they are working on.
pub fn people_overlay(s: &State, p: &Palette) -> El {
    let Some(session) = s.active_collab_session() else {
        return el();
    };
    let (title, body) = s.active_collab_texts().unwrap_or_default();
    let mut presences: Vec<&CollabPresence> = session.presence.iter().collect();
    presences.sort_by(|a, b| {
        b.typing
            .cmp(&a.typing)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let mut card = col()
        .key("people-popover")
        .role("dialog")
        .label("Who's here")
        .w(312.0)
        .padding(14.0)
        .gap(10.0)
        .radius(14.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(18.0, 44.0, p.shadow)
        .anchored_fit("presence-cluster", Side::Bottom, Align::End, 8.0)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(text("Who's here").font(H3).color(p.text))
                .child(
                    icon_button(
                        "people-close",
                        "Close who's here",
                        Icon::Close,
                        26.0,
                        13.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.shared.people_open = false),
                ),
        );

    if session.status != CollabStatus::Live {
        let (dot, message) = match session.status {
            CollabStatus::Connecting => (p.text_tertiary, "Connecting…".to_string()),
            CollabStatus::Reconnecting => (
                p.accent,
                session
                    .error
                    .clone()
                    .unwrap_or_else(|| "Reconnecting…".to_string()),
            ),
            CollabStatus::Ended => (p.danger, "Live updates are offline".to_string()),
            CollabStatus::Live => (p.success, "Live".to_string()),
        };
        card = card.child(
            row()
                .key("people-status")
                .w_full()
                .gap(7.0)
                .center_y()
                .child(el().size(6.0, 6.0).radius(3.0).fill(dot))
                .child(
                    text(message)
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .grow(1.0)
                        .wrap(),
                ),
        );
    }

    if presences.is_empty() {
        card = card.child(
            col()
                .key("people-empty")
                .w_full()
                .gap(3.0)
                .py(4.0)
                .child(
                    text("Only you here right now")
                        .font(LABEL)
                        .color(p.text_secondary),
                )
                .child(
                    text("Anyone with access shows up here when they open this page.")
                        .font(CAPTION)
                        .color(p.text_tertiary)
                        .wrap(),
                ),
        );
        return card;
    }

    let mut list = col()
        .key("people-list")
        .w_full()
        .gap(11.0)
        .max_h(340.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    for presence in presences {
        let color = user_color(presence.user_id, p);
        let initial = initial_of(&presence.name, &presence.email);
        let name = if presence.name.trim().is_empty() {
            presence.email.clone()
        } else {
            presence.name.trim().to_string()
        };
        let action = presence_action(presence);
        let detail = match presence_context(presence, &title, &body) {
            Some(context) => format!("{action} — {context}"),
            None => action.to_string(),
        };
        list = list.child(
            row()
                .key(format!(
                    "people-row-{}-{}",
                    presence.user_id, presence.device_id
                ))
                .w_full()
                .gap(10.0)
                .center_y()
                .child(initial_avatar(initial, color, 28.0, Color::WHITE))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(1.0)
                        .child(text(name).font(LABEL).color(p.text).truncate())
                        .child(
                            text(detail)
                                .font(CAPTION)
                                .color(if presence.typing {
                                    p.text_secondary
                                } else {
                                    p.text_tertiary
                                })
                                .wrap(),
                        ),
                ),
        );
    }
    card.child(list)
}
// ----- Share dialog ------------------------------------------------------------------------

fn share_row(share: &ShareRecord, busy: bool, permission_busy: bool, p: &Palette) -> El {
    let share_id = share.id;
    let event_share = share.kind == "event";
    let alarm_share = share.kind == "alarm" || share.kind == "alarm_group";
    let fixed_share = event_share || alarm_share;
    let pending = share.pending();
    let display_name = share.name.clone().filter(|name| !name.trim().is_empty());
    let initial = initial_of(display_name.as_deref().unwrap_or(""), &share.email);
    let primary = display_name.clone().unwrap_or_else(|| share.email.clone());
    let action_label = if pending {
        format!("Cancel invitation for {}", share.email)
    } else {
        format!("Revoke access for {}", share.email)
    };
    let status_text = if pending {
        "Invitation pending"
    } else {
        "Has access"
    };
    let status_color = if pending { p.accent } else { p.success };
    let details = row()
        .gap(6.0)
        .center_y()
        .child(
            text(share.email.clone())
                .font(CAPTION)
                .color(p.text_tertiary)
                .truncate(),
        )
        .child(el().size(3.0, 3.0).radius(1.5).fill(p.text_tertiary))
        .child(el().size(5.0, 5.0).radius(2.5).fill(status_color))
        .child(
            text(status_text)
                .font(CAPTION)
                .color(p.text_secondary)
                .truncate(),
        );
    let mut remove = icon_button(
        format!("share-remove-{share_id}"),
        action_label,
        Icon::Close,
        26.0,
        13.0,
        p.text_secondary,
        p,
    )
    .on_press(move |s: &mut State| s.remove_share(share_id));
    if busy {
        remove = remove.opacity(0.45);
    }
    let perm_label = if event_share {
        "View only".to_string()
    } else if alarm_share {
        "Collaborative".to_string()
    } else {
        permission_label(&share.permission).to_string()
    };
    let mut permission = el()
        .key(format!("share-permission-{share_id}"))
        .h(24.0)
        .px(8.0)
        .center_y()
        .radius(6.0)
        .fill(p.canvas)
        .border(1.0, p.border);
    if fixed_share {
        permission = permission.role("text").label(format!(
            "Permission for {}: {}",
            share.email,
            perm_label.to_lowercase()
        ));
    } else {
        permission = permission
            .role("button")
            .label(format!(
                "Permission for {}: {}. Click to change.",
                share.email, perm_label
            ))
            .focusable(true)
            .focus_on_press()
            .press_on_return()
            .cursor(Cursor::Pointer)
            .hover_fill(p.panel_hover)
            .press_fill(p.panel_press)
            .motion(rune::tok::motion::SNAPPY)
            .on_press(move |s: &mut State| s.cycle_share_permission(share_id));
    }
    permission = permission.child(text(perm_label).font(CAPTION).color(p.text_secondary));
    if busy || permission_busy {
        permission = permission.opacity(0.5);
    }
    row()
        .key(format!("share-row-{share_id}"))
        .w_full()
        .gap(10.0)
        .center_y()
        .px(10.0)
        .py(8.0)
        .radius(10.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(initial_avatar(initial, p.accent_soft, 28.0, p.accent))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(text(primary).font(LABEL).color(p.text).truncate())
                .child(details),
        )
        .child(permission)
        .child(remove)
}

fn suggestion_row(user: &crate::sync::DirectoryUser, p: &Palette) -> El {
    let user_value = user.clone();
    let name = if user.name.trim().is_empty() {
        user.email.clone()
    } else {
        user.name.trim().to_string()
    };
    let color = user_color(user.id, p);
    let initial = initial_of(&user.name, &user.email);
    row()
        .key(format!("share-suggestion-{}", user.id))
        .role("button")
        .label(format!("Invite {name} ({})", user.email))
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(38.0)
        .px(8.0)
        .gap(9.0)
        .center_y()
        .radius(8.0)
        .hover_fill(p.panel_hover)
        .press_fill(p.panel_press)
        .motion(rune::tok::motion::SNAPPY)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.select_share_suggestion(user_value.clone(), tx)
        })
        .child(initial_avatar(initial, color, 24.0, Color::WHITE))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(0.0)
                .child(text(name).font(LABEL).color(p.text).truncate())
                .child(
                    text(user.email.clone())
                        .font(CAPTION)
                        .color(p.text_tertiary)
                        .truncate(),
                ),
        )
        .child(text("Invite").font(CAPTION).color(p.accent))
}

fn selected_recipient_row(user: &crate::sync::DirectoryUser, p: &Palette) -> El {
    let name = if user.name.trim().is_empty() {
        user.email.clone()
    } else {
        user.name.trim().to_string()
    };
    let color = user_color(user.id, p);
    let initial = initial_of(&user.name, &user.email);
    row()
        .key("share-selected")
        .w_full()
        .gap(10.0)
        .center_y()
        .px(10.0)
        .py(8.0)
        .radius(10.0)
        .fill(p.panel)
        .border(1.0, p.border_strong)
        .child(initial_avatar(initial, color, 28.0, Color::WHITE))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(1.0)
                .child(text(name).font(LABEL).color(p.text).truncate())
                .child(
                    text(user.email.clone())
                        .font(CAPTION)
                        .color(p.text_tertiary)
                        .truncate(),
                ),
        )
        .child(
            icon_button(
                "share-clear-selection",
                "Choose someone else",
                Icon::Close,
                26.0,
                13.0,
                p.text_secondary,
                p,
            )
            .on_press(|s: &mut State, tx: &mut Tx| s.clear_share_selection(tx)),
        )
}

fn permission_picker(selected: &str, p: &Palette) -> El {
    let current = normalize_permission(selected);
    let option = |key: &'static str, value: &'static str, label: &'static str, p: &Palette| -> El {
        let active = current == value;
        el().key(format!("share-perm-{key}"))
            .role("button")
            .label(label)
            .focus_selected(active)
            .a11y_selected(active)
            .focusable(true)
            .focus_on_press()
            .press_on_return()
            .cursor(Cursor::Pointer)
            .h(26.0)
            .px(8.0)
            .center_y()
            .radius(6.0)
            .fill(if active {
                p.accent_soft
            } else {
                Color::TRANSPARENT
            })
            .border(
                1.0,
                if active {
                    p.accent.alpha(0.55)
                } else {
                    p.border
                },
            )
            .hover_fill(if active { p.accent_soft } else { p.subtle })
            .press_fill(p.panel_press)
            .motion(rune::tok::motion::SNAPPY)
            .on_press(move |s: &mut State| s.select_share_permission(value))
            .child(
                text(label)
                    .font(CAPTION)
                    .color(if active { p.text } else { p.text_secondary }),
            )
    };
    row()
        .key("share-permission-picker")
        .w_full()
        .gap(5.0)
        .center_y()
        .child(
            text("Invited people can")
                .font(CAPTION)
                .color(p.text_tertiary),
        )
        .child(el().grow(1.0))
        .child(option("read", crate::sync::PERMISSION_READ, "View only", p))
        .child(option("edit", crate::sync::PERMISSION_EDIT, "Can edit", p))
        .child(option(
            "delete",
            crate::sync::PERMISSION_DELETE,
            "Can edit & delete",
            p,
        ))
}

pub fn dialog_overlay(s: &State, p: &Palette) -> El {
    let Some(dialog) = &s.shared.dialog else {
        return el();
    };
    let busy = dialog.submitting || dialog.removing.is_some();
    let (heading, description, target_icon, target_kind) = match dialog.kind {
        ShareKind::Page => (
            "Share page",
            "Invite people on Sol to view or edit this page. Only people you give delete access can delete it.",
            Icon::Note,
            "Page",
        ),
        ShareKind::Group => (
            "Share group",
            "Invite people on Sol to view or edit every page in this group, including pages added later. Only people you give delete access can delete its pages.",
            Icon::Folder,
            "Group",
        ),
        ShareKind::Event => (
            "Share event",
            "Invite people on Sol to see this event on their calendar. Shared calendar events are view only for now.",
            Icon::Calendar,
            "Event",
        ),
        ShareKind::Todo => (
            "Share to-do",
            "Invite people on Sol to view or edit this to-do. Changes and reminders stay in sync for everyone.",
            Icon::Checklist,
            "To-do",
        ),
        ShareKind::TodoGroup => (
            "Share to-do group",
            "Invite people on Sol to view or edit every to-do in this group, including to-dos added later.",
            Icon::Folder,
            "To-do group",
        ),
        ShareKind::Alarm => (
            "Share alarm",
            "Invite people on Sol to this alarm. It rings on their devices too, and anyone with access can dismiss or edit it.",
            Icon::Bell,
            "Alarm",
        ),
        ShareKind::AlarmGroup => (
            "Share alarm group",
            "Invite people on Sol to this alarm group. Shared alarms ring on everyone's devices, and anyone with access can add alarms.",
            Icon::Folder,
            "Alarm group",
        ),
    };
    let count_label = match dialog.kind {
        ShareKind::Page | ShareKind::Event | ShareKind::Todo | ShareKind::Alarm => String::new(),
        ShareKind::Group => {
            let pages = s.store.notes_in_group(Some(dialog.local_id)).len();
            format!(" · {pages} {}", if pages == 1 { "page" } else { "pages" })
        }
        ShareKind::TodoGroup => {
            let todos = s
                .store
                .todos
                .iter()
                .filter(|todo| todo.group_id == Some(dialog.local_id))
                .count();
            format!(" · {todos} {}", if todos == 1 { "to-do" } else { "to-dos" })
        }
        ShareKind::AlarmGroup => {
            let alarms = s
                .store
                .alarms
                .iter()
                .filter(|alarm| alarm.group_id == Some(dialog.local_id))
                .count();
            format!(
                " · {alarms} {}",
                if alarms == 1 { "alarm" } else { "alarms" }
            )
        }
    };
    let return_focus = match dialog.kind {
        ShareKind::Page => "note-share".to_string(),
        ShareKind::Group => format!("group-share-{}", dialog.local_id),
        ShareKind::Event => "calendar-new-event".to_string(),
        ShareKind::Todo => format!("todo-share-{}", dialog.local_id),
        ShareKind::TodoGroup => format!("todo-group-share-{}", dialog.local_id),
        ShareKind::Alarm => format!("alarm-share-{}", dialog.local_id),
        ShareKind::AlarmGroup => format!("alarm-group-share-{}", dialog.local_id),
    };

    let search_field = text_input(&dialog.query, BODY_MD)
        .key("share-email")
        .label("Search people")
        .placeholder("Search by name or email", p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .single_line()
        .align_y(Align::Center)
        .w_full()
        .h(38.0)
        .px(11.0)
        .radius(8.0)
        .fill(p.panel)
        .border(1.0, p.border_strong)
        .focus_border(p.accent)
        .on_edit_opt(|s: &mut State| s.shared.dialog.as_mut().map(|d| &mut d.query))
        .on_input_change(|s: &mut State, _tx: &mut Tx| s.people_query_changed())
        .on_submit(|s: &mut State, tx: &mut Tx| {
            s.submit_share();
            if s.shared.dialog.as_ref().is_some_and(|d| d.error.is_some()) {
                tx.focus("share-email", false);
            } else {
                tx.focus("share-submit", false);
            }
        });
    let mut submit = button(
        "share-submit",
        if dialog.submitting {
            "Sending…"
        } else {
            "Send invite"
        },
        Some(Icon::Share),
        true,
        p,
    )
    .h(38.0)
    .on_press(|s: &mut State| s.submit_share());
    if busy {
        submit = submit.opacity(0.6);
    }
    let form = row()
        .key("share-form")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(el().grow(1.0).shrink().min_w(0.0).child(search_field))
        .child(submit);

    let mut body = col()
        .key("share-dialog-body")
        .w_full()
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .px(11.0)
                .py(9.0)
                .radius(11.0)
                .fill(p.panel)
                .border(1.0, p.border)
                .child(
                    el().size(32.0, 32.0)
                        .center()
                        .radius(9.0)
                        .fill(p.accent_soft)
                        .child(icon(target_icon, 17.0, p.accent)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            text(format!("{target_kind}{count_label}"))
                                .font(CAPTION)
                                .color(p.text_tertiary),
                        )
                        .child(
                            text(dialog.title.clone())
                                .font(BODY_STRONG)
                                .color(p.text)
                                .truncate(),
                        ),
                ),
        )
        .child(
            text(description)
                .key("share-description")
                .font(BODY_MD)
                .color(p.text_secondary)
                .wrap(),
        );
    let group_note = match dialog.kind {
        ShareKind::Page => s
            .store
            .note(dialog.local_id)
            .and_then(|note| note.group_id)
            .filter(|gid| s.group_is_shared(*gid))
            .and_then(|gid| s.store.page_group(gid))
            .map(|group| (group.name.clone(), "page")),
        ShareKind::Todo => s
            .store
            .todo(dialog.local_id)
            .and_then(|todo| todo.group_id)
            .filter(|gid| s.todo_group_is_shared(*gid))
            .and_then(|gid| s.store.group(crate::model::GroupKind::Todos, gid))
            .map(|group| (group.name.clone(), "to-do")),
        ShareKind::Alarm => s
            .store
            .alarm(dialog.local_id)
            .and_then(|alarm| alarm.group_id)
            .filter(|gid| s.alarm_group_is_shared(*gid))
            .and_then(|gid| s.store.group(crate::model::GroupKind::Alarms, gid))
            .map(|group| (group.name.clone(), "alarm")),
        _ => None,
    };
    if let Some((group_name, noun)) = group_note {
        body = body.child(
            col()
                .key("share-group-note")
                .w_full()
                .gap(2.0)
                .px(10.0)
                .py(8.0)
                .radius(9.0)
                .fill(p.panel)
                .border(1.0, p.border)
                .child(
                    text(format!("Also shared with the “{group_name}” group"))
                        .font(LABEL)
                        .color(p.text),
                )
                .child(
                    text(format!("Everyone in that group can open this {noun}. Manage group access from the group's Share button."))
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .wrap(),
                ),
        );
    }
    body = body.child(form);
    if dialog.kind == ShareKind::Event {
        body = body.child(
            row()
                .key("share-permission-event")
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    text("Invited people can")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                )
                .child(el().grow(1.0))
                .child(
                    row()
                        .h(24.0)
                        .px(8.0)
                        .center_y()
                        .radius(6.0)
                        .fill(p.canvas)
                        .border(1.0, p.border)
                        .child(text("View only").font(CAPTION).color(p.text_secondary)),
                ),
        );
    } else if dialog.kind.is_alarm() {
        body = body.child(
            row()
                .key("share-permission-alarm")
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    text("Invited people can ring, snooze, dismiss and edit")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                )
                .child(el().grow(1.0))
                .child(
                    row()
                        .h(24.0)
                        .px(8.0)
                        .center_y()
                        .radius(6.0)
                        .fill(p.canvas)
                        .border(1.0, p.border)
                        .child(text("Collaborative").font(CAPTION).color(p.text_secondary)),
                ),
        );
    } else {
        body = body.child(permission_picker(&dialog.permission, p));
    }

    let query_text = dialog.query.text.trim().to_string();
    if let Some(user) = &dialog.selected_user {
        body = body.child(selected_recipient_row(user, p));
    } else if !query_text.is_empty() {
        let mut suggestions = col().key("share-suggestions").w_full().gap(2.0);
        if dialog.searching && dialog.suggestions.is_empty() {
            suggestions = suggestions.child(
                text("Searching people…")
                    .key("share-search-loading")
                    .font(CAPTION)
                    .color(p.text_tertiary)
                    .px(4.0)
                    .py(4.0),
            );
        } else if let Some(error) = &dialog.search_error {
            suggestions = suggestions.child(
                text(error.clone())
                    .key("share-search-error")
                    .font(CAPTION)
                    .color(p.danger)
                    .px(4.0)
                    .py(4.0),
            );
        } else if dialog.suggestions.is_empty() {
            suggestions = suggestions.child(
                text(format!("No people on Sol match “{}”.", query_text))
                    .key("share-no-results")
                    .font(CAPTION)
                    .color(p.text_tertiary)
                    .px(4.0)
                    .py(4.0),
            );
        } else {
            for user in &dialog.suggestions {
                suggestions = suggestions.child(suggestion_row(user, p));
            }
        }
        body = body.child(suggestions);
    }

    if let Some(error) = &dialog.error {
        body = body.child(
            text(error.clone())
                .key("share-error")
                .role("alert")
                .font(CAPTION)
                .color(p.danger)
                .wrap(),
        );
    } else if let Some(notice) = &dialog.notice {
        body = body.child(
            text(notice.clone())
                .key("share-notice")
                .role("status")
                .font(CAPTION)
                .color(p.success)
                .wrap(),
        );
    }

    let mut people = col().key("share-people").w_full().gap(8.0).child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(section_label("Invitations & access", p))
            .child(
                text(dialog.shares.len().to_string())
                    .key("share-count")
                    .font(CAPTION)
                    .color(p.text_tertiary),
            ),
    );

    if dialog.loading && !dialog.loaded {
        people = people.child(
            text("Loading people…")
                .key("share-loading")
                .font(CAPTION)
                .color(p.text_tertiary),
        );
    } else if dialog.shares.is_empty() {
        people = people.child(
            col()
                .key("share-empty")
                .w_full()
                .gap(2.0)
                .child(
                    text("No one has access yet.")
                        .font(LABEL)
                        .color(p.text_secondary),
                )
                .child(
                    text("Search for someone on Sol above to send an invitation.")
                        .font(CAPTION)
                        .color(p.text_tertiary)
                        .wrap(),
                ),
        );
    } else {
        for share in &dialog.shares {
            people = people.child(share_row(
                share,
                busy,
                dialog.permission_pending == Some(share.id),
                p,
            ));
        }
    }
    if dialog.error.is_some() && !dialog.loaded && !dialog.loading && !busy {
        people = people.child(
            row().w_full().justify_end().child(
                ghost_button("share-retry", "Try again", None, p.accent, p)
                    .on_press(|s: &mut State| s.retry_share_dialog()),
            ),
        );
    }
    body = body.child(divider(p)).child(people);

    let footer = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .justify_between()
        .child(
            text("Only people with Sol accounts can be invited. You can revoke access anytime.")
                .font(CAPTION)
                .color(p.text_tertiary)
                .wrap()
                .max_w(280.0),
        )
        .child(
            button("share-done", "Done", None, false, p)
                .on_press(|s: &mut State| s.close_share_dialog()),
        );
    body = body.child(footer);

    let dialog_el = col()
        .key("share-dialog")
        .role("dialog")
        .label(heading)
        .labelled_by("share-heading")
        .w(480.0)
        .padding(22.0)
        .gap(14.0)
        .radius(18.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| s.close_share_dialog())
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_share_dialog();
            tx.instant();
        })
        .focus_return(return_focus)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    text(heading)
                        .key("share-heading")
                        .role("heading")
                        .level(2)
                        .font(TITLE_LG)
                        .color(p.text),
                )
                .child(
                    icon_button(
                        "share-close",
                        "Close sharing",
                        Icon::Close,
                        32.0,
                        17.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.close_share_dialog()),
                ),
        )
        .child(body);

    modal_backdrop("share-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_share_dialog();
            tx.instant();
        })
        .on_press(|s: &mut State| s.close_share_dialog())
        .child(modal_card(dialog_el))
}
// ----- Shared-with-me sidebar --------------------------------------------------------------

pub fn has_shared_items(s: &State) -> bool {
    !s.shared.workspace.invitations.is_empty()
        || !s.shared.workspace.with_me.groups.is_empty()
        || !s.shared.workspace.with_me.pages.is_empty()
        || !s.shared.workspace.with_me.events.is_empty()
        || !s.shared.workspace.with_me.todo_groups.is_empty()
        || !s.shared.workspace.with_me.todos.is_empty()
        || !s.shared.workspace.with_me.alarm_groups.is_empty()
        || !s.shared.workspace.with_me.alarms.is_empty()
}

fn invitation_row(s: &State, invitation: &crate::sync::InvitationRecord, p: &Palette) -> El {
    let id = invitation.id;
    let owner_label = if invitation.owner_name.trim().is_empty() {
        invitation.owner_email.clone()
    } else {
        invitation.owner_name.trim().to_string()
    };
    let title = if invitation.title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        invitation.title.trim().to_string()
    };
    let color = user_color(invitation.owner_user_id, p);
    let initial = initial_of(&invitation.owner_name, &invitation.owner_email);
    let count = invitation.page_count.max(0);
    let plural = |one: &str, many: &str| -> String {
        format!("{count} {}", if count == 1 { one } else { many })
    };
    let (kind_label, permission_part) = match invitation.kind.as_str() {
        "group" => (
            format!("Group · {}", plural("page", "pages")),
            permission_label(&invitation.permission).to_string(),
        ),
        "todo_group" => (
            format!("To-do group · {}", plural("to-do", "to-dos")),
            permission_label(&invitation.permission).to_string(),
        ),
        "alarm_group" => (
            format!("Alarm group · {}", plural("alarm", "alarms")),
            "Collaborative".to_string(),
        ),
        "event" => ("Event".to_string(), "View only".to_string()),
        "todo" => (
            "To-do".to_string(),
            permission_label(&invitation.permission).to_string(),
        ),
        "alarm" => ("Alarm".to_string(), "Collaborative".to_string()),
        _ => (
            "Page".to_string(),
            permission_label(&invitation.permission).to_string(),
        ),
    };
    let pending = s.shared.invitation_pending;
    let busy = pending.is_some();
    let accepting = pending == Some((id, true));
    let declining = pending == Some((id, false));
    let mut accept = button(
        format!("invitation-accept-{id}"),
        if accepting { "Accepting…" } else { "Accept" },
        if accepting { None } else { Some(Icon::Check) },
        true,
        p,
    )
    .h(26.0)
    .px(9.0)
    .on_press(move |s: &mut State| s.respond_invitation(id, true));
    if busy {
        accept = accept.opacity(if accepting { 0.7 } else { 0.42 });
    }
    let mut decline = button(
        format!("invitation-decline-{id}"),
        if declining { "Declining…" } else { "Decline" },
        None,
        false,
        p,
    )
    .h(26.0)
    .px(9.0)
    .on_press(move |s: &mut State| s.respond_invitation(id, false));
    if busy {
        decline = decline.opacity(if declining { 0.7 } else { 0.42 });
    }
    col()
        .key(format!("invitation-{id}"))
        .role("group")
        .label(format!("{title} — invitation from {owner_label}"))
        .w_full()
        .gap(7.0)
        .px(9.0)
        .py(8.0)
        .radius(10.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(initial_avatar(initial, color, 26.0, Color::WHITE))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(1.0)
                        .child(text(title).font(LABEL).color(p.text).truncate())
                        .child(
                            text(format!("{owner_label} · {kind_label} · {permission_part}"))
                                .font(CAPTION)
                                .color(p.text_tertiary)
                                .truncate(),
                        ),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .justify_end()
                .child(decline)
                .child(accept),
        )
}

fn invitations_block(s: &State, p: &Palette) -> Option<El> {
    let invitations = &s.shared.workspace.invitations;
    if invitations.is_empty() {
        return None;
    }
    let mut block = col().key("invitations").w_full().gap(6.0).pt(12.0).child(
        row()
            .w_full()
            .px(3.0)
            .center_y()
            .justify_between()
            .child(section_label("Invitations", p))
            .child(
                text(invitations.len().to_string())
                    .key("invitation-count")
                    .font(CAPTION)
                    .color(p.text_tertiary),
            ),
    );
    for invitation in invitations {
        block = block.child(invitation_row(s, invitation, p));
    }
    Some(block)
}

fn shared_page_row(s: &State, page: &crate::sync::SharedPage, p: &Palette, grouped: bool) -> El {
    let owner = page.owner_user_id;
    let page_id = page.page_id.clone();
    let selected = s.section == crate::app::Section::Notes
        && s.selected_shared
            .as_ref()
            .is_some_and(|key| key.owner_user_id == owner && key.page_id == page.page_id);
    let title = if page.title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        page.title.trim().to_string()
    };
    let owner_label = if page.owner_name.trim().is_empty() {
        page.owner_email.clone()
    } else {
        page.owner_name.clone()
    };
    let mut item = row()
        .key(format!("shared-page-{}-{}", owner, page_id))
        .role("button")
        .label(format!("{title} — shared by {owner_label}"))
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(30.0)
        .pl(if grouped { 24.0 } else { 9.0 })
        .pr(9.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if selected {
            p.selected
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected { p.selected } else { p.subtle })
        .press_fill(p.panel_press)
        .on_press(move |s: &mut State, tx: &mut Tx| s.select_shared_page(owner, &page_id, tx));
    if grouped {
        item = item.child(icon(
            Icon::Note,
            14.5,
            if selected { p.text } else { p.text_tertiary },
        ));
    } else {
        let color = user_color(owner, p);
        item = item.child(initial_avatar(
            initial_of(&page.owner_name, &page.owner_email),
            color,
            18.0,
            Color::WHITE,
        ));
    }
    item.child(
        text(title)
            .font(if selected { SIDEBAR_SELECTED } else { SIDEBAR })
            .color(if selected { p.text } else { p.text_secondary })
            .grow(1.0)
            .truncate(),
    )
}

pub fn shared_sidebar(s: &State, p: &Palette) -> El {
    let mut block = col().key("shared-with-me").w_full().gap(1.0);
    if let Some(invitations) = invitations_block(s, p) {
        block = block.child(invitations);
    }
    let has_shared = !s.shared.workspace.with_me.groups.is_empty()
        || !s.shared.workspace.with_me.pages.is_empty()
        || !s.shared.workspace.with_me.events.is_empty()
        || !s.shared.workspace.with_me.todo_groups.is_empty()
        || !s.shared.workspace.with_me.todos.is_empty()
        || !s.shared.workspace.with_me.alarm_groups.is_empty()
        || !s.shared.workspace.with_me.alarms.is_empty();
    if !has_shared {
        return block;
    }
    let shared_count = s.shared.workspace.with_me.pages.len()
        + s.shared.workspace.with_me.events.len()
        + s.shared.workspace.with_me.todos.len()
        + s.shared.workspace.with_me.alarms.len();
    let mut shared = col().key("shared-pages").w_full().gap(1.0).pt(12.0).child(
        row()
            .w_full()
            .px(3.0)
            .pb(4.0)
            .center_y()
            .justify_between()
            .child(section_label("Shared with me", p))
            .child(
                text(shared_count.to_string())
                    .font(CAPTION)
                    .color(p.text_tertiary),
            ),
    );

    // Groups shared with the account: every page in the group is listed automatically.
    let mut groups: Vec<_> = s.shared.workspace.with_me.groups.iter().collect();
    groups.sort_by(|a, b| {
        (a.owner_name.as_str(), a.name.as_str(), a.group_id.as_str()).cmp(&(
            b.owner_name.as_str(),
            b.name.as_str(),
            b.group_id.as_str(),
        ))
    });
    for group in groups {
        let owner = group.owner_user_id;
        let group_id = group.group_id.clone();
        let collapsed = s.shared_group_collapsed(owner, &group_id);
        let mut pages: Vec<_> = s
            .shared
            .workspace
            .with_me
            .pages
            .iter()
            .filter(|page| {
                page.owner_user_id == owner
                    && page.shared_via_group
                    && page.group_id.as_deref() == Some(group_id.as_str())
            })
            .collect();
        pages.sort_by(|a, b| {
            (a.order, a.title.as_str(), a.page_id.as_str()).cmp(&(
                b.order,
                b.title.as_str(),
                b.page_id.as_str(),
            ))
        });
        let owner_label = if group.owner_name.trim().is_empty() {
            group.owner_email.clone()
        } else {
            group.owner_name.clone()
        };
        let group_id_toggle = group_id.clone();
        let header = row()
            .key(format!("shared-group-row-{}-{}", owner, group_id))
            .role("group")
            .label(format!(
                "Shared group {} — shared by {}",
                group.name, owner_label
            ))
            .w_full()
            .min_h(34.0)
            .pl(3.0)
            .pr(6.0)
            .gap(4.0)
            .center_y()
            .child(
                icon_button(
                    format!("shared-group-toggle-{}-{}", owner, group_id),
                    if collapsed {
                        format!("Expand shared group {}", group.name)
                    } else {
                        format!("Collapse shared group {}", group.name)
                    },
                    if collapsed {
                        Icon::ChevronRight
                    } else {
                        Icon::ChevronDown
                    },
                    24.0,
                    13.0,
                    p.text_secondary,
                    p,
                )
                .on_press(move |s: &mut State| s.toggle_shared_group(owner, &group_id_toggle)),
            )
            .child(icon(Icon::Folder, 14.0, p.text_secondary))
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .gap(0.0)
                    .child(
                        text(group.name.clone())
                            .font(LABEL)
                            .color(p.text)
                            .truncate(),
                    )
                    .child(
                        text(format!("Shared by {owner_label}"))
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .truncate(),
                    ),
            );
        shared = shared.child(header);
        if !collapsed {
            let has_pages = !pages.is_empty();
            for page in pages {
                shared = shared.child(shared_page_row(s, page, p, true));
            }
            if !has_pages {
                shared = shared.child(
                    text("No pages in this group yet.")
                        .font(CAPTION)
                        .color(p.text_tertiary)
                        .pl(34.0)
                        .py(5.0),
                );
            }
        }
    }

    // Individually shared pages (not part of a shared group) come after the groups.
    let mut standalone: Vec<_> = s
        .shared
        .workspace
        .with_me
        .pages
        .iter()
        .filter(|page| !page.shared_via_group)
        .collect();
    standalone.sort_by(|a, b| {
        (a.owner_name.as_str(), a.title.as_str(), a.page_id.as_str()).cmp(&(
            b.owner_name.as_str(),
            b.title.as_str(),
            b.page_id.as_str(),
        ))
    });
    for page in standalone {
        shared = shared.child(shared_page_row(s, page, p, false));
    }
    for event in &s.shared.workspace.with_me.events {
        shared = shared.child(shared_event_row(s, event, p));
    }

    // Shared to-do groups and their to-dos.
    let mut todo_groups: Vec<_> = s.shared.workspace.with_me.todo_groups.iter().collect();
    todo_groups.sort_by(|a, b| {
        (a.owner_name.as_str(), a.name.as_str(), a.group_id.as_str()).cmp(&(
            b.owner_name.as_str(),
            b.name.as_str(),
            b.group_id.as_str(),
        ))
    });
    for group in todo_groups {
        let owner = group.owner_user_id;
        let gid = group.group_id.clone();
        let collapsed = s.shared_group_collapsed(owner, &gid);
        let mut items: Vec<_> = s
            .shared
            .workspace
            .with_me
            .todos
            .iter()
            .filter(|todo| {
                todo.owner_user_id == owner
                    && todo.shared_via_group
                    && todo.group_id.as_deref() == Some(gid.as_str())
            })
            .collect();
        items.sort_by(|a, b| {
            (a.done, a.order, a.title.as_str(), a.todo_id.as_str()).cmp(&(
                b.done,
                b.order,
                b.title.as_str(),
                b.todo_id.as_str(),
            ))
        });
        let toggle_gid = gid.clone();
        shared = shared.child(
            row()
                .key(format!("shared-todo-group-row-{owner}-{gid}"))
                .role("group")
                .label(format!(
                    "Shared to-do group {} — shared by {}",
                    group.name,
                    group.owner_label()
                ))
                .w_full()
                .min_h(34.0)
                .pl(3.0)
                .pr(6.0)
                .gap(4.0)
                .center_y()
                .child(
                    icon_button(
                        format!("shared-sidebar-todo-group-toggle-{owner}-{gid}"),
                        format!(
                            "{} shared to-do group {}",
                            if collapsed { "Expand" } else { "Collapse" },
                            group.name
                        ),
                        if collapsed {
                            Icon::ChevronRight
                        } else {
                            Icon::ChevronDown
                        },
                        24.0,
                        13.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(move |s: &mut State| s.toggle_shared_group(owner, &toggle_gid)),
                )
                .child(icon(Icon::Checklist, 14.0, p.text_secondary))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(0.0)
                        .child(
                            text(group.name.clone())
                                .font(LABEL)
                                .color(p.text)
                                .truncate(),
                        )
                        .child(
                            text(format!("To-dos from {}", group.owner_label()))
                                .font(CAPTION)
                                .color(p.text_tertiary)
                                .truncate(),
                        ),
                ),
        );
        if !collapsed {
            for todo in items {
                shared = shared.child(shared_todo_sidebar_row(s, todo, p, true));
            }
        }
    }
    let mut standalone_todos: Vec<_> = s
        .shared
        .workspace
        .with_me
        .todos
        .iter()
        .filter(|todo| !todo.shared_via_group)
        .collect();
    standalone_todos.sort_by(|a, b| {
        (a.owner_name.as_str(), a.title.as_str(), a.todo_id.as_str()).cmp(&(
            b.owner_name.as_str(),
            b.title.as_str(),
            b.todo_id.as_str(),
        ))
    });
    for todo in standalone_todos {
        shared = shared.child(shared_todo_sidebar_row(s, todo, p, false));
    }

    // Shared alarm groups and their alarms.
    let mut alarm_groups: Vec<_> = s.shared.workspace.with_me.alarm_groups.iter().collect();
    alarm_groups.sort_by(|a, b| {
        (a.owner_name.as_str(), a.name.as_str(), a.group_id.as_str()).cmp(&(
            b.owner_name.as_str(),
            b.name.as_str(),
            b.group_id.as_str(),
        ))
    });
    for group in alarm_groups {
        let owner = group.owner_user_id;
        let gid = group.group_id.clone();
        let collapsed = s.shared_group_collapsed(owner, &gid);
        let mut items: Vec<_> = s
            .shared
            .workspace
            .with_me
            .alarms
            .iter()
            .filter(|alarm| {
                alarm.owner_user_id == owner
                    && alarm.shared_via_group
                    && alarm.group_id.as_deref() == Some(gid.as_str())
            })
            .collect();
        items.sort_by(|a, b| {
            (a.hour, a.minute, a.order, a.alarm_id.as_str()).cmp(&(
                b.hour,
                b.minute,
                b.order,
                b.alarm_id.as_str(),
            ))
        });
        let toggle_gid = gid.clone();
        shared = shared.child(
            row()
                .key(format!("shared-alarm-group-row-{owner}-{gid}"))
                .role("group")
                .label(format!(
                    "Shared alarm group {} — shared by {}",
                    group.name,
                    group.owner_label()
                ))
                .w_full()
                .min_h(34.0)
                .pl(3.0)
                .pr(6.0)
                .gap(4.0)
                .center_y()
                .child(
                    icon_button(
                        format!("shared-sidebar-alarm-group-toggle-{owner}-{gid}"),
                        format!(
                            "{} shared alarm group {}",
                            if collapsed { "Expand" } else { "Collapse" },
                            group.name
                        ),
                        if collapsed {
                            Icon::ChevronRight
                        } else {
                            Icon::ChevronDown
                        },
                        24.0,
                        13.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(move |s: &mut State| s.toggle_shared_group(owner, &toggle_gid)),
                )
                .child(icon(Icon::Bell, 14.0, p.text_secondary))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(0.0)
                        .child(
                            text(group.name.clone())
                                .font(LABEL)
                                .color(p.text)
                                .truncate(),
                        )
                        .child(
                            text(format!("Alarms from {}", group.owner_label()))
                                .font(CAPTION)
                                .color(p.text_tertiary)
                                .truncate(),
                        ),
                ),
        );
        if !collapsed {
            for alarm in items {
                shared = shared.child(shared_alarm_sidebar_row(s, alarm, p, true));
            }
        }
    }
    let mut standalone_alarms: Vec<_> = s
        .shared
        .workspace
        .with_me
        .alarms
        .iter()
        .filter(|alarm| !alarm.shared_via_group)
        .collect();
    standalone_alarms.sort_by(|a, b| {
        (a.owner_name.as_str(), a.hour, a.minute, a.alarm_id.as_str()).cmp(&(
            b.owner_name.as_str(),
            b.hour,
            b.minute,
            b.alarm_id.as_str(),
        ))
    });
    for alarm in standalone_alarms {
        shared = shared.child(shared_alarm_sidebar_row(s, alarm, p, false));
    }
    block.child(shared)
}

fn shared_todo_sidebar_row(
    s: &State,
    todo: &crate::sync::SharedTodo,
    p: &Palette,
    grouped: bool,
) -> El {
    let owner = todo.owner_user_id;
    let todo_id = todo.todo_id.clone();
    let selected = s.section == crate::app::Section::Todos && grouped;
    let title = if todo.title.trim().is_empty() {
        "Untitled to-do".to_string()
    } else {
        todo.title.trim().to_string()
    };
    let mut row = row()
        .key(format!("shared-todo-sidebar-{owner}-{todo_id}"))
        .role("button")
        .label(format!(
            "{} — shared to-do from {}",
            title,
            todo.owner_label()
        ))
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(30.0)
        .pl(if grouped { 24.0 } else { 9.0 })
        .pr(9.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if selected {
            p.selected
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected { p.selected } else { p.subtle })
        .press_fill(p.panel_press)
        .on_press(|s: &mut State| s.set_section(crate::app::Section::Todos));
    if grouped {
        row = row.child(icon(
            Icon::Checklist,
            14.5,
            if todo.done { p.text_tertiary } else { p.accent },
        ));
    } else {
        let color = user_color(owner, p);
        row = row.child(initial_avatar(
            initial_of(&todo.owner_name, &todo.owner_email),
            color,
            18.0,
            Color::WHITE,
        ));
    }
    row.child(
        text(title)
            .font(if selected { SIDEBAR_SELECTED } else { SIDEBAR })
            .color(if todo.done {
                p.text_tertiary
            } else if selected {
                p.text
            } else {
                p.text_secondary
            })
            .grow(1.0)
            .truncate(),
    )
}

fn shared_alarm_sidebar_row(
    s: &State,
    alarm: &crate::sync::SharedAlarm,
    p: &Palette,
    grouped: bool,
) -> El {
    let owner = alarm.owner_user_id;
    let alarm_id = alarm.alarm_id.clone();
    let selected = s.section == crate::app::Section::Alarms && grouped;
    let model = alarm.to_alarm();
    let title = format!("{} · {}", model.time_text(), alarm.display_label());
    let mut row = row()
        .key(format!("shared-alarm-sidebar-{owner}-{alarm_id}"))
        .role("button")
        .label(format!(
            "{} — shared alarm from {}",
            title,
            alarm.owner_label()
        ))
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(30.0)
        .pl(if grouped { 24.0 } else { 9.0 })
        .pr(9.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if selected {
            p.selected
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected { p.selected } else { p.subtle })
        .press_fill(p.panel_press)
        .on_press(|s: &mut State| s.set_section(crate::app::Section::Alarms));
    if grouped {
        row = row.child(icon(
            Icon::Bell,
            14.5,
            if alarm.enabled {
                p.accent
            } else {
                p.text_tertiary
            },
        ));
    } else {
        let color = user_color(owner, p);
        row = row.child(initial_avatar(
            initial_of(&alarm.owner_name, &alarm.owner_email),
            color,
            18.0,
            Color::WHITE,
        ));
    }
    row.child(
        text(title)
            .font(if selected { SIDEBAR_SELECTED } else { SIDEBAR })
            .color(if !alarm.enabled {
                p.text_tertiary
            } else if selected {
                p.text
            } else {
                p.text_secondary
            })
            .grow(1.0)
            .truncate(),
    )
}

fn shared_event_row(s: &State, event: &crate::sync::SharedEvent, p: &Palette) -> El {
    let owner = event.owner_user_id;
    let event_id = event.event_id.clone();
    let selected = s.section == crate::app::Section::Calendar
        && s.calendar
            .shared_view
            .as_ref()
            .is_some_and(|view| view.owner_user_id == owner && view.event_id == event.event_id);
    let title = if event.title.trim().is_empty() {
        "Untitled event".to_string()
    } else {
        event.title.trim().to_string()
    };
    let owner_label = event.owner_label();
    let color = user_color(owner, p);
    row()
        .key(format!("shared-event-{owner}-{event_id}"))
        .role("button")
        .label(format!("{title} — shared event from {owner_label}"))
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(30.0)
        .pl(9.0)
        .pr(9.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if selected {
            p.selected
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected { p.selected } else { p.subtle })
        .press_fill(p.panel_press)
        .on_press(move |s: &mut State| s.open_shared_event_view(owner, &event_id))
        .child(icon(
            Icon::Calendar,
            14.5,
            if selected { p.text } else { color },
        ))
        .child(
            text(title)
                .font(if selected { SIDEBAR_SELECTED } else { SIDEBAR })
                .color(if selected { p.text } else { p.text_secondary })
                .grow(1.0)
                .truncate(),
        )
}
