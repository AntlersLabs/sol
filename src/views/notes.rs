//! Notes: the formatted page preview, the Edit mode with its formatting bar and keyboard
//! shortcut hints, and the empty state.

use rune::tok::{TextStyle, motion};
use rune::{
    Align, Color, Cursor, Curve, Easing, El, KeyEvent, Link, LinkPaint, ScrollSpec, Span,
    Transition, Tx, col, el, rich, row, text, text_input,
};

use crate::app::State;
use crate::format::FormatAction;
use crate::icons::{Icon, icon};
use crate::markdown::{self, Block, Inline, InlineSpan};
use crate::model::{format_time_hm, format_updated};
use crate::theme::*;
use crate::widgets::*;

pub fn view(s: &State, p: &Palette) -> El {
    let Some(id) = s.selected_note else {
        return empty_view(p);
    };
    let Some(note) = s.store.note(id) else {
        return empty_view(p);
    };
    let Some(draft) = s.note_draft(id) else {
        return empty_view(p);
    };
    let now = s.now_ms();
    let display_title = if draft.title.text.trim().is_empty() {
        "Untitled".to_string()
    } else {
        draft.title.text.trim().to_string()
    };
    let words = markdown::word_count(&draft.body.text);
    let pinned = note.pinned;
    let group_name = note
        .group_id
        .and_then(|gid| s.store.page_group(gid))
        .map(|g| g.name.clone());

    let pin_tint = if pinned { p.accent } else { p.text_secondary };
    let pin_button = icon_button(
        "note-pin",
        if pinned { "Unpin page" } else { "Pin page" },
        Icon::Pin,
        32.0,
        16.0,
        pin_tint,
        p,
    )
    .fill(if pinned {
        p.accent_soft
    } else {
        Color::TRANSPARENT
    })
    .on_press(move |s: &mut State| s.toggle_pin(id));
    let delete_button = icon_button(
        "note-delete",
        "Delete page",
        Icon::Trash,
        32.0,
        16.0,
        p.text_secondary,
        p,
    )
    .on_press(move |s: &mut State| s.delete_note(id));
    let group_button = icon_button(
        "note-group",
        match &group_name {
            Some(name) => format!("Page group: {name}. Change group"),
            None => "Move page to group".to_string(),
        },
        Icon::Folder,
        32.0,
        16.0,
        if group_name.is_some() {
            p.accent
        } else {
            p.text_secondary
        },
        p,
    )
    .fill(if group_name.is_some() {
        p.accent_soft
    } else {
        Color::TRANSPARENT
    })
    .on_press(|s: &mut State, tx: &mut Tx| s.open_group_picker(tx));

    let mut breadcrumb = row()
        .gap(7.0)
        .center_y()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(icon(Icon::Note, 14.0, p.text_tertiary))
        .child(text("Notes").font(LABEL).color(p.text_secondary))
        .child(text("/").font(LABEL).color(p.text_tertiary));
    if let Some(group) = &group_name {
        breadcrumb = breadcrumb
            .child(
                text(group.clone())
                    .font(LABEL)
                    .color(p.text_secondary)
                    .truncate(),
            )
            .child(text("/").font(LABEL).color(p.text_tertiary));
    }
    breadcrumb = breadcrumb.child(
        text(display_title.clone())
            .font(LABEL)
            .color(p.text)
            .truncate(),
    );

    let header = row()
        .key("notes-toolbar")
        .w_full()
        .h(54.0)
        .px(44.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(breadcrumb)
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(mode_tabs(s.note_preview, p))
                .child(group_button)
                .child(pin_button)
                .child(delete_button),
        );

    let title_field = text_input(&draft.title, PAGE_TITLE)
        .key("note-title")
        .label("Page title")
        .placeholder("Untitled", p.text_tertiary)
        .color(p.text)
        .fill(p.canvas)
        .border(0.0, Color::TRANSPARENT)
        .caret(p.accent, p.accent_soft)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(46.0)
        .px(0.0)
        .py(0.0)
        .on_edit_opt(move |s: &mut State| s.note_drafts.get_mut(&id).map(|d| &mut d.title));

    let meta = row()
        .key("note-meta")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(format!("Updated {}", format_updated(note.updated_ms, now)))
                .font(CAPTION)
                .color(p.text_tertiary),
        )
        .child(el().size(3.0, 3.0).radius(1.5).fill(p.text_tertiary))
        .child(
            text(format!(
                "{words} {}",
                if words == 1 { "word" } else { "words" }
            ))
            .font(CAPTION)
            .color(p.text_tertiary),
        )
        .child(el().size(3.0, 3.0).radius(1.5).fill(p.text_tertiary))
        .child(
            text(if s.note_preview { "Preview" } else { "Editing" })
                .font(CAPTION)
                .color(p.text_tertiary),
        );

    let mut page = col()
        .key("note-page")
        .w_full()
        .max_w(CONTENT_MAX_W)
        .gap(12.0)
        .child(
            el().size(46.0, 46.0)
                .radius(12.0)
                .fill(p.panel)
                .border(1.0, p.border)
                .center()
                .child(icon(Icon::Note, 22.0, p.text_secondary)),
        )
        .child(title_field)
        .child(meta)
        .child(divider(p));

    if s.note_preview {
        page = page.child(
            col()
                .key("note-preview-pane")
                .w_full()
                .gap(12.0)
                .transition(Transition::asymmetric(
                    Transition::opacity().combined(Transition::scale(0.99)),
                    Transition::none(),
                ))
                .transition_motion(
                    Curve::tween(0.18, Easing::EASE_OUT),
                    Curve::tween(0.1, Easing::EASE_IN),
                )
                .child(preview(&draft.body.text, p))
                .child(preview_hint(p)),
        );
    } else {
        page = page.child(
            col()
                .key("note-edit-pane")
                .w_full()
                .gap(12.0)
                .transition(Transition::asymmetric(
                    Transition::opacity().combined(Transition::offset(0.0, 6.0)),
                    Transition::none(),
                ))
                .transition_motion(
                    Curve::tween(0.18, Easing::EASE_OUT),
                    Curve::tween(0.1, Easing::EASE_IN),
                )
                .child(format_bar(p))
                .child(
                    text_input(&draft.body, BODY_EDIT)
                        .key("note-body")
                        .label("Page body")
                        .placeholder(
                            "Write here — the formatting bar above keeps Markdown out of your way.",
                            p.text_tertiary,
                        )
                        .color(p.text)
                        .fill(p.canvas)
                        .border(0.0, Color::TRANSPARENT)
                        .caret(p.accent, p.accent_soft)
                        .spellcheck(false)
                        .return_inserts_newline(true)
                        .on_input_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
                            s.handle_editor_key(ev, tx)
                        })
                        .w_full()
                        .min_h(420.0)
                        .px(0.0)
                        .py(0.0)
                        .on_edit_opt(move |s: &mut State| {
                            s.note_drafts.get_mut(&id).map(|d| &mut d.body)
                        }),
                ),
        );
    }

    col()
        .key("notes-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header)
        .child(
            col()
                .key("notes-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .w_full()
                        .items_center()
                        .px(48.0)
                        .pt(34.0)
                        .pb(72.0)
                        .child(page),
                ),
        )
}

