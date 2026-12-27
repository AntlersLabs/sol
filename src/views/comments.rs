//! Comments drawer, @mention picker and notification inbox overlays.

use rune::{
    Align, Color, Cursor, El, Key, KeyEvent, ScrollSpec, Side, Tx, col, el, row, text, text_input,
};

use crate::app::State;
use crate::icons::{Icon, icon};
use crate::model::format_updated;
use crate::sync;
use crate::theme::*;
use crate::widgets::*;

fn initial_of(name: &str, email: &str) -> String {
    name.trim()
        .chars()
        .next()
        .or_else(|| email.trim().chars().next())
        .unwrap_or('?')
        .to_uppercase()
        .to_string()
}

fn avatar(id: i64, name: &str, email: &str, size: f32, p: &Palette) -> El {
    let color = p.priority[(id.rem_euclid(4)) as usize];
    el().size(size, size)
        .center()
        .radius(size / 2.0)
        .fill(color)
        .child(
            text(initial_of(name, email))
                .font(LABEL)
                .color(Color::WHITE),
        )
}

fn comment_action(key: String, label: &str, tint: Color, p: &Palette) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(24.0)
        .px(7.0)
        .center_y()
        .radius(6.0)
        .hover_fill(p.subtle)
        .press_fill(p.panel_press)
        .motion(rune::tok::motion::SNAPPY)
        .child(text(label).font(CAPTION).color(tint))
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
    let author = if c.author_name.trim().is_empty() {
        c.author_email.clone()
    } else {
        c.author_name.clone()
    };
    let editing = s
        .social
        .editing_comment
        .as_ref()
        .is_some_and(|(id, _)| *id == c.id);
    let busy = s.social.comment_busy_id == Some(c.id);
    let resolved = c.resolved && !is_reply;
    let mut card = col()
        .key(format!(
            "comment-{}-{}",
            if is_reply { "reply" } else { "thread" },
            c.id
        ))
        .w_full()
        .gap(5.0)
        .px(10.0)
        .py(9.0)
        .radius(10.0)
        .fill(if resolved { p.subtle } else { p.panel })
        .border(1.0, p.border)
        .child(
            row()
                .key(format!("comment-head-{}", c.id))
                .w_full()
                .gap(7.0)
                .center_y()
                .child(avatar(
                    c.author_user_id,
                    &c.author_name,
                    &c.author_email,
                    22.0,
                    p,
                ))
                .child(
                    text(author.clone())
                        .font(LABEL)
                        .color(p.text)
                        .grow(1.0)
                        .shrink()
                        .truncate(),
                )
                .child(
                    text(format_updated(c.created_at_ms.max(c.updated_at_ms), now))
                        .font(CAPTION)
                        .color(p.text_tertiary),
                ),
        );
    if let Some(quote) = &c.quote
        && !quote.trim().is_empty()
    {
        card = card.child(
            col()
                .key(format!("comment-quote-{}", c.id))
                .w_full()
                .border_sides([0.0, 0.0, 0.0, 2.0], p.quote_bar)
                .pl(8.0)
                .child(
                    text(quote.trim().chars().take(180).collect::<String>())
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .wrap(),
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
                .border(1.0, p.accent)
                .focus_border(p.accent)
                .caret(p.accent, p.accent_soft)
                .radius(8.0)
                .px(9.0)
                .py(7.0)
                .min_h(58.0)
                .w_full()
                .on_edit_opt(|s: &mut State| s.social.editing_comment.as_mut().map(|(_, e)| e));
            card = card.child(field).child(
                row()
                    .key(format!("comment-edit-actions-{}", c.id))
                    .w_full()
                    .gap(6.0)
                    .justify_end()
                    .child(
                        comment_action("comment-edit-cancel".into(), "Cancel", p.text_secondary, p)
                            .on_press(|s: &mut State| s.comment_cancel_edit()),
                    )
                    .child(
                        button("comment-edit-save", "Save", None, true, p)
                            .h(26.0)
                            .on_press(|s: &mut State| s.comment_commit_edit()),
                    ),
            );
        }
    } else {
        card = card.child(
            text(c.body.clone())
                .key(format!("comment-body-{}", c.id))
                .font(BODY_MD)
                .color(if resolved { p.text_secondary } else { p.text })
                .wrap()
                .selectable(true)
                .selection_color(p.accent_soft),
        );
    }
    let mut actions = row()
        .key(format!("comment-actions-{}", c.id))
        .w_full()
        .gap(2.0)
        .center_y();
    if resolved {
        actions = actions.child(
            row()
                .h(22.0)
                .px(7.0)
                .center_y()
                .radius(999.0)
                .fill(p.success.alpha(0.14))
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
    if can_edit && !editing {
        actions = actions.child(
            comment_action(
                format!("comment-reply-{}", c.id),
                "Reply",
                p.text_secondary,
                p,
            )
            .on_press({
                let cid = c.id;
                move |s: &mut State, tx: &mut Tx| {
                    s.start_comment_reply(cid);
                    tx.focus("comment-input", false);
                }
            }),
        );
    }
    let cid = c.id;
    if is_owner && !is_reply && !resolved {
        actions = actions.child(
            comment_action(
                format!("comment-resolve-{}", c.id),
                if resolved { "Reopen" } else { "Resolve" },
                p.accent,
                p,
            )
            .on_press(move |s: &mut State| s.comment_set_resolved(cid, !resolved)),
        );
    } else if is_owner && !is_reply && resolved {
        actions = actions.child(
            comment_action(format!("comment-resolve-{}", c.id), "Reopen", p.accent, p)
                .on_press(move |s: &mut State| s.comment_set_resolved(cid, false)),
        );
    }
    if can_edit && is_mine && !editing {
        actions = actions.child(
            comment_action(
                format!("comment-edit-{}", c.id),
                "Edit",
                p.text_secondary,
                p,
            )
            .on_press(move |s: &mut State| s.comment_begin_edit(cid)),
        );
    }
    if (is_owner || (can_edit && is_mine)) && !editing {
        actions = actions.child(
            comment_action(format!("comment-delete-{}", c.id), "Delete", p.danger, p)
                .on_press(move |s: &mut State| s.comment_delete(cid)),
        );
    }
    if busy {
        card = card.opacity(0.6);
    }
    card.child(actions)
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
        .gap(9.0);

    if !signed_in {
        body = body.child(empty_state(
            Icon::Comment,
            "Sign in to comment",
            "Comments and mentions work with Ocean accounts. Sign in from Account, then open this page's comments.",
            p,
        ));
    } else if ctx.is_none() {
        body = body.child(
            col()
                .key("comments-not-synced")
                .w_full()
                .items_center()
                .gap(8.0)
                .py(36.0)
                .child(
                    el().size(46.0, 46.0)
                        .center()
                        .radius(12.0)
                        .fill(p.panel)
                        .border(1.0, p.border)
                        .child(icon(Icon::Comment, 21.0, p.text_secondary)),
                )
                .child(text("Comments start after this page syncs").font(H3).color(p.text))
                .child(
                    text("When this page has an Ocean sync id, comments and mentions become available here.")
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .wrap()
                        .max_w(280.0)
                        .align(Align::Center),
                )
                .child(
                    button("comments-sync-now", "Sync now", Some(Icon::Sync), false, p)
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

        let mut filters = row().key("comments-filters").w_full().gap(5.0).center_y();
        for (resolved, label, count, key) in [
            (false, "Open", open_count, "comments-filter-open"),
            (true, "Resolved", resolved_count, "comments-filter-resolved"),
        ] {
            let active = filter_resolved == resolved;
            filters = filters.child(
                el().key(key)
                    .role("button")
                    .label(format!("{label} ({count})"))
                    .a11y_selected(active)
                    .focus_selected(active)
                    .focusable(true)
                    .focus_on_press()
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .h(26.0)
                    .px(9.0)
                    .center_y()
                    .radius(999.0)
                    .fill(if active { p.accent_soft } else { p.panel })
                    .border(
                        1.0,
                        if active {
                            p.accent.alpha(0.5)
                        } else {
                            p.border
                        },
                    )
                    .hover_fill(if active { p.accent_soft } else { p.panel_hover })
                    .motion(rune::tok::motion::SNAPPY)
                    .on_press(move |s: &mut State| s.social.filter_resolved = resolved)
                    .child(
                        text(format!("{label} ({count})"))
                            .font(CAPTION)
                            .color(if active { p.text } else { p.text_secondary }),
                    ),
            );
        }
        body = body.child(filters);

        let list = if s.social.comments_loading && !s.social.comments_loaded {
            col()
                .key("comments-loading")
                .w_full()
                .py(28.0)
                .center()
                .child(
                    text("Loading comments…")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                )
        } else if let Some(err) = &s.social.comments_error
            && s.social.comments.is_empty()
        {
            col()
                .key("comments-error")
                .w_full()
                .items_center()
                .gap(8.0)
                .py(28.0)
                .child(text(err.clone()).font(CAPTION).color(p.danger).wrap())
                .child(
                    button("comments-retry", "Try again", None, false, p)
                        .on_press(|s: &mut State| s.retry_comments()),
                )
        } else if threads.is_empty() {
            col()
                .key("comments-empty")
                .w_full()
                .items_center()
                .gap(6.0)
                .py(32.0)
                .child(
                    el().size(44.0, 44.0)
                        .center()
                        .radius(12.0)
                        .fill(p.panel)
                        .border(1.0, p.border)
                        .child(icon(Icon::Comment, 20.0, p.text_secondary)),
                )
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
                        "Start the conversation below. Mention teammates with @."
                    } else {
                        "Comments on this page will appear here."
                    })
                    .font(CAPTION)
                    .color(p.text_secondary)
                    .wrap()
                    .max_w(280.0)
                    .align(Align::Center),
                )
        } else {
            let mut list = col().key("comments-list").w_full().gap(8.0);
            for c in threads {
                let mut thread = col()
                    .key(format!("comment-thread-{}", c.id))
                    .w_full()
                    .gap(5.0)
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
                        .gap(5.0)
                        .pl(18.0)
                        .border_sides([0.0, 0.0, 0.0, 2.0], p.border);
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
            let my_id = s.sync.data.session.as_ref().map(|s| s.user.id);
            let mut composer = col().key("comment-composer").w_full().gap(6.0);
            if let Some(reply_id) = s.social.reply_to {
                let reply_name = s
                    .social
                    .comments
                    .iter()
                    .find(|c| c.id == reply_id)
                    .map(|c| {
                        if c.author_name.trim().is_empty() {
                            c.author_email.clone()
                        } else {
                            c.author_name.clone()
                        }
                    })
                    .unwrap_or_else(|| "comment".into());
                composer = composer.child(
                    row()
                        .key("comment-reply-banner")
                        .w_full()
                        .center_y()
                        .justify_between()
                        .px(8.0)
                        .py(5.0)
                        .radius(8.0)
                        .fill(p.accent_soft)
                        .child(
                            text(format!("Replying to {reply_name}"))
                                .font(CAPTION)
                                .color(p.accent)
                                .grow(1.0)
                                .truncate(),
                        )
                        .child(
                            comment_action(
                                "comment-cancel-reply".into(),
                                "Cancel",
                                p.text_secondary,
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
                    .gap(2.0)
                    .padding(5.0)
                    .radius(9.0)
                    .fill(p.canvas)
                    .border(1.0, p.border_strong)
                    .shadow(8.0, 20.0, p.shadow);
                if suggestions.is_empty() {
                    popup = popup.child(
                        text("No collaborators match that name")
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .px(6.0)
                            .py(5.0),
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
                                .gap(7.0)
                                .center_y()
                                .radius(6.0)
                                .hover_fill(p.subtle)
                                .press_fill(p.panel_press)
                                .on_press(move |s: &mut State, tx: &mut Tx| {
                                    s.comment_select_mention(user_click.clone());
                                    tx.focus("comment-input", false);
                                })
                                .child(avatar(user.id, &user.name, &user.email, 22.0, p))
                                .child(
                                    col()
                                        .grow(1.0)
                                        .shrink()
                                        .min_w(0.0)
                                        .child(
                                            text(if user.name.trim().is_empty() {
                                                user.email.clone()
                                            } else {
                                                user.name.clone()
                                            })
                                            .font(LABEL)
                                            .color(p.text)
                                            .truncate(),
                                        )
                                        .child(
                                            text(email)
                                                .font(CAPTION)
                                                .color(p.text_tertiary)
                                                .truncate(),
                                        ),
                                ),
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
                    let label = if user.name.trim().is_empty() {
                        user.email.clone()
                    } else {
                        user.name.clone()
                    };
                    chips = chips.child(
                        row()
                            .h(22.0)
                            .px(7.0)
                            .center_y()
                            .radius(999.0)
                            .fill(p.accent_soft)
                            .child(text(format!("@{label}")).font(CAPTION).color(p.accent)),
                    );
                }
                composer = composer.child(chips);
            }
            let field = text_input(&s.social.comment_draft, BODY_MD)
                .key("comment-input")
                .label("Write a comment")
                .placeholder("Add a comment… type @ to mention someone", p.text_tertiary)
                .color(p.text)
                .fill(p.panel)
                .border(1.0, p.border_strong)
                .focus_border(p.accent)
                .caret(p.accent, p.accent_soft)
                .radius(9.0)
                .px(10.0)
                .py(8.0)
                .min_h(66.0)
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
            let can_send = !s.social.comment_draft.text.trim().is_empty() && !s.social.submitting;
            let mut send = button(
                "comment-submit",
                if s.social.submitting {
                    "Sending…"
                } else {
                    "Send"
                },
                None,
                true,
                p,
            )
            .h(30.0)
            .on_press(|s: &mut State| s.submit_comment());
            if !can_send {
                send = send.opacity(0.55);
            }
            composer = composer.child(field).child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .child(
                        text("Ctrl+Enter sends · @ mentions teammates")
                            .font(CAPTION)
                            .color(p.text_tertiary),
                    )
                    .child(send),
            );
            body = body.child(divider(p)).child(composer);
            let _ = my_id;
        } else {
            body = body.child(divider(p)).child(
                text("View only — you can read comments and resolved threads.")
                    .key("comments-view-only")
                    .font(CAPTION)
                    .color(p.text_secondary)
                    .px(4.0)
                    .pb(4.0)
                    .wrap(),
            );
        }
    }

    let panel = col()
        .key("comments-panel")
        .role("dialog")
        .label("Comments")
        .w(400.0)
        .h_full()
        .gap(10.0)
        .px(16.0)
        .pt(18.0)
        .pb(14.0)
        .fill(p.canvas)
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border_strong)
        .shadow(18.0, 44.0, p.shadow)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(9.0)
                .child(icon(Icon::Comment, 17.0, p.accent))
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

// ----- notifications inbox ----------------------------------------------------------------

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

pub fn notifications_overlay(s: &State, p: &Palette) -> El {
    let signed_in = s.sync.data.signed_in();
    let now = s.now_ms();
    let mut card = col()
        .key("notifications-popover")
        .role("dialog")
        .label("Notifications")
        .w(360.0)
        .max_h(480.0)
        .padding(12.0)
        .gap(8.0)
        .radius(14.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(18.0, 44.0, p.shadow)
        .anchored_fit("notifications-open", Side::Top, Align::Start, 8.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(icon(Icon::Bell, 16.0, p.accent))
                .child(text("Notifications").font(TITLE_MD).color(p.text).grow(1.0))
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
        card = card.child(
            col()
                .w_full()
                .items_center()
                .gap(8.0)
                .py(24.0)
                .child(
                    el().size(42.0, 42.0)
                        .center()
                        .radius(12.0)
                        .fill(p.accent_soft)
                        .child(icon(Icon::Cloud, 20.0, p.accent)),
                )
                .child(text("Sign in with Ocean").font(H3).color(p.text))
                .child(
                    text("Invitations, comments and mentions show up here when you're signed in.")
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .wrap()
                        .max_w(260.0)
                        .align(Align::Center),
                )
                .child(
                    button("notifications-signin", "Open Account", None, true, p).on_press(
                        |s: &mut State| {
                            s.close_notifications();
                            s.open_account();
                        },
                    ),
                ),
        );
        return card;
    }

    let mut filters = row()
        .key("notifications-filters")
        .w_full()
        .gap(4.0)
        .center_y();
    for (unread_only, label, key) in [
        (false, "All", "notifications-filter-all"),
        (true, "Unread", "notifications-filter-unread"),
    ] {
        let active = s.social.notifications_filter_unread == unread_only;
        filters = filters.child(
            el().key(key)
                .role("button")
                .label(label)
                .a11y_selected(active)
                .focus_selected(active)
                .focusable(true)
                .focus_on_press()
                .press_on_return()
                .cursor(Cursor::Pointer)
                .h(24.0)
                .px(8.0)
                .center_y()
                .radius(999.0)
                .fill(if active { p.accent_soft } else { p.panel })
                .border(
                    1.0,
                    if active {
                        p.accent.alpha(0.5)
                    } else {
                        p.border
                    },
                )
                .hover_fill(if active { p.accent_soft } else { p.panel_hover })
                .on_press(move |s: &mut State| s.social.notifications_filter_unread = unread_only)
                .child(text(label).font(CAPTION).color(if active {
                    p.text
                } else {
                    p.text_secondary
                })),
        );
    }
    filters = filters.child(el().grow(1.0));
    if s.social.unread_count > 0 {
        filters = filters.child(
            comment_action(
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
                .py(18.0),
        );
    } else if let Some(err) = &s.social.notifications_error
        && s.social.notifications.is_empty()
    {
        card = card.child(
            col()
                .key("notifications-error")
                .w_full()
                .items_center()
                .gap(8.0)
                .py(18.0)
                .child(text(err.clone()).font(CAPTION).color(p.danger).wrap())
                .child(
                    button("notifications-retry", "Try again", None, false, p)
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
                    .items_center()
                    .gap(6.0)
                    .py(26.0)
                    .child(
                        el().size(40.0, 40.0)
                            .center()
                            .radius(11.0)
                            .fill(p.panel)
                            .border(1.0, p.border)
                            .child(icon(Icon::Inbox, 19.0, p.text_secondary)),
                    )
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
                        text("Mentions, comments and sharing updates will land here.")
                            .font(CAPTION)
                            .color(p.text_secondary)
                            .wrap()
                            .align(Align::Center),
                    ),
            );
        } else {
            let mut list = col().key("notifications-list").w_full().gap(3.0);
            for item in items {
                let id = item.id;
                let unread = !item.read;
                list = list.child(
                    row()
                        .key(format!("notification-{id}"))
                        .role("button")
                        .label(item.title.clone())
                        .focusable(true)
                        .focus_on_press()
                        .press_on_return()
                        .cursor(Cursor::Pointer)
                        .w_full()
                        .gap(8.0)
                        .px(8.0)
                        .py(7.0)
                        .radius(8.0)
                        .fill(if unread {
                            p.accent_soft
                        } else {
                            Color::TRANSPARENT
                        })
                        .hover_fill(if unread { p.accent_soft } else { p.subtle })
                        .press_fill(p.panel_press)
                        .on_press(move |s: &mut State, tx: &mut Tx| s.notification_clicked(id, tx))
                        .child(
                            el().size(30.0, 30.0)
                                .center()
                                .radius(8.0)
                                .fill(if unread { p.accent } else { p.panel })
                                .child(icon(
                                    notification_icon(&item.kind),
                                    15.0,
                                    if unread {
                                        Color::WHITE
                                    } else {
                                        p.text_secondary
                                    },
                                )),
                        )
                        .child(
                            col()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                                .gap(2.0)
                                .child(
                                    row()
                                        .w_full()
                                        .gap(5.0)
                                        .center_y()
                                        .child(
                                            text(if item.title.trim().is_empty() {
                                                "Notification".to_string()
                                            } else {
                                                item.title.clone()
                                            })
                                            .font(LABEL)
                                            .color(p.text)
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
                                        .color(p.text_secondary)
                                        .wrap(),
                                ),
                        )
                        .child_maybe(
                            unread.then(|| el().size(6.0, 6.0).radius(3.0).fill(p.accent)),
                        ),
                );
            }
            card = card.child(
                col()
                    .w_full()
                    .min_h(0.0)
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
