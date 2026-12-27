//! Right-side page history drawer with local or synced revision preview and restore.

use chrono::{Local, TimeZone};
use rune::{Align, Color, Cursor, El, ScrollSpec, col, el, row, text};

use crate::app::State;
use crate::icons::{Icon, icon};
use crate::model::format_updated;
use crate::sync;
use crate::theme::*;
use crate::widgets::*;

fn reason_label(reason: &str) -> &'static str {
    match reason {
        "auto" => "Auto save",
        "trash" => "Before Trash",
        "delete" => "Before delete",
        "restore" => "Before restore",
        "import" => "Imported",
        _ => "Revision",
    }
}

fn time_label(at_ms: i64, now_ms: i64) -> String {
    let relative = format_updated(at_ms, now_ms);
    let absolute = Local
        .timestamp_millis_opt(at_ms)
        .earliest()
        .map(|dt| dt.format("%b %-d, %H:%M").to_string())
        .unwrap_or_default();
    if absolute.is_empty() {
        relative
    } else {
        format!("{relative} · {absolute}")
    }
}

enum ViewRevision {
    Local(crate::history_store::PageRevision),
    Remote(sync::HistoryRevision),
}

impl ViewRevision {
    fn title(&self) -> String {
        let title = match self {
            ViewRevision::Local(r) => &r.title,
            ViewRevision::Remote(r) => &r.title,
        };
        if title.trim().is_empty() {
            "Untitled".to_string()
        } else {
            title.clone()
        }
    }
    fn body(&self) -> &str {
        match self {
            ViewRevision::Local(r) => &r.body,
            ViewRevision::Remote(r) => &r.body,
        }
    }
    fn at_ms(&self) -> i64 {
        match self {
            ViewRevision::Local(r) => r.at_ms,
            ViewRevision::Remote(r) => r.updated_at_ms,
        }
    }
    fn source_label(&self) -> String {
        match self {
            ViewRevision::Local(r) => reason_label(&r.reason).to_string(),
            ViewRevision::Remote(r) => r
                .actor_name
                .clone()
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| {
                    if r.device_id.trim().is_empty() {
                        "Synced".to_string()
                    } else {
                        r.device_id.clone()
                    }
                }),
        }
    }
}

pub fn backdrop(p: &Palette) -> El {
    modal_backdrop("history-backdrop", p).on_press(|s: &mut State| s.close_history())
}