fn mode_tabs(preview: bool, p: &Palette) -> El {
    let tab =
        |key: &'static str, label: &'static str, selected: bool, target: bool, p: &Palette| -> El {
            el().key(key)
                .role("button")
                .label(label)
                .focus_selected(selected)
                .a11y_selected(selected)
                .focusable(true)
                .focus_on_press()
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(26.0)
                .px(11.0)
                .center_y()
                .radius(6.0)
                .fill(if selected {
                    p.canvas
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if selected { p.canvas } else { p.subtle })
                .shadow(
                    if selected { 1.0 } else { 0.0 },
                    if selected { 3.0 } else { 0.0 },
                    if selected {
                        p.shadow
                    } else {
                        Color::TRANSPARENT
                    },
                )
                .motion(rune::tok::motion::SNAPPY)
                .description(format!(
                    "{} (Ctrl+Shift+P)",
                    if target {
                        "Show the formatted page"
                    } else {
                        "Edit this page"
                    }
                ))
                .on_press(move |s: &mut State, tx: &mut Tx| s.set_note_preview(target, tx))
                .child(text(label).font(LABEL).color(if selected {
                    p.text
                } else {
                    p.text_secondary
                }))
        };
    row()
        .key("note-mode-tabs")
        .gap(2.0)
        .padding(3.0)
        .radius(9.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(tab("mode-write", "Edit", !preview, false, p))
        .child(tab("mode-preview", "Preview", preview, true, p))
}

fn empty_view(p: &Palette) -> El {
    col()
        .key("notes-empty")
        .w_full()
        .h_full()
        .center()
        .gap(14.0)
        .fill(p.canvas)
        .child(empty_state(
            Icon::Note,
            "No pages yet",
            "Pages are for notes, plans and anything else you want to remember. Create one to get started.",
            p,
        ))
        .child(
            button("new-note-empty", "New page", Some(Icon::Plus), true, p)
                .on_press(|s: &mut State, tx: &mut Tx| s.new_note(tx)),
        )
}

/// Renders Markdown blocks for Preview mode.
fn preview(body: &str, p: &Palette) -> El {
    let blocks = markdown::parse(body);
    if blocks.is_empty() {
        return col()
            .key("note-preview")
            .w_full()
            .py(24.0)
            .gap(10.0)
            .center()
            .selection_group(true)
            .child(
                text("This page is empty.")
                    .font(TITLE_MD)
                    .color(p.text)
                    .selectable(true)
                    .selection_color(p.accent_soft),
            )
            .child(
                text("Switch to Edit and start writing — the formatting bar and shortcuts are built in.")
                    .font(BODY_MD)
                    .color(p.text_secondary)
                    .align(Align::Center)
                    .wrap()
                    .max_w(420.0)
                    .selectable(true)
                    .selection_color(p.accent_soft),
            )
            .child(
                button("preview-start-writing", "Start writing", Some(Icon::Edit), true, p)
                    .on_press(|s: &mut State, tx: &mut Tx| s.set_note_preview(false, tx)),
            );
    }
    let mut out = col()
        .key("note-preview")
        .w_full()
        .gap(10.0)
        .selection_group(true);
    for (index, block) in blocks.iter().enumerate() {
        out = out.child(render_block(block, p).key(format!("preview-block-{index}")));
    }
    out
}

/// Quiet keyboard hint under the formatted page: the shortcut toggles Preview and Edit.
fn preview_hint(p: &Palette) -> El {
    row()
        .key("preview-edit-hint")
        .w_full()
        .justify_center()
        .center_y()
        .gap(8.0)
        .pt(18.0)
        .child(kbd_chip("Ctrl+Shift+P", p))
        .child(
            text("to switch between Preview and Edit")
                .font(CAPTION)
                .color(p.text_tertiary),
        )
}

/// Formatting card shown above the body in Edit mode: one button per style, each showing its
/// glyph, accessible name and keyboard shortcut as a `kbd` chip. No Markdown syntax required.
fn format_bar(p: &Palette) -> El {
    row()
        .key("note-format-bar")
        .w_full()
        .flex_wrap()
        .gap(6.0)
        .px(12.0)
        .py(10.0)
        .radius(12.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .children(
            FormatAction::TOOLBAR
                .into_iter()
                .map(|a| format_button(a, p)),
        )
}

fn format_button(action: FormatAction, p: &Palette) -> El {
    let label = action.label();
    let hint = action.shortcut();
    el().key(action.key())
        .role("button")
        .label(label)
        .description(format!("{label} ({hint})"))
        .shortcut_hint(hint)
        .help(format!("{label} ({hint})"))
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(7.0)
        .fill(p.canvas)
        .border(1.0, p.border)
        .hover_fill(p.panel_hover)
        .hover_border(p.border_strong)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .child(format_glyph(action, p))
        .child(kbd_chip(hint, p))
        .on_press(move |s: &mut State, tx: &mut Tx| s.apply_format(action, tx))
}

fn format_glyph(action: FormatAction, p: &Palette) -> El {
    match action {
        FormatAction::Bold => text("B").font(TextStyle::new(13.0, 700.0)).color(p.text),
        FormatAction::Italic => text("I")
            .font(TextStyle::new(13.0, 500.0).italic())
            .color(p.text),
        FormatAction::Code => text("</>").font(MONO_SMALL).color(p.text),
        FormatAction::CodeBlock => text("```").font(MONO_SMALL).color(p.text),
        FormatAction::Heading1 => text("H1").font(LABEL).color(p.text),
        FormatAction::Heading2 => text("H2").font(LABEL).color(p.text),
        FormatAction::Heading3 => text("H3").font(LABEL).color(p.text),
        FormatAction::Bullet => text("•").font(TextStyle::new(14.0, 500.0)).color(p.text),
        FormatAction::Numbered => text("1.").font(MONO_SMALL).color(p.text),
        FormatAction::Checklist => icon(Icon::Checklist, 14.0, p.text),
        FormatAction::Quote => text(">").font(MONO_SMALL).color(p.text),
    }
}

fn render_block(block: &Block, p: &Palette) -> El {
    match block {
        Block::Heading { level, text: inl } => {
            let (style, top) = match level {
                1 => (H1, 10.0),
                2 => (H2, 6.0),
                _ => (H3, 4.0),
            };
            inline_el(inl, style, p.text, p).mt(top).copy_breaks(2, 2)
        }
        Block::Paragraph(inl) => inline_el(inl, BODY_EDIT, p.text, p).copy_breaks(2, 2),
        Block::Bullet(items) => {
            let mut list = col().w_full().gap(5.0);
            for item in items {
                list = list.child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .child(
                            el().size(5.0, 5.0)
                                .radius(2.5)
                                .fill(p.text_tertiary)
                                .mt(9.0)
                                .ml(3.0),
                        )
                        .child(
                            inline_el(item, BODY_EDIT, p.text, p)
                                .grow(1.0)
                                .shrink()
                                .copy_prefix("- "),
                        ),
                );
            }
            list
        }
        Block::Numbered(items) => {
            let mut list = col().w_full().gap(5.0);
            for (i, item) in items.iter().enumerate() {
                list = list.child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(
                            text(format!("{}.", i + 1))
                                .font(BODY_EDIT)
                                .color(p.text_tertiary)
                                .w(22.0),
                        )
                        .child(
                            inline_el(item, BODY_EDIT, p.text, p)
                                .grow(1.0)
                                .shrink()
                                .copy_prefix(format!("{}. ", i + 1)),
                        ),
                );
            }
            list
        }
        Block::Checklist(items) => {
            let mut list = col().w_full().gap(6.0);
            for item in items {
                list = list.child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .child(check_visual(item.done, p).mt(3.5))
                        .child(
                            inline_el(
                                &item.text,
                                BODY_EDIT,
                                if item.done { p.text_secondary } else { p.text },
                                p,
                            )
                            .grow(1.0)
                            .shrink()
                            .copy_prefix(if item.done {
                                "- [x] "
                            } else {
                                "- [ ] "
                            }),
                        ),
                );
            }
            list
        }
        Block::Quote(inl) => col()
            .w_full()
            .border_sides([0.0, 0.0, 0.0, 3.0], p.quote_bar)
            .pl(14.0)
            .py(2.0)
            .child(inline_el(inl, QUOTE_TEXT, p.text_secondary, p).copy_breaks(2, 2)),
        Block::Code(code) => col()
            .w_full()
            .fill(p.code_bg)
            .border(1.0, p.border)
            .radius(9.0)
            .px(14.0)
            .py(12.0)
            .child(
                text(code.clone())
                    .font(MONO)
                    .color(p.text)
                    .wrap()
                    .selectable(true)
                    .selection_color(p.accent_soft)
                    .copy_breaks(2, 2),
            ),
        Block::Rule => el().w_full().h(1.0).fill(p.border).my(4.0),
    }
}

