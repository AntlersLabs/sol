//! Comments drawer, @mention picker and notification ledger overlays.

use chrono::{Local, TimeZone};
use rune::tok::{TextStyle, motion};
use rune::{
    Align, Color, Cursor, El, Key, KeyEvent, ScrollSpec, Side, Tx, col, el, row, text, text_input,
};

use crate::app::State;
use crate::icons::{Icon, icon};
use crate::model::format_updated;
use crate::sync;
use crate::theme::*;
use crate::views::sharing::user_color;
use crate::widgets::*;

const FLAG_STYLE: TextStyle = TextStyle::new(10.5, 600.0);
const MICRO: TextStyle = TextStyle::new(10.0, 600.0).tracking(0.55);
const TITLE_READ: TextStyle = TextStyle::new(13.0, 500.0);
const TITLE_UNREAD: TextStyle = TextStyle::new(13.0, 600.0);

fn author_name(name: &str, email: &str) -> String {
    if name.trim().is_empty() {
        email.trim().to_string()
    } else {
        name.trim().to_string()
    }
}

/// The same flat coloured name flag used on live collaborator cursors and field markers.
fn author_flag(id: i64, name: &str, email: &str, p: &Palette) -> El {
    let _ = p;
    row()
        .h(19.0)
        .px(7.0)
        .center_y()
        .radius(5.0)
        .fill(user_color(id, p))
        .child(
            text(author_name(name, email))
                .font(FLAG_STYLE)
                .color(Color::WHITE)
                .max_w(176.0)
                .truncate(),
        )
}

/// Quiet tracked micro-action used in comment headers and the notification ledger.
fn micro_action(key: String, label: &str, tint: Color, p: &Palette) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(22.0)
        .px(4.0)
        .center_y()
        .radius(4.0)
        .hover_fill(p.subtle)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .child(text(label.to_uppercase()).font(MICRO).color(tint))
}

/// Underlined index tab used by both comments and notification filters.
fn underline_tab(
    key: &'static str,
    label: &'static str,
    count: Option<usize>,
    active: bool,
    p: &Palette,
) -> El {
    let accessible = match count {
        Some(count) => format!("{label} ({count})"),
        None => label.to_string(),
    };
    let mut tab = el()
        .key(key)
        .role("button")
        .label(accessible)
        .a11y_selected(active)
        .focus_selected(active)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(32.0)
        .px(0.0)
        .pr(14.0)
        .gap(5.0)
        .center_y()
        .border_sides(
            [0.0, 0.0, if active { 2.0 } else { 0.0 }, 0.0],
            if active { p.accent } else { Color::TRANSPARENT },
        )
        .child(
            text(label)
                .font(if active {
                    TextStyle::new(11.0, 600.0).tracking(0.55)
                } else {
                    TextStyle::new(11.0, 500.0).tracking(0.55)
                })
                .color(if active { p.text } else { p.text_tertiary }),
        );
    if let Some(count) = count {
        tab = tab.child(text(count.to_string()).font(CAPTION).color(if active {
            p.accent
        } else {
            p.text_tertiary
        }));
    }
    tab
}

pub fn comments_backdrop(p: &Palette) -> El {
    modal_backdrop("comments-backdrop", p).on_press(|s: &mut State| s.close_comments())
}

