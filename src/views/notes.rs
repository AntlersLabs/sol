//! Notes: the formatted page preview, the Edit mode with its formatting bar and keyboard
//! shortcut hints, and the empty state.

use rune::tok::{TextStyle, motion};
use rune::{
    Align, Color, Cursor, Curve, Easing, El, KeyEvent, Link, LinkPaint, ScrollSpec, Side, Span,
    SurfaceFit, TextHighlight, Transition, Tx, col, el, rich, row, text, text_input,
};

use chrono::{Local, TimeZone};

use crate::app::{State, TrashConfirm};
use crate::format::FormatAction;
use crate::highlight::{self, HighlightKind};
use crate::icons::{Icon, icon};
use crate::markdown::{self, Block, Inline, InlineSpan, TableAlign};
use crate::model::{format_time_hm, format_updated};
use crate::theme::*;
use crate::views::sharing;
use crate::widgets::*;

pub fn view(s: &State, p: &Palette) -> El {
    if s.trash_open {
        return trash_view(s, p);
    }
    if s.selected_shared.is_some() {
        return shared_view(s, p);
    }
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
    let session = s.shared_collab_for_note(id);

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

    let shared = s.note_is_shared(id);
    let share_button = icon_button(
        "note-share",
        if shared {
            "Manage sharing"
        } else {
            "Share page"
        },
        Icon::Share,
        32.0,
        16.0,
        if shared { p.accent } else { p.text_secondary },
        p,
    )
    .fill(if shared {
        p.accent_soft
    } else {
        Color::TRANSPARENT
    })
    .on_press(move |s: &mut State, tx: &mut Tx| s.open_share_for_note(id, tx));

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
        .child({
            let mut actions = row().gap(6.0).center_y();
            if let Some(session) = session {
                actions = actions.child(sharing::presence_cluster(s, p, Some(session)));
            }
            let history_button = icon_button(
                "note-history",
                "Page history",
                Icon::History,
                32.0,
                16.0,
                if s.history_open {
                    p.accent
                } else {
                    p.text_secondary
                },
                p,
            )
            .fill(if s.history_open {
                p.accent_soft
            } else {
                Color::TRANSPARENT
            })
            .on_press(|s: &mut State| s.open_history());
            let export_button = icon_button(
                "note-export",
                "Export page",
                Icon::Download,
                32.0,
                16.0,
                if s.note_menu_open {
                    p.accent
                } else {
                    p.text_secondary
                },
                p,
            )
            .fill(if s.note_menu_open {
                p.accent_soft
            } else {
                Color::TRANSPARENT
            })
            .on_press(|s: &mut State| s.open_note_menu());
            actions
                .child(mode_tabs(s.note_preview, p))
                .child(group_button)
                .child(share_button)
                .child(
                    icon_button(
                        "note-comments",
                        "Comments",
                        Icon::Comment,
                        32.0,
                        16.0,
                        if s.social.comments_open {
                            p.accent
                        } else {
                            p.text_secondary
                        },
                        p,
                    )
                    .fill(if s.social.comments_open {
                        p.accent_soft
                    } else {
                        Color::TRANSPARENT
                    })
                    .on_press(|s: &mut State| {
                        if s.social.comments_open {
                            s.close_comments();
                        } else {
                            s.open_comments();
                        }
                    }),
                )
                .child(history_button)
                .child(export_button)
                .child(pin_button)
                .child(delete_button)
        });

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
        .spans(sharing::input_presence_spans(
            session,
            "title",
            &draft.title.text,
            p,
        ))
        .text_highlights(sharing::input_presence_carets(
            session,
            "title",
            &draft.title.text,
            p,
        ))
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
        );
    if let Some(flags) = sharing::field_cursor_flags(session, "title", p) {
        page = page.child(flags);
    }
    page = page.child(title_field).child(meta).child(divider(p));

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
                .child(preview(s, &draft.body.text, p, session))
                .child(preview_hint(p)),
        );
    } else {
        let mut edit = col()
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
            .child(format_bar(p));
        if let Some(flags) = sharing::field_cursor_flags(session, "body", p) {
            edit = edit.child(flags);
        }
        page = page.child(
            edit.child(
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
                    .spans(sharing::input_presence_spans(
                        session,
                        "body",
                        &draft.body.text,
                        p,
                    ))
                    .text_highlights(sharing::input_presence_carets(
                        session,
                        "body",
                        &draft.body.text,
                        p,
                    ))
                    .text_highlights(edit_find_highlights(s, &draft.body.text, p))
                    .on_input_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
                        s.handle_editor_key(ev, tx)
                    })
                    .on_input_paste(|s: &mut State, content, _tx| {
                        s.attach_clipboard_content(content)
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

    let mut shell = col()
        .key("notes-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header);
    if let Some(bar) = find_bar(s, p) {
        shell = shell.child(bar);
    }
    shell.child(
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

fn trash_time(at_ms: i64) -> String {
    Local
        .timestamp_millis_opt(at_ms)
        .earliest()
        .map(|dt| dt.format("%b %-d, %H:%M").to_string())
        .unwrap_or_else(|| "recently".to_string())
}

fn trash_view(s: &State, p: &Palette) -> El {
    let trashed = s.store.trashed_notes();
    let count = trashed.len();
    let header = row()
        .key("notes-toolbar")
        .w_full()
        .h(54.0)
        .px(44.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            row()
                .gap(7.0)
                .center_y()
                .grow(1.0)
                .child(icon(Icon::Trash, 14.0, p.text_secondary))
                .child(text("Notes").font(LABEL).color(p.text_secondary))
                .child(text("/").font(LABEL).color(p.text_tertiary))
                .child(text("Trash").font(LABEL).color(p.text)),
        )
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    ghost_button(
                        "trash-back",
                        "Back to pages",
                        Some(Icon::ChevronLeft),
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.close_trash()),
                )
                .child_maybe((count > 0).then(|| {
                    ghost_button("trash-empty", "Empty trash", Some(Icon::Trash), p.danger, p)
                        .on_press(|s: &mut State| s.ask_empty_trash())
                })),
        );

    let body = if count == 0 {
        empty_state(
            Icon::Trash,
            "Trash is empty",
            "Deleted pages wait here for 30 days, then clear themselves. You can restore a page anytime before then.",
            p,
        )
    } else {
        let mut list = col().key("trash-list").w_full().gap(6.0);
        for note in trashed {
            let id = note.id;
            let title = if note.title.trim().is_empty() {
                "Untitled".to_string()
            } else {
                note.title.clone()
            };
            let when = note
                .trashed_ms
                .map(trash_time)
                .unwrap_or_else(|| "recently".into());
            let by = note
                .trashed_by
                .as_deref()
                .filter(|name| !name.trim().is_empty());
            let meta = match by {
                Some(name) => format!("Deleted {when} by {name}"),
                None => format!("Deleted {when}"),
            };
            let group = note
                .group_id
                .and_then(|gid| s.store.page_group(gid))
                .map(|g| g.name.clone());
            let mut info = col()
                .gap(2.0)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(title).font(BODY_STRONG).color(p.text).truncate())
                .child(text(meta).font(CAPTION).color(p.text_tertiary));
            if let Some(group) = group {
                info = info.child(
                    text(format!("Group · {group}"))
                        .font(CAPTION)
                        .color(p.text_tertiary),
                );
            }
            list = list.child(
                row()
                    .key(format!("trash-page-{id}"))
                    .w_full()
                    .gap(12.0)
                    .center_y()
                    .px(12.0)
                    .py(10.0)
                    .radius(10.0)
                    .fill(p.panel)
                    .border(1.0, p.border)
                    .child(
                        el().size(34.0, 34.0)
                            .center()
                            .radius(9.0)
                            .fill(p.subtle)
                            .child(icon(Icon::Note, 16.0, p.text_tertiary)),
                    )
                    .child(info)
                    .child(
                        ghost_button(
                            format!("trash-restore-{id}"),
                            "Restore",
                            Some(Icon::History),
                            p.accent,
                            p,
                        )
                        .on_press(move |s: &mut State| s.restore_note(id)),
                    )
                    .child(
                        ghost_button(
                            format!("trash-delete-{id}"),
                            "Delete forever",
                            Some(Icon::Trash),
                            p.danger,
                            p,
                        )
                        .on_press(move |s: &mut State| s.ask_delete_forever(id)),
                    ),
            );
        }
        col()
            .w_full()
            .gap(8.0)
            .child(
                text(format!(
                    "{count} {} · pages are permanently removed after 30 days",
                    if count == 1 { "page" } else { "pages" }
                ))
                .font(CAPTION)
                .color(p.text_tertiary),
            )
            .child(list)
    };

    col()
        .key("trash-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header)
        .child(
            col()
                .key("trash-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(
                    col()
                        .w_full()
                        .max_w(CONTENT_MAX_W)
                        .px(44.0)
                        .pt(28.0)
                        .pb(64.0)
                        .gap(14.0)
                        .child(
                            row()
                                .w_full()
                                .gap(10.0)
                                .center_y()
                                .child(
                                    el().size(42.0, 42.0)
                                        .radius(12.0)
                                        .fill(p.panel)
                                        .border(1.0, p.border)
                                        .center()
                                        .child(icon(Icon::Trash, 20.0, p.text_secondary)),
                                )
                                .child(
                                    col().gap(1.0).grow(1.0)
                                        .child(text("Trash").font(TITLE_LG).color(p.text))
                                        .child(
                                            text("Deleted pages stay recoverable for 30 days. Only deleting forever is final.")
                                                .font(CAPTION)
                                                .color(p.text_secondary)
                                                .wrap(),
                                        ),
                                ),
                        )
                        .child(body),
                ),
        )
}

pub fn trash_confirm_overlay(s: &State, p: &Palette) -> El {
    let Some(confirm) = s.trash_confirm else {
        return el();
    };
    let (title, description, confirm_label) = match confirm {
        TrashConfirm::Note(id) => {
            let name = s
                .store
                .note(id)
                .map(|n| {
                    if n.title.trim().is_empty() {
                        "Untitled".to_string()
                    } else {
                        n.title.clone()
                    }
                })
                .unwrap_or_else(|| "this page".to_string());
            (
                "Delete forever?".to_string(),
                format!(
                    "“{name}” will be permanently removed from this device and synced devices. This can't be undone from Trash."
                ),
                "Delete forever".to_string(),
            )
        }
        TrashConfirm::Empty => (
            "Empty Trash?".to_string(),
            format!(
                "All {} pages in Trash will be permanently removed. This can't be undone from Trash.",
                s.store.trashed_count()
            ),
            "Empty trash".to_string(),
        ),
    };
    let card = modal_card(
        col()
            .key("trash-confirm")
            .role("dialog")
            .label(title.clone())
            .w(410.0)
            .padding(22.0)
            .gap(12.0)
            .radius(16.0)
            .fill(p.canvas)
            .border(1.0, p.border_strong)
            .shadow(20.0, 60.0, p.shadow)
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .center_y()
                    .child(
                        el().size(34.0, 34.0)
                            .center()
                            .radius(9.0)
                            .fill(p.danger_soft)
                            .child(icon(Icon::Trash, 17.0, p.danger)),
                    )
                    .child(text(title).font(TITLE_MD).color(p.text).grow(1.0)),
            )
            .child(
                text(description)
                    .font(BODY_MD)
                    .color(p.text_secondary)
                    .wrap(),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .justify_end()
                    .child(
                        button("trash-confirm-cancel", "Cancel", None, false, p)
                            .on_press(|s: &mut State| s.cancel_trash_confirm()),
                    )
                    .child(
                        button(
                            "trash-confirm-yes",
                            confirm_label,
                            Some(Icon::Trash),
                            true,
                            p,
                        )
                        .fill(p.danger)
                        .border(1.0, p.danger)
                        .hover_fill(p.danger.alpha(0.86))
                        .on_press(|s: &mut State| s.confirm_trash_action()),
                    ),
            ),
    );
    modal_backdrop("trash-confirm-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.cancel_trash_confirm();
            tx.instant();
        })
        .on_press(|s: &mut State| s.cancel_trash_confirm())
        .child(card)
}

fn shared_view(s: &State, p: &Palette) -> El {
    let Some(key) = s.selected_shared.as_ref() else {
        return empty_view(p);
    };
    let Some(page) = s.shared_page() else {
        return empty_view(p);
    };
    let Some(draft) = s.shared.draft.as_ref() else {
        return empty_view(p);
    };
    let session = s.shared_collab_for_selected();
    let permission = s.shared_page_permission();
    let can_edit = permission != crate::sync::PERMISSION_READ;
    let can_delete = permission == crate::sync::PERMISSION_DELETE;
    let permission_label = crate::sync::permission_label(permission);
    let now = s.now_ms();
    let display_title = if draft.title.text.trim().is_empty() {
        "Untitled".to_string()
    } else {
        draft.title.text.trim().to_string()
    };
    let words = markdown::word_count(&draft.body.text);
    let owner_name = if page.owner_name.trim().is_empty() {
        page.owner_email.clone()
    } else {
        page.owner_name.clone()
    };
    let group_name = if page.shared_via_group {
        page.group_id.as_deref().and_then(|group_id| {
            s.shared
                .workspace
                .with_me
                .groups
                .iter()
                .find(|group| {
                    group.owner_user_id == key.owner_user_id && group.group_id == group_id
                })
                .map(|group| group.name.clone())
        })
    } else {
        None
    };
    let owner_initial = owner_name
        .chars()
        .next()
        .or_else(|| page.owner_email.chars().next())
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let owner_color = sharing::user_color(page.owner_user_id, p);

    let mut breadcrumb = row()
        .gap(7.0)
        .center_y()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .child(icon(Icon::Share, 14.0, p.accent))
        .child(text("Shared with you").font(LABEL).color(p.text_secondary))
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

    let mut actions = row()
        .gap(6.0)
        .center_y()
        .child(sharing::presence_cluster(s, p, session));
    if can_edit {
        actions = actions.child(mode_tabs(s.note_preview, p));
    } else {
        actions = actions.child(
            row()
                .key("shared-view-only")
                .role("group")
                .label("View only")
                .h(26.0)
                .px(10.0)
                .center_y()
                .radius(999.0)
                .fill(p.panel)
                .border(1.0, p.border)
                .child(text("View only").font(CAPTION).color(p.text_secondary)),
        );
    }
    actions = actions.child(
        icon_button(
            "note-comments",
            "Comments",
            Icon::Comment,
            32.0,
            16.0,
            if s.social.comments_open {
                p.accent
            } else {
                p.text_secondary
            },
            p,
        )
        .fill(if s.social.comments_open {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .on_press(|s: &mut State| {
            if s.social.comments_open {
                s.close_comments();
            } else {
                s.open_comments();
            }
        }),
    );
    actions = actions.child(
        icon_button(
            "note-export",
            "Export page",
            Icon::Download,
            32.0,
            16.0,
            if s.note_menu_open {
                p.accent
            } else {
                p.text_secondary
            },
            p,
        )
        .fill(if s.note_menu_open {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .on_press(|s: &mut State| s.open_note_menu()),
    );
    actions = actions.child(
        icon_button(
            "note-history",
            "Page history",
            Icon::History,
            32.0,
            16.0,
            if s.history_open {
                p.accent
            } else {
                p.text_secondary
            },
            p,
        )
        .fill(if s.history_open {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .on_press(|s: &mut State| s.open_history()),
    );
    if can_delete {
        actions = actions.child(
            icon_button(
                "note-delete",
                "Delete page",
                Icon::Trash,
                32.0,
                16.0,
                p.text_secondary,
                p,
            )
            .on_press(|s: &mut State| s.delete_shared_page()),
        );
    } else {
        // Keep the delete action's footprint reserved so live permission updates don't
        // shift the rest of the shared-page header controls left and right.
        actions = actions.child(el().size(32.0, 32.0));
    }

    let header = row()
        .key("notes-toolbar")
        .w_full()
        .h(54.0)
        .px(44.0)
        .gap(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(breadcrumb)
        .child(actions);

    let title_field = if can_edit {
        text_input(&draft.title, PAGE_TITLE)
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
            .spans(sharing::input_presence_spans(
                session,
                "title",
                &draft.title.text,
                p,
            ))
            .text_highlights(sharing::input_presence_carets(
                session,
                "title",
                &draft.title.text,
                p,
            ))
            .on_edit_opt(|s: &mut State| s.shared.draft.as_mut().map(|d| &mut d.title))
    } else {
        text(display_title.clone())
            .key("note-title")
            .role("heading")
            .level(1)
            .font(PAGE_TITLE)
            .color(p.text)
            .w_full()
            .min_h(46.0)
            .align_y(rune::Align::Center)
    };

    let meta = row()
        .key("note-meta")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(format!("Updated {}", format_updated(page.updated_ms, now)))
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
            text(permission_label)
                .key("shared-permission")
                .font(CAPTION)
                .color(p.text_secondary),
        )
        .child(el().size(3.0, 3.0).radius(1.5).fill(p.text_tertiary))
        .child(
            row()
                .key("shared-owner")
                .role("group")
                .label(format!("Shared by {owner_name}"))
                .gap(5.0)
                .center_y()
                .child(
                    el().size(16.0, 16.0)
                        .center()
                        .radius(8.0)
                        .fill(owner_color)
                        .child(
                            text(owner_initial.clone())
                                .font(TextStyle::new(9.0, 600.0))
                                .color(Color::WHITE),
                        ),
                )
                .child(
                    text(format!("Shared by {owner_name}"))
                        .font(CAPTION)
                        .color(p.text_tertiary),
                ),
        )
        .child(el().size(3.0, 3.0).radius(1.5).fill(p.text_tertiary))
        .child(
            text(if can_delete {
                "You can edit or delete this page".to_string()
            } else if !can_edit {
                format!("Only {owner_name} can edit or delete this page")
            } else {
                format!("Only {owner_name} can delete this page")
            })
            .key("shared-delete-rule")
            .font(CAPTION)
            .color(p.text_tertiary),
        );

    let mut page_col = col()
        .key("shared-page")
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
        );
    if let Some(flags) = sharing::field_cursor_flags(session, "title", p) {
        page_col = page_col.child(flags);
    }
    page_col = page_col.child(title_field).child(meta).child(divider(p));

    if s.note_preview || !can_edit {
        let mut pane = col()
            .key("note-preview-pane")
            .w_full()
            .gap(12.0)
            .child(preview(s, &draft.body.text, p, session));
        if can_edit {
            pane = pane.child(preview_hint(p));
        }
        page_col = page_col.child(pane);
    } else {
        let mut edit = col()
            .key("note-edit-pane")
            .w_full()
            .gap(12.0)
            .child(format_bar(p));
        if let Some(flags) = sharing::field_cursor_flags(session, "body", p) {
            edit = edit.child(flags);
        }
        page_col = page_col.child(
            edit.child(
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
                    .spans(sharing::input_presence_spans(
                        session,
                        "body",
                        &draft.body.text,
                        p,
                    ))
                    .text_highlights(sharing::input_presence_carets(
                        session,
                        "body",
                        &draft.body.text,
                        p,
                    ))
                    .text_highlights(edit_find_highlights(s, &draft.body.text, p))
                    .on_input_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
                        s.handle_editor_key(ev, tx)
                    })
                    .on_input_paste(|s: &mut State, content, _tx| {
                        s.attach_clipboard_content(content)
                    })
                    .w_full()
                    .min_h(420.0)
                    .px(0.0)
                    .py(0.0)
                    .on_edit_opt(|s: &mut State| s.shared.draft.as_mut().map(|d| &mut d.body)),
            ),
        );
    }

    let mut shell = col()
        .key("notes-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header);
    if let Some(bar) = find_bar(s, p) {
        shell = shell.child(bar);
    }
    shell.child(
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
                    .child(page_col),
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

fn block_plain_text(block: &Block) -> String {
    match block {
        Block::Heading { text: inline, .. } | Block::Paragraph(inline) | Block::Quote(inline) => {
            inline.text.clone()
        }
        Block::Bullet(items) => items
            .iter()
            .map(|item| item.text.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        Block::Numbered(items) => items
            .iter()
            .map(|item| item.text.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        Block::Checklist(items) => items
            .iter()
            .map(|item| item.text.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        Block::Code { code, .. } => code.clone(),
        Block::Rule => String::new(),
        Block::Table { headers, rows, .. } => {
            let mut lines = vec![
                headers
                    .iter()
                    .map(|cell| cell.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" | "),
            ];
            for row in rows {
                lines.push(
                    row.iter()
                        .map(|cell| cell.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" | "),
                );
            }
            lines.join("\n")
        }
        Block::Image { alt, .. } => {
            if alt.trim().is_empty() {
                "Image".to_string()
            } else {
                alt.clone()
            }
        }
    }
}

/// Renders Markdown blocks for Preview mode.
fn find_highlight_color(active: bool, p: &Palette) -> Color {
    if active {
        p.accent.alpha(if p.dark { 0.42 } else { 0.30 })
    } else {
        p.accent.alpha(if p.dark { 0.20 } else { 0.14 })
    }
}

fn find_bar(s: &State, p: &Palette) -> Option<El> {
    let find = s.find.as_ref()?;
    let query_active = !find.query.text.trim().is_empty();
    let (current, total) = s.find_summary();
    let count_label = if !query_active {
        "Find in page".to_string()
    } else if total == 0 {
        "No matches".to_string()
    } else {
        format!("{current} of {total}")
    };
    let count_color = if query_active && total == 0 {
        p.danger
    } else {
        p.text_tertiary
    };
    Some(
        row().w_full().px(48.0).pt(10.0).justify_end().child(
            row()
                .key("note-find")
                .role("search")
                .label("Find in page")
                .h(38.0)
                .px(8.0)
                .gap(4.0)
                .center_y()
                .radius(10.0)
                .fill(p.panel)
                .border(1.0, p.border_strong)
                .shadow(4.0, 12.0, p.shadow)
                .child(icon(Icon::Search, 14.0, p.text_tertiary))
                .child(
                    text_input(&find.query, BODY_MD)
                        .key("note-find-input")
                        .label("Find in page")
                        .placeholder("Find in page", p.text_tertiary)
                        .color(p.text)
                        .caret(p.accent, p.accent_soft)
                        .single_line()
                        .align_y(Align::Center)
                        .w(210.0)
                        .h(30.0)
                        .px(4.0)
                        .fill(Color::TRANSPARENT)
                        .border(0.0, Color::TRANSPARENT)
                        .on_edit_opt(|s: &mut State| s.find.as_mut().map(|f| &mut f.query))
                        .on_input_change(|s: &mut State, _tx: &mut Tx| s.find_query_changed())
                        .on_input_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                            rune::Key::Escape => {
                                s.close_find(tx);
                                true
                            }
                            rune::Key::Enter => {
                                s.find_next_match(!ev.mods.shift);
                                true
                            }
                            _ => false,
                        }),
                )
                .child(
                    text(count_label.clone())
                        .key("note-find-count")
                        .label(count_label)
                        .font(CAPTION)
                        .color(count_color)
                        .min_w(64.0)
                        .align(Align::Center),
                )
                .child(
                    icon_button(
                        "note-find-prev",
                        "Previous match",
                        Icon::ChevronUp,
                        26.0,
                        14.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.find_next_match(false)),
                )
                .child(
                    icon_button(
                        "note-find-next",
                        "Next match",
                        Icon::ChevronDown,
                        26.0,
                        14.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.find_next_match(true)),
                )
                .child(
                    icon_button(
                        "note-find-close",
                        "Close find",
                        Icon::Close,
                        26.0,
                        14.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.close_find(tx);
                        tx.instant();
                    }),
                ),
        ),
    )
}

fn edit_find_highlights(s: &State, body: &str, p: &Palette) -> Vec<TextHighlight> {
    let Some(find) = s.find.as_ref() else {
        return Vec::new();
    };
    if find.query.text.trim().is_empty() {
        return Vec::new();
    }
    let matches = crate::find::find_matches(body, &find.query.text);
    if matches.is_empty() {
        return Vec::new();
    }
    let current = find.current.min(matches.len() - 1);
    matches
        .into_iter()
        .enumerate()
        .map(|(index, (start, end))| {
            let active = index == current;
            let mut highlight =
                TextHighlight::new(start..end, find_highlight_color(active, p)).pad(2.0);
            if active {
                highlight = highlight.ring(p.accent, 1.0).pad(2.5);
            }
            highlight
        })
        .collect()
}

struct FindPaint {
    query: String,
    active: usize,
    seen: usize,
}

impl FindPaint {
    fn from_state(s: &State) -> Option<Self> {
        let find = s.find.as_ref()?;
        if find.query.text.trim().is_empty() {
            return None;
        }
        let (current, total) = s.find_summary();
        if total == 0 {
            return None;
        }
        Some(Self {
            query: find.query.text.trim().to_string(),
            active: current.saturating_sub(1),
            seen: 0,
        })
    }

    fn paint(&mut self, el: El, rendered: &str, p: &Palette) -> El {
        let matches = crate::find::find_matches(rendered, &self.query);
        if matches.is_empty() {
            return el;
        }
        let mut highlights = Vec::with_capacity(matches.len());
        for (start, end) in matches {
            let active = self.seen == self.active;
            let mut highlight =
                TextHighlight::new(start..end, find_highlight_color(active, p)).pad(2.0);
            if active {
                highlight = highlight.ring(p.accent, 1.0).pad(2.5);
            }
            highlights.push(highlight);
            self.seen += 1;
        }
        el.text_highlights(highlights)
    }
}

fn paint_find(el: El, rendered: &str, find: &mut Option<FindPaint>, p: &Palette) -> El {
    match find.as_mut() {
        Some(paint) => paint.paint(el, rendered, p),
        None => el,
    }
}

fn preview(
    s: &State,
    body: &str,
    p: &Palette,
    session: Option<&crate::sharing::CollabSession>,
) -> El {
    let blocks = markdown::parse(body);
    let mut find_paint = FindPaint::from_state(s);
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
        let key = match block {
            Block::Image { attachment_id, .. } => format!("note-image-{attachment_id}"),
            _ => format!("preview-block-{index}"),
        };
        match block {
            Block::Bullet(items) => {
                let texts: Vec<String> = items.iter().map(|item| item.text.text.clone()).collect();
                let item_markers = sharing::body_block_markers(session, &texts, body, p);
                if item_markers.iter().all(Vec::is_empty) && find_paint.is_none() {
                    out = out.child(render_block(s, block, p, index, &mut find_paint).key(key));
                } else {
                    let mut list = col().key(key).w_full().gap(5.0);
                    for (item_index, item) in items.iter().enumerate() {
                        let markers = &item_markers[item_index];
                        let depth = item.depth as f32 * 16.0;
                        let mut item_col = col()
                            .key(format!("preview-block-{index}-item-{item_index}"))
                            .w_full()
                            .gap(0.0)
                            .pl(depth);
                        if !markers.is_empty() {
                            item_col = item_col.child(marker_flags(markers, p, Some(18.0 + depth)));
                        }
                        let highlights =
                            sharing::inline_body_highlights(session, body, &item.text.text, p);
                        let mut content = inline_el(&item.text, BODY_EDIT, p.text, p);
                        if !highlights.is_empty() {
                            content = content.text_highlights(highlights);
                        }
                        content = paint_find(content, &item.text.text, &mut find_paint, p);
                        let mut content = content
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .copy_prefix(format!("{}- ", "  ".repeat(item.depth as usize)));
                        if !markers.is_empty() {
                            content = marker_tint(content, markers, p);
                        }
                        item_col = item_col.child(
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
                                .child(content),
                        );
                        list = list.child(item_col);
                    }
                    out = out.child(list);
                }
            }
            Block::Numbered(items) => {
                let texts: Vec<String> = items.iter().map(|item| item.text.text.clone()).collect();
                let item_markers = sharing::body_block_markers(session, &texts, body, p);
                if item_markers.iter().all(Vec::is_empty) && find_paint.is_none() {
                    out = out.child(render_block(s, block, p, index, &mut find_paint).key(key));
                } else {
                    let mut list = col().key(key).w_full().gap(5.0);
                    for (item_index, item) in items.iter().enumerate() {
                        let markers = &item_markers[item_index];
                        let depth = item.depth as f32 * 16.0;
                        let mut item_col = col()
                            .key(format!("preview-block-{index}-item-{item_index}"))
                            .w_full()
                            .gap(0.0)
                            .pl(depth);
                        if !markers.is_empty() {
                            item_col = item_col.child(marker_flags(markers, p, Some(30.0 + depth)));
                        }
                        let highlights =
                            sharing::inline_body_highlights(session, body, &item.text.text, p);
                        let mut content = inline_el(&item.text, BODY_EDIT, p.text, p);
                        if !highlights.is_empty() {
                            content = content.text_highlights(highlights);
                        }
                        content = paint_find(content, &item.text.text, &mut find_paint, p);
                        let mut content = content.grow(1.0).shrink().min_w(0.0).copy_prefix(
                            format!("{}{}. ", "  ".repeat(item.depth as usize), item.number),
                        );
                        if !markers.is_empty() {
                            content = marker_tint(content, markers, p);
                        }
                        item_col = item_col.child(
                            row()
                                .w_full()
                                .gap(8.0)
                                .child(
                                    text(format!("{}.", item.number))
                                        .font(BODY_EDIT)
                                        .color(p.text_tertiary)
                                        .w(22.0),
                                )
                                .child(content),
                        );
                        list = list.child(item_col);
                    }
                    out = out.child(list);
                }
            }
            Block::Checklist(items) => {
                let texts: Vec<String> = items.iter().map(|item| item.text.text.clone()).collect();
                let item_markers = sharing::body_block_markers(session, &texts, body, p);
                if item_markers.iter().all(Vec::is_empty) && find_paint.is_none() {
                    out = out.child(render_block(s, block, p, index, &mut find_paint).key(key));
                } else {
                    let mut list = col().key(key).w_full().gap(6.0);
                    for (item_index, item) in items.iter().enumerate() {
                        let markers = &item_markers[item_index];
                        let depth = item.depth as f32 * 16.0;
                        let mut item_col = col()
                            .key(format!("preview-block-{index}-item-{item_index}"))
                            .w_full()
                            .gap(0.0)
                            .pl(depth);
                        if !markers.is_empty() {
                            item_col = item_col.child(marker_flags(markers, p, Some(24.0 + depth)));
                        }
                        let highlights =
                            sharing::inline_body_highlights(session, body, &item.text.text, p);
                        let mut content = inline_el(
                            &item.text,
                            BODY_EDIT,
                            if item.done { p.text_secondary } else { p.text },
                            p,
                        );
                        if !highlights.is_empty() {
                            content = content.text_highlights(highlights);
                        }
                        content = paint_find(content, &item.text.text, &mut find_paint, p);
                        let mut content =
                            content.grow(1.0).shrink().min_w(0.0).copy_prefix(format!(
                                "{}{}",
                                "  ".repeat(item.depth as usize),
                                if item.done { "- [x] " } else { "- [ ] " }
                            ));
                        if !markers.is_empty() {
                            content = marker_tint(content, markers, p);
                        }
                        item_col = item_col.child(
                            row()
                                .w_full()
                                .gap(10.0)
                                .child(check_visual(item.done, p).mt(3.5))
                                .child(content),
                        );
                        list = list.child(item_col);
                    }
                    out = out.child(list);
                }
            }
            _ => {
                let text = block_plain_text(block);
                let markers =
                    sharing::body_block_markers(session, std::slice::from_ref(&text), body, p);
                let rendered = render_block(s, block, p, index, &mut find_paint);
                if markers.first().is_none_or(Vec::is_empty) {
                    out = out.child(rendered.key(key));
                } else {
                    let highlights = sharing::inline_body_highlights(session, body, &text, p);
                    let rendered = if highlights.is_empty() {
                        rendered
                    } else {
                        rendered.text_highlights(highlights)
                    };
                    let active = &markers[0];
                    out = out.child(
                        col()
                            .key(key)
                            .w_full()
                            .child(marker_flags(active, p, None))
                            .child(marker_tint(rendered, active, p).w_full()),
                    );
                }
            }
        }
    }
    out
}

fn marker_flags(markers: &[sharing::BlockMarker], p: &Palette, indent: Option<f32>) -> El {
    let _ = p;
    let mut flags = row().w_full().gap(5.0).flex_wrap().pb(3.0);
    if let Some(indent) = indent {
        flags = flags.pl(indent);
    }
    for marker in markers {
        flags = flags.child(
            row()
                .key(marker.key.clone())
                .h(19.0)
                .px(7.0)
                .center_y()
                .radius(6.0)
                .fill(marker.color)
                .child(
                    text(marker.name.clone())
                        .font(TextStyle::new(11.0, 600.0))
                        .color(Color::WHITE),
                ),
        );
    }
    flags
}

fn marker_tint(content: El, markers: &[sharing::BlockMarker], p: &Palette) -> El {
    let rail = markers[0].color;
    col()
        .border_sides([0.0, 0.0, 0.0, 2.5], rail)
        .pl(10.0)
        .pr(6.0)
        .py(2.0)
        .radius(6.0)
        .fill(rail.alpha(if p.dark { 0.07 } else { 0.055 }))
        .child(content)
}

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
        .role("group")
        .w_full()
        .h(40.0)
        .px(6.0)
        .center_y()
        .radius(11.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(
            row()
                .gap(1.0)
                .center_y()
                .child(format_button(FormatAction::Bold, p))
                .child(format_button(FormatAction::Italic, p))
                .child(format_button(FormatAction::Code, p))
                .child(format_separator(p))
                .child(format_button(FormatAction::Heading1, p))
                .child(format_button(FormatAction::Heading2, p))
                .child(format_button(FormatAction::Heading3, p))
                .child(format_button(FormatAction::Quote, p))
                .child(format_button(FormatAction::CodeBlock, p))
                .child(format_separator(p))
                .child(format_button(FormatAction::Bullet, p))
                .child(format_button(FormatAction::Numbered, p))
                .child(format_button(FormatAction::Checklist, p)),
        )
        .child(el().grow(1.0))
        .child(format_separator(p))
        .child(
            icon_button(
                "note-attach",
                "Insert image or file",
                Icon::Paperclip,
                32.0,
                16.0,
                p.text_secondary,
                p,
            )
            .on_press(|_s: &mut State, tx: &mut Tx| {
                let opts = rune::FileDialogOptions {
                    title: "Attach files to this page".into(),
                    filters: vec![
                        (
                            "Images".into(),
                            vec![
                                "png".into(),
                                "jpg".into(),
                                "jpeg".into(),
                                "gif".into(),
                                "webp".into(),
                            ],
                        ),
                        (
                            "Files".into(),
                            vec!["pdf".into(), "txt".into(), "md".into(), "zip".into()],
                        ),
                    ],
                    ..Default::default()
                };
                tx.pick_files(opts, |s: &mut State, res, _| {
                    if let Ok(Some(handles)) = res {
                        s.attach_handles(&handles);
                    }
                });
            }),
        )
        .child(format_shortcuts_button(p))
}

fn format_separator(p: &Palette) -> El {
    el().w(1.0).h(18.0).fill(p.border).ml(4.0).mr(4.0)
}

fn format_button(action: FormatAction, p: &Palette) -> El {
    let label = action.label();
    let hint = action.shortcut();
    el().key(action.key())
        .role("button")
        .label(label)
        .description(format!("{label} ({hint})"))
        .shortcut_hint(hint)
        .help(format!("{label} — {hint}"))
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .size(30.0, 30.0)
        .center()
        .radius(7.0)
        .hover_fill(p.panel_hover)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .press_scale(0.94)
        .child(format_glyph(action, p))
        .on_press(move |s: &mut State, tx: &mut Tx| s.apply_format(action, tx))
}

fn format_shortcuts_button(p: &Palette) -> El {
    row()
        .key("fmt-shortcuts")
        .role("button")
        .label("Formatting shortcuts")
        .description("Formatting shortcuts")
        .help("See all formatting shortcuts")
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(7.0)
        .hover_fill(p.panel_hover)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .child(icon(Icon::Keyboard, 15.0, p.text_secondary))
        .child(text("Shortcuts").font(LABEL).color(p.text_secondary))
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.format_shortcuts_open = !s.format_shortcuts_open;
            tx.instant();
        })
}

fn format_glyph(action: FormatAction, p: &Palette) -> El {
    match action {
        FormatAction::Bold => text("B").font(TextStyle::new(14.0, 700.0)).color(p.text),
        FormatAction::Italic => text("I")
            .font(TextStyle::new(14.0, 600.0).italic())
            .color(p.text),
        FormatAction::Code => text("<>").font(MONO_SMALL).color(p.text),
        FormatAction::CodeBlock => text("{ }").font(MONO_SMALL).color(p.text),
        FormatAction::Heading1 => text("H1").font(TextStyle::new(12.5, 700.0)).color(p.text),
        FormatAction::Heading2 => text("H2").font(TextStyle::new(12.5, 600.0)).color(p.text),
        FormatAction::Heading3 => text("H3").font(TextStyle::new(12.5, 500.0)).color(p.text),
        FormatAction::Bullet => icon(Icon::ListBullet, 15.0, p.text),
        FormatAction::Numbered => icon(Icon::ListNumbered, 15.0, p.text),
        FormatAction::Checklist => icon(Icon::Checklist, 15.0, p.text),
        FormatAction::Quote => text("“").font(TextStyle::new(19.0, 700.0)).color(p.text),
    }
}

fn shortcut_row(action: FormatAction, p: &Palette) -> El {
    row()
        .key(format!(
            "fmt-shortcut-{}",
            action.key().trim_start_matches("fmt-")
        ))
        .w_full()
        .h(26.0)
        .gap(8.0)
        .center_y()
        .child(
            el().size(18.0, 18.0)
                .center()
                .child(format_glyph(action, p)),
        )
        .child(
            text(action.label())
                .font(LABEL)
                .color(p.text)
                .grow(1.0)
                .truncate(),
        )
        .child(kbd_chip(action.shortcut(), p))
}

fn shortcut_group(title: &str, actions: &[FormatAction], p: &Palette) -> El {
    let mut group = col().w_full().gap(3.0).child(section_label(title, p));
    for action in actions {
        group = group.child(shortcut_row(*action, p));
    }
    group
}

/// Invisible press catcher behind the formatting shortcuts sheet.
pub(crate) fn format_shortcuts_backdrop(p: &Palette) -> El {
    let _ = p;
    el().key("format-shortcuts-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.001))
        .on_press(|s: &mut State| s.format_shortcuts_open = false)
}

/// Anchored cheat sheet for every formatting style and its shortcut.
pub(crate) fn format_shortcuts_overlay(_s: &State, p: &Palette) -> El {
    let left = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(12.0)
        .child(shortcut_group(
            "Text",
            &[FormatAction::Bold, FormatAction::Italic, FormatAction::Code],
            p,
        ))
        .child(shortcut_group(
            "Lists",
            &[
                FormatAction::Bullet,
                FormatAction::Numbered,
                FormatAction::Checklist,
            ],
            p,
        ));
    let right = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(12.0)
        .child(shortcut_group(
            "Blocks",
            &[
                FormatAction::Heading1,
                FormatAction::Heading2,
                FormatAction::Heading3,
                FormatAction::Quote,
                FormatAction::CodeBlock,
            ],
            p,
        ));
    col()
        .key("format-shortcuts-panel")
        .role("dialog")
        .label("Formatting shortcuts")
        .w(500.0)
        .padding(16.0)
        .gap(12.0)
        .radius(14.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(16.0, 40.0, p.shadow)
        .anchored_fit("fmt-shortcuts", Side::Bottom, Align::End, 8.0)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(text("Formatting shortcuts").font(H3).color(p.text))
                .child(
                    icon_button(
                        "format-shortcuts-close",
                        "Close formatting shortcuts",
                        Icon::Close,
                        26.0,
                        13.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.format_shortcuts_open = false),
                ),
        )
        .child(divider(p))
        .child(row().w_full().gap(20.0).child(left).child(right))
        .child(
            text("Select text, then pick a style or press its shortcut. Ctrl also works as Cmd.")
                .font(CAPTION)
                .color(p.text_tertiary)
                .wrap(),
        )
}

fn render_block(
    s: &State,
    block: &Block,
    p: &Palette,
    block_index: usize,
    find: &mut Option<FindPaint>,
) -> El {
    match block {
        Block::Heading { level, text: inl } => {
            let (style, top) = match level {
                1 => (H1, 10.0),
                2 => (H2, 6.0),
                3 => (H3, 4.0),
                4 => (H4, 4.0),
                5 => (H5, 3.0),
                _ => (H6, 3.0),
            };
            paint_find(inline_el(inl, style, p.text, p), &inl.text, find, p)
                .mt(top)
                .copy_breaks(2, 2)
        }
        Block::Paragraph(inl) => {
            paint_find(inline_el(inl, BODY_EDIT, p.text, p), &inl.text, find, p).copy_breaks(2, 2)
        }
        Block::Bullet(items) => {
            let mut list = col().w_full().gap(5.0);
            for (item_index, item) in items.iter().enumerate() {
                list = list.child(
                    row()
                        .key(format!("list-{block_index}-item-{item_index}"))
                        .w_full()
                        .gap(10.0)
                        .pl(item.depth as f32 * 16.0)
                        .child(
                            el().size(5.0, 5.0)
                                .radius(2.5)
                                .fill(p.text_tertiary)
                                .mt(9.0)
                                .ml(3.0),
                        )
                        .child(
                            inline_el(&item.text, BODY_EDIT, p.text, p)
                                .key(format!("list-{block_index}-text-{item_index}"))
                                .grow(1.0)
                                .shrink()
                                .copy_prefix(format!("{}- ", "  ".repeat(item.depth as usize))),
                        ),
                );
            }
            list
        }
        Block::Numbered(items) => {
            let mut list = col().w_full().gap(5.0);
            for (item_index, item) in items.iter().enumerate() {
                list = list.child(
                    row()
                        .key(format!("list-{block_index}-item-{item_index}"))
                        .w_full()
                        .gap(8.0)
                        .pl(item.depth as f32 * 16.0)
                        .child(
                            text(format!("{}.", item.number))
                                .font(BODY_EDIT)
                                .color(p.text_tertiary)
                                .w(22.0),
                        )
                        .child(
                            inline_el(&item.text, BODY_EDIT, p.text, p)
                                .key(format!("list-{block_index}-text-{item_index}"))
                                .grow(1.0)
                                .shrink()
                                .copy_prefix(format!(
                                    "{}{}. ",
                                    "  ".repeat(item.depth as usize),
                                    item.number
                                )),
                        ),
                );
            }
            list
        }
        Block::Checklist(items) => {
            let mut list = col().w_full().gap(6.0);
            for (item_index, item) in items.iter().enumerate() {
                list = list.child(
                    row()
                        .key(format!("list-{block_index}-item-{item_index}"))
                        .w_full()
                        .gap(10.0)
                        .pl(item.depth as f32 * 16.0)
                        .child(check_visual(item.done, p).mt(3.5))
                        .child(
                            inline_el(
                                &item.text,
                                BODY_EDIT,
                                if item.done { p.text_secondary } else { p.text },
                                p,
                            )
                            .key(format!("list-{block_index}-text-{item_index}"))
                            .grow(1.0)
                            .shrink()
                            .copy_prefix(format!(
                                "{}{}",
                                "  ".repeat(item.depth as usize),
                                if item.done { "- [x] " } else { "- [ ] " }
                            )),
                        ),
                );
            }
            list
        }
        Block::Quote(inl) => col()
            .w_full()
            .border_sides([0.0, 0.0, 0.0, 3.0], p.quote_bar)
            .pl(14.0)
            .py(3.0)
            .child(
                paint_find(
                    inline_el(inl, QUOTE_TEXT, p.text_secondary, p),
                    &inl.text,
                    find,
                    p,
                )
                .copy_breaks(2, 2),
            ),
        Block::Code { language, code } => {
            render_code_block(language.as_deref(), code, block_index, p, find)
        }
        Block::Table {
            headers,
            rows,
            aligns,
        } => render_table(headers, rows, aligns, p, block_index, find),
        Block::Rule => el().w_full().h(1.0).fill(p.border).my(6.0),
        Block::Image { alt, attachment_id } => render_attachment_image(s, alt, attachment_id, p),
    }
}

fn syntax_color(kind: HighlightKind, p: &Palette) -> Color {
    match kind {
        HighlightKind::Keyword => p.syntax_keyword,
        HighlightKind::String => p.syntax_string,
        HighlightKind::Number => p.syntax_number,
        HighlightKind::Comment => p.syntax_comment,
        HighlightKind::Function => p.syntax_function,
        HighlightKind::Type => p.syntax_type,
        HighlightKind::Tag => p.syntax_tag,
        HighlightKind::Attribute => p.syntax_attribute,
        HighlightKind::Operator => p.text_secondary,
    }
}

fn render_code_block(
    language: Option<&str>,
    code: &str,
    block_index: usize,
    p: &Palette,
    find: &mut Option<FindPaint>,
) -> El {
    let label = highlight::language_label(language).unwrap_or_else(|| "Code".to_string());
    let highlighted = highlight::highlight(code, language);
    let mut body = col().w_full().gap(0.0).px(14.0).pt(10.0).pb(12.0);
    let mut line_start = 0usize;
    let lines: Vec<&str> = code.split('\n').collect();
    for (line_index, line) in lines.iter().enumerate() {
        let line_end = line_start + line.len();
        let mut spans: Vec<Span> = Vec::new();
        for token in &highlighted {
            let start = token.start.max(line_start);
            let end = token.end.min(line_end);
            if end > start {
                spans.push(
                    Span::new(start - line_start, end - line_start)
                        .color(syntax_color(token.kind, p)),
                );
            }
        }
        let code_el = if spans.is_empty() {
            if line.is_empty() {
                text(" ").font(MONO).color(p.text)
            } else {
                text((*line).to_string())
                    .font(MONO)
                    .color(p.text)
                    .wrap()
                    .selectable(true)
                    .selection_color(p.accent_soft)
            }
        } else {
            rich((*line).to_string(), spans)
                .font(MONO)
                .color(p.text)
                .wrap()
                .selectable(true)
                .selection_color(p.accent_soft)
        };
        let code_el = paint_find(code_el, line, find, p);
        let line_number = text(format!("{:>2}", line_index + 1))
            .font(MONO_SMALL)
            .color(p.text_tertiary)
            .w(22.0)
            .align(Align::End);
        body = body.child(
            row()
                .key(format!("code-{block_index}-line-{line_index}"))
                .w_full()
                .gap(12.0)
                .items_start()
                .child(line_number)
                .child(el().grow(1.0).shrink().min_w(0.0).child(code_el)),
        );
        line_start = line_end + 1;
    }
    let copy_text = code.to_string();
    let header = row()
        .w_full()
        .h(32.0)
        .px(12.0)
        .gap(7.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(el().size(5.0, 5.0).radius(2.5).fill(p.text_tertiary))
        .child(
            text(label.to_uppercase())
                .key(format!("code-lang-{block_index}"))
                .font(SECTION)
                .color(p.text_tertiary),
        )
        .child(el().grow(1.0))
        .child(
            el().key(format!("code-copy-{block_index}"))
                .role("button")
                .label("Copy code")
                .focusable(true)
                .focus_on_press()
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(22.0)
                .px(7.0)
                .center_y()
                .radius(5.0)
                .hover_fill(p.subtle)
                .press_fill(p.panel_press)
                .motion(motion::SNAPPY)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    tx.copy(copy_text.clone());
                    s.toast("Code copied");
                })
                .child(text("Copy").font(CAPTION).color(p.text_secondary)),
        );
    col()
        .key(format!("code-block-{block_index}"))
        .role("group")
        .label(format!("{label} code snippet"))
        .w_full()
        .fill(p.code_bg)
        .border(1.0, p.border)
        .radius(10.0)
        .child(header)
        .child(body)
}

fn table_align(align: TableAlign) -> Align {
    match align {
        TableAlign::Left => Align::Start,
        TableAlign::Center => Align::Center,
        TableAlign::Right => Align::End,
    }
}

fn table_row(
    cells: &[Inline],
    columns: usize,
    aligns: &[TableAlign],
    row_index: usize,
    p: &Palette,
    block_index: usize,
    find: &mut Option<FindPaint>,
) -> El {
    let header = row_index == 0;
    let mut output = row()
        .key(format!("table-{block_index}-row-{row_index}"))
        .role("row")
        .w_full()
        .gap(0.0);
    if header {
        output = output.fill(p.panel);
    }
    output = output.border_sides([0.0, 0.0, 1.0, 0.0], p.border);
    for column in 0..columns {
        let align = table_align(*aligns.get(column).unwrap_or(&TableAlign::Left));
        let content = if let Some(inline) = cells.get(column) {
            let style = if header {
                TextStyle::new(12.0, 600.0)
            } else {
                BODY_MD
            };
            paint_find(inline_el(inline, style, p.text, p), &inline.text, find, p)
        } else {
            text(" ").font(BODY_MD).color(p.text)
        };
        let mut cell = col()
            .key(format!("table-{block_index}-cell-{row_index}-{column}"))
            .role(if header { "columnheader" } else { "cell" })
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .px(11.0)
            .py(if header { 8.0 } else { 7.0 })
            .child(content.align(align));
        if column + 1 < columns {
            cell = cell.border_sides([0.0, 1.0, 0.0, 0.0], p.border);
        }
        output = output.child(cell);
    }
    output
}

fn render_table(
    headers: &[Inline],
    rows: &[Vec<Inline>],
    aligns: &[TableAlign],
    p: &Palette,
    block_index: usize,
    find: &mut Option<FindPaint>,
) -> El {
    let columns = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);
    let mut normalized_aligns = aligns.to_vec();
    normalized_aligns.resize(columns, TableAlign::Left);
    let mut table = col()
        .key(format!("table-{block_index}"))
        .role("table")
        .label(format!("Table with {columns} columns"))
        .w_full()
        .gap(0.0)
        .border_sides([1.0, 0.0, 1.0, 0.0], p.border_strong)
        .child(table_row(
            headers,
            columns,
            &normalized_aligns,
            0,
            p,
            block_index,
            find,
        ));
    for (row_index, cells) in rows.iter().enumerate() {
        table = table.child(table_row(
            cells,
            columns,
            &normalized_aligns,
            row_index + 1,
            p,
            block_index,
            find,
        ));
    }
    table
}

fn render_attachment_image(s: &State, alt: &str, id: &str, p: &Palette) -> El {
    let meta = s.store.attachments.get(id);
    let name = meta
        .map(|m| m.name.clone())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| {
            if alt.trim().is_empty() {
                "Image".to_string()
            } else {
                alt.to_string()
            }
        });
    let image = s.attachment_images.get(id);
    if let Some(image) = image
        && let Some([w, h]) = image.size()
        && w > 0
        && h > 0
    {
        let ratio = w as f32 / h as f32;
        return el()
            .key(format!("note-image-{id}"))
            .role("img")
            .label(if alt.trim().is_empty() {
                name.clone()
            } else {
                alt.to_string()
            })
            .w_full()
            .max_w(520.0)
            .aspect_fit(ratio)
            .max_h(420.0)
            .radius(12.0)
            .border(1.0, p.border)
            .fill(p.panel)
            .pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    let is_image = meta.is_none_or(|m| crate::attachments::is_image_mime(&m.mime));
    let kind = if is_image { Icon::Image } else { Icon::File };
    let hint = match (meta, image) {
        (Some(_), Some(_)) => "Decoding image…".to_string(),
        (Some(meta), None) if is_image => format!("Image · {:.1} KB", meta.size as f32 / 1024.0),
        (Some(_), None) => "File attachment".to_string(),
        (None, _) if is_image => "Image attachment · not available on this device yet".to_string(),
        (None, _) => "File attachment".to_string(),
    };
    row()
        .key(format!("note-image-{id}"))
        .role("img")
        .label(name.clone())
        .w_full()
        .gap(11.0)
        .center_y()
        .px(12.0)
        .py(11.0)
        .radius(11.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(
            el().size(38.0, 38.0)
                .center()
                .radius(10.0)
                .fill(p.subtle)
                .child(icon(kind, 18.0, p.text_secondary)),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(text(name).font(LABEL).color(p.text).truncate())
                .child(text(hint).font(CAPTION).color(p.text_tertiary).truncate()),
        )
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
    for span in &inl.spans {
        if span.strike {
            let (start, end) = (span.start.min(len), span.end.min(len));
            if start < end && inl.text.is_char_boundary(start) && inl.text.is_char_boundary(end) {
                el = el.strike(start, end, None);
            }
        }
    }
    el
}

/// Small helper used by the alarms page header (kept here so the time formatting lives with notes' meta).
pub fn clock_text(hour: u8, minute: u8) -> String {
    format_time_hm(hour, minute)
}

trait ChildMaybe {
    fn child_maybe(self, child: Option<El>) -> Self;
}
impl ChildMaybe for El {
    fn child_maybe(self, child: Option<El>) -> Self {
        match child {
            Some(child) => self.child(child),
            None => self,
        }
    }
}

pub fn note_menu_backdrop(p: &Palette) -> El {
    let _ = p;
    el().key("note-menu-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.001))
        .on_press(|s: &mut State| s.close_note_menu())
}

fn note_menu_item(key: &str, label: &str, kind: Icon, p: &Palette) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(34.0)
        .px(9.0)
        .gap(9.0)
        .center_y()
        .radius(7.0)
        .hover_fill(p.subtle)
        .press_fill(p.panel_press)
        .child(icon(kind, 15.0, p.text_secondary))
        .child(text(label).font(LABEL).color(p.text))
}

pub fn note_menu_overlay(_s: &State, p: &Palette) -> El {
    use crate::app::{ExportKind, State};
    col()
        .key("note-export-menu")
        .role("menu")
        .label("Export page")
        .w(236.0)
        .padding(7.0)
        .gap(2.0)
        .radius(12.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(16.0, 40.0, p.shadow)
        .anchored_fit("note-export", Side::Bottom, Align::End, 6.0)
        .child(
            text("Export page")
                .font(CAPTION)
                .color(p.text_tertiary)
                .px(9.0)
                .py(5.0),
        )
        .child(
            note_menu_item("note-copy-markdown", "Copy as Markdown", Icon::File, p)
                .on_press(|s: &mut State, tx: &mut Tx| s.copy_current_markdown(tx)),
        )
        .child(
            note_menu_item("note-export-md", "Export Markdown…", Icon::Download, p)
                .on_press(|s: &mut State, tx: &mut Tx| s.export_current(ExportKind::Markdown, tx)),
        )
        .child(
            note_menu_item(
                "note-export-zip",
                "Export bundle (.zip)…",
                Icon::Paperclip,
                p,
            )
            .on_press(|s: &mut State, tx: &mut Tx| s.export_current(ExportKind::BundleZip, tx)),
        )
        .child(
            note_menu_item("note-export-pdf", "Export PDF…", Icon::Download, p)
                .on_press(|s: &mut State, tx: &mut Tx| s.export_current(ExportKind::Pdf, tx)),
        )
}