fn open_preview_link(_s: &mut State, url: &str, tx: &mut Tx) {
    let _ = tx.open_url(url);
}

fn inline_el(inl: &Inline, style: TextStyle, color: Color, p: &Palette) -> El {
    if inl.spans.is_empty() && inl.links.is_empty() {
        return text(inl.text.clone())
            .font(style)
            .color(color)
            .wrap()
            .selectable(true)
            .selection_color(p.accent_soft);
    }
    let len = inl.text.len();
    let mut bounds = vec![0usize, len];
    for sp in &inl.spans {
        bounds.push(sp.start.min(len));
        bounds.push(sp.end.min(len));
    }
    for link in &inl.links {
        bounds.push(link.start.min(len));
        bounds.push(link.end.min(len));
    }
    bounds.sort_unstable();
    bounds.dedup();
    let mut spans: Vec<Span> = Vec::new();
    for pair in bounds.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if start == end {
            continue;
        }
        let active: Vec<&InlineSpan> = inl
            .spans
            .iter()
            .filter(|s| s.start <= start && end <= s.end)
            .collect();
        let is_link = inl.links.iter().any(|l| l.start <= start && end <= l.end);
        if active.is_empty() && !is_link {
            continue;
        }
        let mut span = Span::new(start, end);
        if active.iter().any(|s| s.bold) {
            span = span.weight(600.0);
        }
        if active.iter().any(|s| s.italic) {
            span = span.italic();
        }
        if active.iter().any(|s| s.code) {
            span = Span {
                mono: true,
                bg: Some(p.code_bg),
                bg_pad: 3.0,
                ..span
            }
            .color(p.text);
        }
        if is_link {
            span = span.color(p.accent).underline(p.accent);
        }
        spans.push(span);
    }
    let mut el = rich(inl.text.clone(), spans)
        .font(style)
        .color(color)
        .wrap()
        .selectable(true)
        .selection_color(p.accent_soft);
    for link in &inl.links {
        let (start, end) = (link.start.min(len), link.end.min(len));
        if start >= end || !inl.text.is_char_boundary(start) || !inl.text.is_char_boundary(end) {
            continue;
        }
        let url = link.url.clone();
        el = el
            .link(
                Link::new(start..end, url.clone())
                    .href(url.clone())
                    .help(url)
                    .hover(LinkPaint::new().color(p.accent_hover))
                    .pressed(LinkPaint::new().color(p.accent_press)),
            )
            .on_link(open_preview_link);
    }
    el
}

/// Small helper used by the alarms page header (kept here so the time formatting lives with notes' meta).
pub fn clock_text(hour: u8, minute: u8) -> String {
    format_time_hm(hour, minute)
}