fn render_comment(
    s: &State,
    c: &sync::CommentRecord,
    can_edit: bool,
    is_owner: bool,
    is_reply: bool,
    p: &Palette,
) -> El {
    let now = s.now_ms();
    let my_id = s.sync.data.session.as_ref().map(|s| s.user.id);
    let is_mine = my_id == Some(c.author_user_id);
    let editing = s
        .social
        .editing_comment
        .as_ref()
        .is_some_and(|(id, _)| *id == c.id);
    let busy = s.social.comment_busy_id == Some(c.id);
    let resolved = c.resolved && !is_reply;
    let rail = if resolved {
        p.success
    } else {
        user_color(c.author_user_id, p)
    };
    let cid = c.id;

    let mut actions = row()
        .key(format!("comment-actions-{}", c.id))
        .gap(6.0)
        .center_y();
    if can_edit && !editing {
        actions = actions.child(
            micro_action(
                format!("comment-reply-{}", c.id),
                "Reply",
                p.text_tertiary,
                p,
            )
            .on_press({
                move |s: &mut State, tx: &mut Tx| {
                    s.start_comment_reply(cid);
                    tx.focus("comment-input", false);
                }
            }),
        );
    }
    if is_owner && !is_reply {
        actions = actions.child(
            micro_action(
                format!("comment-resolve-{}", c.id),
                if resolved { "Reopen" } else { "Resolve" },
                p.accent,
                p,
            )
            .on_press(move |s: &mut State| s.comment_set_resolved(cid, !resolved)),
        );
    }
    if can_edit && is_mine && !editing {
        actions = actions.child(
            micro_action(format!("comment-edit-{}", c.id), "Edit", p.text_tertiary, p)
                .on_press(move |s: &mut State| s.comment_begin_edit(cid)),
        );
    }
    if (is_owner || (can_edit && is_mine)) && !editing {
        actions = actions.child(
            micro_action(format!("comment-delete-{}", c.id), "Delete", p.danger, p)
                .on_press(move |s: &mut State| s.comment_delete(cid)),
        );
    }

    let mut inner = col().w_full().gap(6.0);
    inner = inner.child(
        row()
            .key(format!("comment-head-{}", c.id))
            .w_full()
            .gap(8.0)
            .center_y()
            .child(author_flag(
                c.author_user_id,
                &c.author_name,
                &c.author_email,
                p,
            ))
            .child(
                text(format_updated(c.created_at_ms.max(c.updated_at_ms), now))
                    .font(CAPTION)
                    .color(p.text_tertiary),
            )
            .child(el().grow(1.0))
            .child(actions),
    );
    if let Some(quote) = &c.quote
        && !quote.trim().is_empty()
    {
        inner = inner.child(
            col()
                .key(format!("comment-quote-{}", c.id))
                .w_full()
                .border_sides([0.0, 0.0, 0.0, 1.5], rail.alpha(0.65))
                .pl(8.0)
                .py(1.0)
                .child(
                    text(quote.trim().chars().take(180).collect::<String>())
                        .font(BODY_MD)
                        .color(p.text_secondary)
                        .wrap(),
                ),
        );
    }
    if resolved {
        inner = inner.child(
            row()
                .w_full()
                .gap(4.0)
                .center_y()
                .child(icon(Icon::Check, 11.0, p.success))
                .child(
                    text(format!(
                        "Resolved{}",
                        c.resolved_by_name
                            .as_deref()
                            .map(|n| format!(" by {n}"))
                            .unwrap_or_default()
                    ))
                    .font(CAPTION)
                    .color(p.success),
                ),
        );
    }
    if editing {
        if let Some((_, edit)) = &s.social.editing_comment {
            let field = text_input(edit, BODY_MD)
                .key("comment-edit-input")
                .label("Edit comment")
                .color(p.text)
                .fill(p.canvas)
                .border(0.0, Color::TRANSPARENT)
                .caret(p.accent, p.accent_soft)
                .px(0.0)
                .py(4.0)
                .min_h(54.0)
                .w_full()
                .on_edit_opt(|s: &mut State| s.social.editing_comment.as_mut().map(|(_, e)| e));
            inner = inner
                .child(
                    col()
                        .w_full()
                        .border_sides([0.0, 0.0, 1.0, 0.0], p.accent)
                        .child(field),
                )
                .child(
                    row()
                        .key(format!("comment-edit-actions-{}", c.id))
                        .w_full()
                        .gap(4.0)
                        .justify_end()
                        .child(
                            micro_action(
                                "comment-edit-cancel".into(),
                                "Cancel",
                                p.text_tertiary,
                                p,
                            )
                            .on_press(|s: &mut State| s.comment_cancel_edit()),
                        )
                        .child(
                            micro_action("comment-edit-save".into(), "Save", p.accent, p)
                                .on_press(|s: &mut State| s.comment_commit_edit()),
                        ),
                );
        }
    } else {
        inner = inner.child(
            text(c.body.clone())
                .key(format!("comment-body-{}", c.id))
                .font(BODY_MD)
                .color(if resolved { p.text_secondary } else { p.text })
                .wrap()
                .selectable(true)
                .selection_color(p.accent_soft),
        );
    }

    let mut item = col()
        .key(format!(
            "comment-{}-{}",
            if is_reply { "reply" } else { "item" },
            c.id
        ))
        .w_full()
        .pb(11.0)
        .pt(if is_reply { 6.0 } else { 0.0 })
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            col()
                .w_full()
                .gap(6.0)
                .border_sides([0.0, 0.0, 0.0, 2.0], rail)
                .pl(11.0)
                .pr(1.0)
                .py(1.0)
                .child(inner),
        );
    if busy {
        item = item.opacity(0.55);
    }
    item
}