pub fn overlay(s: &State, p: &Palette) -> El {
    let now = s.now_ms();
    let shared = s.selected_shared.is_some();
    let remote = s.history_remote_revisions();
    let entries: Vec<ViewRevision> = match remote {
        Some(list) if shared || !list.is_empty() => {
            list.iter().cloned().map(ViewRevision::Remote).collect()
        }
        None if shared => Vec::new(),
        _ => s
            .history_revisions()
            .into_iter()
            .map(ViewRevision::Local)
            .collect(),
    };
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
            .unwrap_or_else(|| "Page".to_string())
    };
    let selected = s.history_selected.min(entries.len().saturating_sub(1));
    let can_restore = !shared || s.shared_page_can_edit();

    let mut list = col().key("history-list").w_full().gap(6.0);
    if entries.is_empty() {
        let hint = if shared {
            if s.social.history_remote_loading {
                "Loading synced history…"
            } else if let Some(err) = &s.social.history_remote_error {
                err.as_str()
            } else if !s.sync.data.signed_in() {
                "Sign in with Ocean to see history for shared pages."
            } else {
                "No synced versions yet. Server history records each edit after you connect this page."
            }
        } else {
            "Sol keeps a quiet copy as you edit, before deleting, and whenever you import. Changes show up here."
        };
        list = list.child(
            col()
                .key("history-empty")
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
                        .child(icon(Icon::History, 21.0, p.text_secondary)),
                )
                .child(text("No earlier versions yet").font(H3).color(p.text))
                .child(
                    text(hint)
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .wrap()
                        .max_w(280.0)
                        .align(Align::Center),
                ),
        );
    } else {
        for (index, rev) in entries.iter().enumerate() {
            let active = index == selected;
            let title = rev.title();
            let snippet: String = rev
                .body()
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .chars()
                .take(64)
                .collect();
            let mut item = col()
                .key(format!("history-rev-{index}"))
                .role("button")
                .label(format!(
                    "{} — {} · {}",
                    title,
                    rev.source_label(),
                    time_label(rev.at_ms(), now)
                ))
                .a11y_selected(active)
                .focusable(true)
                .focus_on_press()
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w_full()
                .gap(3.0)
                .px(10.0)
                .py(8.0)
                .radius(8.0)
                .fill(if active {
                    p.accent_soft
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if active { p.accent_soft } else { p.subtle })
                .border(
                    1.0,
                    if active {
                        p.accent.alpha(0.45)
                    } else {
                        Color::TRANSPARENT
                    },
                )
                .on_press(move |s: &mut State| s.select_history_revision(index))
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(6.0)
                        .child(text(title).font(LABEL).color(p.text).grow(1.0).truncate())
                        .child(
                            text(rev.source_label())
                                .font(CAPTION)
                                .color(if active { p.accent } else { p.text_tertiary })
                                .max_w(110.0)
                                .truncate(),
                        ),
                )
                .child(
                    text(time_label(rev.at_ms(), now))
                        .font(CAPTION)
                        .color(p.text_tertiary),
                );
            if !snippet.is_empty() {
                item = item.child(
                    text(snippet)
                        .font(CAPTION)
                        .color(p.text_secondary)
                        .truncate(),
                );
            }
            list = list.child(item);
        }
    }

    let preview = entries.get(selected).map(|rev| {
        let mut actions = row().w_full().pt(4.0).justify_end();
        if can_restore {
            let restore_key = "history-restore";
            let restore = match rev {
                ViewRevision::Local(_) => button(
                    restore_key,
                    "Restore this version",
                    Some(Icon::History),
                    false,
                    p,
                )
                .on_press(move |s: &mut State| s.restore_history_revision(selected)),
                ViewRevision::Remote(remote_rev) => {
                    let rev_clone = remote_rev.clone();
                    button(
                        restore_key,
                        "Restore this version",
                        Some(Icon::History),
                        false,
                        p,
                    )
                    .on_press(move |s: &mut State| s.restore_remote_history_revision(&rev_clone))
                }
            };
            actions = actions.child(restore);
        }
        col()
            .key("history-preview")
            .w_full()
            .gap(6.0)
            .px(11.0)
            .py(10.0)
            .radius(10.0)
            .fill(p.panel)
            .border(1.0, p.border)
            .child(text(rev.title()).font(H3).color(p.text).truncate())
            .child(
                text(if rev.body().trim().is_empty() {
                    "Empty page"
                } else {
                    rev.body().trim()
                })
                .font(BODY_MD)
                .color(p.text_secondary)
                .wrap(),
            )
            .child(actions)
    });

    let mut loading_note: Option<El> = None;
    if s.sync.data.signed_in() && !shared && remote.is_none() {
        loading_note = Some(
            text(if s.social.history_remote_loading {
                "Loading synced history…"
            } else {
                "Showing local versions"
            })
            .key("history-source-note")
            .font(CAPTION)
            .color(p.text_tertiary),
        );
    } else if shared && s.social.history_remote_loading {
        loading_note = Some(
            text("Loading synced history…")
                .key("history-remote-loading")
                .font(CAPTION)
                .color(p.text_tertiary),
        );
    } else if shared && let Some(err) = &s.social.history_remote_error {
        loading_note = Some(
            text(err.clone())
                .key("history-remote-error")
                .font(CAPTION)
                .color(p.danger)
                .wrap(),
        );
    }

    let panel = col()
        .key("history-panel")
        .role("dialog")
        .label("Page history")
        .w(390.0)
        .h_full()
        .gap(12.0)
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
                .child(icon(Icon::History, 17.0, p.accent))
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(1.0)
                        .child(text("Page history").font(H3).color(p.text))
                        .child(
                            text(page_title)
                                .font(CAPTION)
                                .color(p.text_tertiary)
                                .truncate(),
                        ),
                )
                .child(
                    icon_button(
                        "history-close",
                        "Close page history",
                        Icon::Close,
                        28.0,
                        14.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.close_history()),
                ),
        )
        .child(divider(p))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(12.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child_maybe(loading_note)
                .child(list)
                .child_maybe(preview),
        );

    row()
        .key("history-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .justify_end()
        .child(panel)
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