pub fn comments_overlay(s: &State, p: &Palette) -> El {
    let signed_in = s.sync.data.signed_in();
    let ctx = s.comment_context();
    let page_title = if let Some(key) = &s.selected_shared {
        s.shared
            .workspace
            .with_me
            .pages
            .iter()
            .find(|pg| pg.owner_user_id == key.owner_user_id && pg.page_id == key.page_id)
            .map(|pg| pg.title.clone())
            .or_else(|| s.shared.draft.as_ref().map(|d| d.title.text.clone()))
            .unwrap_or_else(|| "Shared page".into())
    } else {
        s.selected_note
            .and_then(|id| s.store.note(id))
            .map(|n| {
                if n.title.trim().is_empty() {
                    "Untitled".to_string()
                } else {
                    n.title.clone()
                }
            })
            .unwrap_or_else(|| "Page".into())
    };
    let mut body = col()
        .key("comments-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(10.0);

    if !signed_in {
        body = body.child(
            col()
                .w_full()
                .gap(8.0)
                .items_start()
                .py(28.0)
                .child(icon(Icon::Comment, 18.0, p.text_tertiary))
                .child(text("Sign in to join the conversation").font(H3).color(p.text))
                .child(
                    text("Comments and @mentions work with Ocean accounts. Sign in from Account, then reopen this page's comments.")
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .wrap()
                        .max_w(280.0),
                ),
        );
    } else if ctx.is_none() {
        body = body.child(
            col()
                .key("comments-not-synced")
                .w_full()
                .items_start()
                .gap(8.0)
                .py(28.0)
                .child(icon(Icon::Comment, 18.0, p.text_tertiary))
                .child(text("Comments start after this page syncs").font(H3).color(p.text))
                .child(
                    text("Once this page has an Ocean sync id, its comment threads and @mentions live here.")
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .wrap()
                        .max_w(280.0),
                )
                .child(
                    micro_action("comments-sync-now".into(), "Sync now", p.accent, p)
                        .on_press(|s: &mut State| s.sync_now()),
                ),
        );
    } else {
        let ctx = ctx.unwrap();
        let all_top: Vec<&sync::CommentRecord> = s
            .social
            .comments
            .iter()
            .filter(|c| c.parent_comment_id.is_none())
            .collect();
        let open_count = all_top.iter().filter(|c| !c.resolved).count();
        let resolved_count = all_top.iter().filter(|c| c.resolved).count();
        let filter_resolved = s.social.filter_resolved;
        let mut threads: Vec<&sync::CommentRecord> = all_top
            .into_iter()
            .filter(|c| c.resolved == filter_resolved)
            .collect();
        threads.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms).then(b.id.cmp(&a.id)));

        let open_tab = underline_tab(
            "comments-filter-open",
            "Open",
            Some(open_count),
            !filter_resolved,
            p,
        )
        .on_press(|s: &mut State| s.social.filter_resolved = false);
        let resolved_tab = underline_tab(
            "comments-filter-resolved",
            "Resolved",
            Some(resolved_count),
            filter_resolved,
            p,
        )
        .on_press(|s: &mut State| s.social.filter_resolved = true);
        let filters = row()
            .key("comments-filters")
            .w_full()
            .gap(2.0)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
            .child(open_tab)
            .child(resolved_tab);
        body = body.child(filters);

        let list = if s.social.comments_loading && !s.social.comments_loaded {
            col()
                .key("comments-loading")
                .w_full()
                .py(30.0)
                .items_start()
                .child(
                    text("Loading threads…")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                )
        } else if let Some(err) = &s.social.comments_error
            && s.social.comments.is_empty()
        {
            col()
                .key("comments-error")
                .w_full()
                .items_start()
                .gap(8.0)
                .py(28.0)
                .child(text(err.clone()).font(CAPTION).color(p.danger).wrap())
                .child(
                    micro_action("comments-retry".into(), "Try again", p.accent, p)
                        .on_press(|s: &mut State| s.retry_comments()),
                )
        } else if threads.is_empty() {
            col()
                .key("comments-empty")
                .w_full()
                .items_start()
                .gap(6.0)
                .py(30.0)
                .child(icon(Icon::Comment, 18.0, p.text_tertiary))
                .child(
                    text(if filter_resolved {
                        "No resolved threads yet"
                    } else {
                        "No comments yet"
                    })
                    .font(H3)
                    .color(p.text),
                )
                .child(
                    text(if filter_resolved {
                        "Resolved conversations collect here so you can reopen them later."
                    } else if ctx.can_edit {
                        "Start the thread below — type @ to mention a teammate."
                    } else {
                        "Comments on this page will appear here."
                    })
                    .font(CAPTION)
                    .color(p.text_secondary)
                    .wrap()
                    .max_w(280.0),
                )
        } else {
            let mut list = col().key("comments-list").w_full().gap(0.0).pt(2.0);
            for c in threads {
                let mut thread = col()
                    .key(format!("comment-thread-{}", c.id))
                    .w_full()
                    .gap(0.0)
                    .child(render_comment(s, c, ctx.can_edit, ctx.is_owner, false, p));
                let mut replies: Vec<&sync::CommentRecord> = s
                    .social
                    .comments
                    .iter()
                    .filter(|r| r.parent_comment_id == Some(c.id))
                    .collect();
                replies.sort_by(|a, b| a.created_at_ms.cmp(&b.created_at_ms).then(a.id.cmp(&b.id)));
                if !replies.is_empty() {
                    let mut reply_col = col()
                        .key(format!("comment-replies-{}", c.id))
                        .w_full()
                        .gap(0.0)
                        .pl(14.0)
                        .border_sides([0.0, 0.0, 0.0, 1.0], p.border);
                    for reply in replies {
                        reply_col = reply_col.child(render_comment(
                            s,
                            reply,
                            ctx.can_edit,
                            ctx.is_owner,
                            true,
                            p,
                        ));
                    }
                    thread = thread.child(reply_col);
                }
                list = list.child(thread);
            }
            list
        };
        body = body.child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        );
        if ctx.can_edit {
            let mut composer = col().key("comment-composer").w_full().gap(7.0).pt(10.0);
            if let Some(reply_id) = s.social.reply_to {
                let reply_name = s
                    .social
                    .comments
                    .iter()
                    .find(|c| c.id == reply_id)
                    .map(|c| author_name(&c.author_name, &c.author_email))
                    .unwrap_or_else(|| "comment".into());
                composer = composer.child(
                    row()
                        .key("comment-reply-banner")
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .border_sides([0.0, 0.0, 0.0, 2.0], p.accent)
                        .pl(9.0)
                        .py(3.0)
                        .child(
                            text(format!("Replying to {reply_name}"))
                                .font(CAPTION)
                                .color(p.accent)
                                .grow(1.0)
                                .truncate(),
                        )
                        .child(
                            micro_action(
                                "comment-cancel-reply".into(),
                                "Cancel",
                                p.text_tertiary,
                                p,
                            )
                            .on_press(|s: &mut State| s.cancel_comment_reply()),
                        ),
                );
            }
            if s.social.mention_open {
                let suggestions: Vec<sync::Collaborator> =
                    s.mention_suggestions().into_iter().cloned().collect();
                let mut popup = col()
                    .key("comment-mentions")
                    .w_full()
                    .gap(1.0)
                    .padding(5.0)
                    .radius(8.0)
                    .fill(p.canvas)
                    .border(1.0, p.border_strong)
                    .shadow(8.0, 22.0, p.shadow);
                if suggestions.is_empty() {
                    popup = popup.child(
                        text("No collaborators match that name")
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .px(6.0)
                            .py(6.0),
                    );
                } else {
                    for user in suggestions {
                        let email = user.email.clone();
                        let user_click = user.clone();
                        popup = popup.child(
                            row()
                                .key(format!("comment-mention-{}", user.id))
                                .role("button")
                                .label(format!("Mention {}", user.name))
                                .focusable(true)
                                .focus_on_press()
                                .press_on_return()
                                .cursor(Cursor::Pointer)
                                .w_full()
                                .h(32.0)
                                .px(6.0)
                                .gap(8.0)
                                .center_y()
                                .radius(5.0)
                                .hover_fill(p.subtle)
                                .press_fill(p.panel_press)
                                .on_press(move |s: &mut State, tx: &mut Tx| {
                                    s.comment_select_mention(user_click.clone());
                                    tx.focus("comment-input", false);
                                })
                                .child(author_flag(user.id, &user.name, &user.email, p))
                                .child(el().grow(1.0))
                                .child(text(email).font(CAPTION).color(p.text_tertiary).truncate()),
                        );
                    }
                }
                composer = composer.child(popup);
            }
            if !s.social.pending_mentions.is_empty() {
                let mut chips = row()
                    .key("comment-pending-mentions")
                    .w_full()
                    .gap(4.0)
                    .flex_wrap();
                for user in &s.social.pending_mentions {
                    let label = author_name(&user.name, &user.email);
                    let tint = user_color(user.id, p);
                    chips = chips.child(
                        row()
                            .h(20.0)
                            .px(6.0)
                            .center_y()
                            .radius(5.0)
                            .fill(tint.alpha(0.18))
                            .border(1.0, tint.alpha(0.40))
                            .child(text(format!("@{label}")).font(CAPTION).color(p.text)),
                    );
                }
                composer = composer.child(chips);
            }
            // Composer header echoes the inline collaborator flag language.
            let mut composer_head = row().w_full().gap(8.0).center_y();
            if let Some(session) = &s.sync.data.session {
                composer_head = composer_head.child(author_flag(
                    session.user.id,
                    &session.user.name,
                    &session.user.email,
                    p,
                ));
            }
            composer_head = composer_head.child(el().grow(1.0)).child(
                text("Ctrl+Enter sends · @ mentions")
                    .font(CAPTION)
                    .color(p.text_tertiary),
            );
            composer = composer.child(composer_head);
            let field = text_input(&s.social.comment_draft, BODY_MD)
                .key("comment-input")
                .label("Write a comment")
                .placeholder(
                    "Write a comment… type @ to mention someone",
                    p.text_tertiary,
                )
                .color(p.text)
                .fill(p.canvas)
                .border(0.0, Color::TRANSPARENT)
                .caret(p.accent, p.accent_soft)
                .px(0.0)
                .py(3.0)
                .min_h(58.0)
                .w_full()
                .return_inserts_newline(true)
                .on_edit_opt(|s: &mut State| Some(&mut s.social.comment_draft))
                .on_input_change(|s: &mut State, _tx: &mut Tx| s.comment_draft_changed())
                .on_input_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
                    if ev.key == Key::Enter && (ev.mods.cmd || ev.mods.ctrl) && !ev.mods.shift {
                        s.submit_comment();
                        tx.focus("comment-input", false);
                        true
                    } else {
                        false
                    }
                });
            composer = composer.child(
                col()
                    .w_full()
                    .border_sides([0.0, 0.0, 1.0, 0.0], p.border_strong)
                    .child(field),
            );
            let can_send = !s.social.comment_draft.text.trim().is_empty() && !s.social.submitting;
            let send_label = if s.social.submitting {
                "Sending…"
            } else {
                "Send"
            };
            let send = el()
                .key("comment-submit")
                .role("button")
                .label(send_label)
                .focusable(true)
                .focus_on_press()
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(27.0)
                .px(10.0)
                .center_y()
                .radius(6.0)
                .fill(if can_send {
                    p.accent_soft
                } else {
                    Color::TRANSPARENT
                })
                .border(
                    1.0,
                    if can_send {
                        p.accent.alpha(0.42)
                    } else {
                        p.border
                    },
                )
                .hover_fill(p.accent_soft)
                .press_fill(p.panel_press)
                .motion(motion::SNAPPY)
                .on_press(|s: &mut State| s.submit_comment())
                .child(
                    row()
                        .gap(5.0)
                        .center_y()
                        .child(text(send_label).font(LABEL).color(if can_send {
                            p.accent
                        } else {
                            p.text_tertiary
                        }))
                        .child(el().size(4.0, 4.0).radius(2.0).fill(if can_send {
                            p.accent
                        } else {
                            p.text_tertiary
                        })),
                );
            composer = composer.child(row().w_full().center_y().justify_end().child(send));
            body = body.child(divider(p)).child(composer);
        } else {
            body = body.child(divider(p)).child(
                text("View only — you can read comments and resolved threads.")
                    .key("comments-view-only")
                    .font(CAPTION)
                    .color(p.text_secondary)
                    .px(1.0)
                    .pb(4.0)
                    .wrap(),
            );
        }
    }

    let panel = col()
        .key("comments-panel")
        .role("dialog")
        .label("Comments")
        .w(404.0)
        .h_full()
        .gap(10.0)
        .px(18.0)
        .pt(17.0)
        .pb(12.0)
        .fill(p.canvas)
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border_strong)
        .shadow(18.0, 44.0, p.shadow)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .child(el().w(3.0).h(22.0).radius(1.5).fill(p.accent))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(1.0)
                        .child(text("Comments").font(H3).color(p.text))
                        .child(
                            text(page_title)
                                .font(CAPTION)
                                .color(p.text_tertiary)
                                .truncate(),
                        ),
                )
                .child(
                    icon_button(
                        "comments-close",
                        "Close comments",
                        Icon::Close,
                        28.0,
                        14.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.close_comments()),
                ),
        )
        .child(divider(p))
        .child(body);

    row()
        .key("comments-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .justify_end()
        .child(panel)
}

// ----- notifications activity ledger ------------------------------------------------------

pub fn notifications_backdrop(p: &Palette) -> El {
    let _ = p;
    el().key("notifications-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.001))
        .on_press(|s: &mut State| s.close_notifications())
}

fn notification_icon(kind: &str) -> Icon {
    match kind {
        "comment" | "mention" => Icon::Comment,
        "invitation" | "invite_accepted" | "invite_declined" => Icon::Inbox,
        "share_revoked" => Icon::Share,
        _ => Icon::Bell,
    }
}

fn notification_tint(kind: &str, unread: bool, p: &Palette) -> Color {
    if !unread {
        return p.text_tertiary;
    }
    match kind {
        "comment" | "mention" => p.accent,
        "invitation" | "invite_accepted" => p.success,
        "share_revoked" => p.danger,
        _ => p.text_secondary,
    }
}

fn day_group(ms: i64, now: i64) -> &'static str {
    let Some(day) = Local.timestamp_millis_opt(ms).earliest() else {
        return "Earlier";
    };
    let Some(today) = Local.timestamp_millis_opt(now).earliest() else {
        return "Earlier";
    };
    let delta = (today.date_naive() - day.date_naive()).num_days();
    if delta <= 0 {
        "Today"
    } else if delta == 1 {
        "Yesterday"
    } else {
        "Earlier"
    }
}

pub fn notifications_overlay(s: &State, p: &Palette) -> El {
    let signed_in = s.sync.data.signed_in();
    let now = s.now_ms();
    let mut card = col()
        .key("notifications-popover")
        .role("dialog")
        .label("Notifications")
        .w(372.0)
        .max_h(500.0)
        .gap(0.0)
        .radius(12.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(18.0, 44.0, p.shadow)
        .anchored_fit("notifications-open", Side::Top, Align::Start, 8.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(9.0)
                .px(14.0)
                .pt(13.0)
                .pb(10.0)
                .child(el().w(3.0).h(20.0).radius(1.5).fill(p.accent))
                .child(text("Notifications").font(H3).color(p.text).grow(1.0))
                .child(
                    text(if s.social.unread_count > 0 {
                        format!("{} unread", s.social.unread_count)
                    } else {
                        "Up to date".to_string()
                    })
                    .key("notifications-unread")
                    .font(CAPTION)
                    .color(if s.social.unread_count > 0 {
                        p.accent
                    } else {
                        p.text_tertiary
                    }),
                )
                .child(
                    icon_button(
                        "notifications-close",
                        "Close notifications",
                        Icon::Close,
                        26.0,
                        13.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.close_notifications()),
                ),
        );

    if !signed_in {
        card = card.child(divider(p)).child(
            col()
                .w_full()
                .items_start()
                .gap(8.0)
                .px(14.0)
                .py(20.0)
                .child(icon(Icon::Cloud, 18.0, p.accent))
                .child(text("Sign in with Ocean").font(H3).color(p.text))
                .child(
                    text("Invitations, comments and mentions land in this ledger when you're signed in.")
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .wrap()
                        .max_w(290.0),
                )
                .child(
                    micro_action("notifications-signin".into(), "Open Account", p.accent, p)
                        .on_press(|s: &mut State| {
                            s.close_notifications();
                            s.open_account();
                        }),
                ),
        );
        return card;
    }

    let mut filters = row()
        .key("notifications-filters")
        .w_full()
        .gap(2.0)
        .center_y()
        .px(14.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border);
    for (unread_only, label, key) in [
        (false, "All", "notifications-filter-all"),
        (true, "Unread", "notifications-filter-unread"),
    ] {
        filters = filters.child(
            underline_tab(
                key,
                label,
                None,
                s.social.notifications_filter_unread == unread_only,
                p,
            )
            .on_press(move |s: &mut State| s.social.notifications_filter_unread = unread_only),
        );
    }
    filters = filters.child(el().grow(1.0));
    if s.social.unread_count > 0 {
        filters = filters.child(
            micro_action(
                "notifications-read-all".into(),
                "Mark all read",
                p.accent,
                p,
            )
            .on_press(|s: &mut State| s.mark_all_notifications_read()),
        );
    }
    card = card.child(filters);

    if s.social.notifications_loading && !s.social.notifications_loaded {
        card = card.child(
            text("Loading notifications…")
                .key("notifications-loading")
                .font(CAPTION)
                .color(p.text_tertiary)
                .px(14.0)
                .py(18.0),
        );
    } else if let Some(err) = &s.social.notifications_error
        && s.social.notifications.is_empty()
    {
        card = card.child(
            col()
                .key("notifications-error")
                .w_full()
                .items_start()
                .gap(8.0)
                .px(14.0)
                .py(18.0)
                .child(text(err.clone()).font(CAPTION).color(p.danger).wrap())
                .child(
                    micro_action("notifications-retry".into(), "Try again", p.accent, p)
                        .on_press(|s: &mut State| s.refresh_notifications_now()),
                ),
        );
    } else {
        let items: Vec<&sync::NotificationRecord> = s
            .social
            .notifications
            .iter()
            .filter(|n| !s.social.notifications_filter_unread || !n.read)
            .collect();
        if items.is_empty() {
            card = card.child(
                col()
                    .key("notifications-empty")
                    .w_full()
                    .items_start()
                    .gap(6.0)
                    .px(14.0)
                    .py(24.0)
                    .child(icon(Icon::Inbox, 18.0, p.text_tertiary))
                    .child(
                        text(if s.social.notifications_filter_unread {
                            "Nothing unread"
                        } else {
                            "You're all caught up"
                        })
                        .font(H3)
                        .color(p.text),
                    )
                    .child(
                        text(
                            "Mentions, comments and sharing updates land here in one quiet ledger.",
                        )
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .wrap(),
                    ),
            );
        } else {
            let mut list = col().key("notifications-list").w_full().gap(0.0);
            let mut section = "";
            for item in items {
                let group = day_group(item.created_at_ms, now);
                if group != section {
                    section = group;
                    list = list.child(
                        row()
                            .key(format!("notifications-section-{}", group.to_lowercase()))
                            .w_full()
                            .gap(8.0)
                            .center_y()
                            .px(14.0)
                            .pt(12.0)
                            .pb(5.0)
                            .child(
                                text(group.to_uppercase())
                                    .font(SECTION)
                                    .color(p.text_tertiary),
                            )
                            .child(el().grow(1.0).h(1.0).fill(p.border)),
                    );
                }
                let id = item.id;
                let unread = !item.read;
                let tint = notification_tint(&item.kind, unread, p);
                let title = if item.title.trim().is_empty() {
                    "Notification".to_string()
                } else {
                    item.title.clone()
                };
                list = list.child(
                    row()
                        .key(format!("notification-{id}"))
                        .role("button")
                        .label(title.clone())
                        .focusable(true)
                        .focus_on_press()
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .w_full()
                        .gap(8.0)
                        .px(14.0)
                        .py(9.0)
                        .center_y()
                        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
                        .hover_fill(p.subtle)
                        .press_fill(p.panel_press)
                        .on_press(move |s: &mut State, tx: &mut Tx| s.notification_clicked(id, tx))
                        .child(el().w(2.0).h(30.0).radius(1.0).fill(if unread {
                            p.accent
                        } else {
                            Color::TRANSPARENT
                        }))
                        .child(el().size(22.0, 22.0).center().child(icon(
                            notification_icon(&item.kind),
                            15.0,
                            tint,
                        )))
                        .child(
                            col()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .gap(2.0)
                                .child(
                                    row()
                                        .w_full()
                                        .gap(6.0)
                                        .center_y()
                                        .child(
                                            text(title)
                                                .font(if unread {
                                                    TITLE_UNREAD
                                                } else {
                                                    TITLE_READ
                                                })
                                                .color(if unread {
                                                    p.text
                                                } else {
                                                    p.text_secondary
                                                })
                                                .grow(1.0)
                                                .shrink()
                                                .truncate(),
                                        )
                                        .child(
                                            text(format_updated(item.created_at_ms, now))
                                                .font(CAPTION)
                                                .color(p.text_tertiary),
                                        ),
                                )
                                .child(
                                    text(item.body.clone())
                                        .font(CAPTION)
                                        .color(if unread {
                                            p.text_secondary
                                        } else {
                                            p.text_tertiary
                                        })
                                        .wrap(),
                                ),
                        )
                        .child_maybe(
                            unread.then(|| el().size(5.0, 5.0).radius(2.5).fill(p.accent)),
                        ),
                );
            }
            card = card.child(
                col()
                    .w_full()
                    .min_h(0.0)
                    .max_h(410.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(list),
            );
        }
    }
    card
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
