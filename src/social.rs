//! Comments, @mentions, notifications and remote page history state/workers.

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

use rune::{TextEdit, Tx, WakeKey};

use crate::app::{Section, State};
use crate::sync::{self, SyncKind};

const WAKE_SOCIAL: WakeKey = WakeKey::new(9);
const COMMENTS_POLL_SECONDS: f64 = 2.0;
const NOTIFICATIONS_POLL_SECONDS: f64 = 15.0;
/// Fallback cadences used while the realtime WebSocket is healthy.
const COMMENTS_POLL_REALTIME_SECONDS: f64 = 30.0;
const NOTIFICATIONS_POLL_REALTIME_SECONDS: f64 = 120.0;

pub enum SocialEvent {
    Comments {
        key: String,
        result: Result<Vec<sync::CommentRecord>, String>,
    },
    Collaborators {
        key: String,
        result: Result<Vec<sync::Collaborator>, String>,
    },
    CommentChanged {
        key: String,
        action: &'static str,
        result: Result<(), String>,
    },
    Notifications {
        result: Result<sync::NotificationPage, String>,
    },
    NotificationsMarked {
        result: Result<(), String>,
    },
    History {
        key: String,
        result: Result<Vec<sync::HistoryRevision>, String>,
    },
}

pub struct SocialUi {
    pub comments_open: bool,
    pub comments_loading: bool,
    pub comments_loaded: bool,
    pub comments_error: Option<String>,
    pub comments: Vec<sync::CommentRecord>,
    pub comments_key: Option<String>,
    pub collaborators: Vec<sync::Collaborator>,
    pub collaborators_key: Option<String>,
    pub comment_draft: TextEdit,
    pub reply_to: Option<i64>,
    pub quote: Option<String>,
    pub pending_mentions: Vec<sync::Collaborator>,
    pub mention_open: bool,
    pub mention_query: String,
    pub mention_start: usize,
    pub mention_end: usize,
    pub submitting: bool,
    pub editing_comment: Option<(i64, TextEdit)>,
    pub comment_busy_id: Option<i64>,
    pub filter_resolved: bool,
    pub next_refresh: Option<f64>,

    pub notifications_open: bool,
    pub notifications_loading: bool,
    pub notifications_loaded: bool,
    pub notifications_error: Option<String>,
    pub notifications: Vec<sync::NotificationRecord>,
    pub unread_count: i64,
    pub notifications_filter_unread: bool,
    pub next_notifications_refresh: Option<f64>,
    pub notifications_generation: u64,
    pub last_notification_id: i64,
    pub notifications_fetched_once: bool,
    /// Set when a push arrives while a notification fetch is already in flight.
    pub notifications_dirty: bool,

    pub history_remote: Vec<sync::HistoryRevision>,
    pub history_remote_key: Option<String>,
    pub history_remote_loading: bool,
    pub history_remote_error: Option<String>,
    pub history_remote_loaded_key: Option<String>,

    pub tx: Sender<SocialEvent>,
    pub rx: Receiver<SocialEvent>,
}

impl Default for SocialUi {
    fn default() -> Self {
        Self::new()
    }
}

impl SocialUi {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        SocialUi {
            comments_open: false,
            comments_loading: false,
            comments_loaded: false,
            comments_error: None,
            comments: Vec::new(),
            comments_key: None,
            collaborators: Vec::new(),
            collaborators_key: None,
            comment_draft: TextEdit::default(),
            reply_to: None,
            quote: None,
            pending_mentions: Vec::new(),
            mention_open: false,
            mention_query: String::new(),
            mention_start: 0,
            mention_end: 0,
            submitting: false,
            editing_comment: None,
            comment_busy_id: None,
            filter_resolved: false,
            next_refresh: None,
            notifications_open: false,
            notifications_loading: false,
            notifications_loaded: false,
            notifications_error: None,
            notifications: Vec::new(),
            unread_count: 0,
            notifications_filter_unread: false,
            next_notifications_refresh: None,
            notifications_generation: 0,
            last_notification_id: 0,
            notifications_fetched_once: false,
            notifications_dirty: false,
            history_remote: Vec::new(),
            history_remote_key: None,
            history_remote_loading: false,
            history_remote_error: None,
            history_remote_loaded_key: None,
            tx,
            rx,
        }
    }

    pub fn reset(&mut self) {
        *self = SocialUi::new();
    }
}

#[derive(Clone, Debug)]
pub struct CommentContext {
    pub owner_user_id: i64,
    pub page_id: String,
    pub key: String,
    pub can_edit: bool,
    pub is_owner: bool,
    pub local_note: Option<u64>,
}

impl State {
    fn social_auth(&self) -> Option<(String, String, i64)> {
        let session = self.sync.data.session.as_ref()?;
        Some((self.sync_base_url(), session.token.clone(), session.user.id))
    }

    fn comments_poll_interval(&self) -> f64 {
        if self.realtime.connected {
            COMMENTS_POLL_REALTIME_SECONDS
        } else {
            COMMENTS_POLL_SECONDS
        }
    }

    fn notifications_poll_interval(&self) -> f64 {
        if self.realtime.connected {
            NOTIFICATIONS_POLL_REALTIME_SECONDS
        } else {
            NOTIFICATIONS_POLL_SECONDS
        }
    }

    /// A notifications_changed push arrived: refresh immediately (or once the in-flight fetch ends).
    pub(crate) fn realtime_notifications_changed(&mut self, clock: f64) -> bool {
        if self.social_auth().is_none() || !(self.sync.auto_sync || self.social.notifications_open)
        {
            return false;
        }
        self.social.next_notifications_refresh = Some(clock + self.notifications_poll_interval());
        if self.social.notifications_loading {
            self.social.notifications_dirty = true;
        } else {
            self.refresh_notifications_now();
        }
        true
    }

    /// A comments_changed push arrived for a page: refresh the drawer if it is showing that page.
    pub(crate) fn realtime_comments_changed(
        &mut self,
        clock: f64,
        owner_user_id: i64,
        page_id: &str,
    ) -> bool {
        if !self.social.comments_open {
            return false;
        }
        let Some(ctx) = self.comment_context() else {
            return false;
        };
        if ctx.owner_user_id != owner_user_id || ctx.page_id != page_id {
            return false;
        }
        self.refresh_comments_now();
        self.social.next_refresh = Some(clock + self.comments_poll_interval());
        true
    }

    /// Catch up notifications/comments when the realtime socket (re)connects.
    pub(crate) fn realtime_social_connected(&mut self, clock: f64) {
        if self.social_auth().is_some() && (self.sync.auto_sync || self.social.notifications_open) {
            if !self.social.notifications_loading {
                self.refresh_notifications_now();
            }
            self.social.next_notifications_refresh =
                Some(clock + self.notifications_poll_interval());
        }
        if self.social.comments_open && self.comment_context().is_some() {
            self.refresh_comments_now();
            self.social.next_refresh = Some(clock + self.comments_poll_interval());
        }
    }

    /// Shorten fallback timers when the socket drops so HTTP polling takes over promptly.
    pub(crate) fn realtime_social_disconnected(&mut self, clock: f64) {
        if let Some(due) = self.social.next_refresh {
            let fallback = clock + self.comments_poll_interval();
            self.social.next_refresh = Some(due.min(fallback));
        }
        if let Some(due) = self.social.next_notifications_refresh {
            let fallback = clock + self.notifications_poll_interval();
            self.social.next_notifications_refresh = Some(due.min(fallback));
        }
    }

    fn spawn_social<F>(&self, task: F)
    where
        F: FnOnce() -> SocialEvent + Send + 'static,
    {
        let sender = self.social.tx.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let event = task();
            let _ = sender.send(event);
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Context for the currently open local or shared page, when signed in and synced.
    pub fn comment_context(&self) -> Option<CommentContext> {
        let (_, _, my_id) = self.social_auth()?;
        if let Some(key) = self.selected_shared.as_ref() {
            return Some(CommentContext {
                owner_user_id: key.owner_user_id,
                page_id: key.page_id.clone(),
                key: format!("{}:{}", key.owner_user_id, key.page_id),
                can_edit: self.shared_page_can_edit(),
                is_owner: key.owner_user_id == my_id,
                local_note: None,
            });
        }
        let id = self.selected_note?;
        let note = self.store.note(id)?;
        if note.is_trashed() {
            return None;
        }
        let page_id = sync::mapped_remote_id(&self.sync.data.workspace, SyncKind::Note, id)?;
        Some(CommentContext {
            owner_user_id: my_id,
            page_id: page_id.clone(),
            key: format!("{my_id}:{page_id}"),
            can_edit: true,
            is_owner: true,
            local_note: Some(id),
        })
    }

    fn history_remote_context(&self) -> Option<(String, i64, String, bool)> {
        let (_, _, my_id) = self.social_auth()?;
        if let Some(key) = self.selected_shared.as_ref() {
            return Some((
                format!("{}:{}", key.owner_user_id, key.page_id),
                key.owner_user_id,
                key.page_id.clone(),
                self.shared_page_can_edit(),
            ));
        }
        let id = self.selected_note?;
        let note = self.store.note(id)?;
        if note.is_trashed() {
            return None;
        }
        let page_id = sync::mapped_remote_id(&self.sync.data.workspace, SyncKind::Note, id)?;
        Some((format!("{my_id}:{page_id}"), my_id, page_id, true))
    }

    pub fn open_comments(&mut self) {
        self.social.comments_open = true;
        self.social.editing_comment = None;
        self.social.mention_open = false;
        self.history_open = false;
        self.note_menu_open = false;
        self.refresh_comments_now();
    }

    pub fn close_comments(&mut self) {
        self.social.comments_open = false;
        self.social.mention_open = false;
        self.social.editing_comment = None;
    }

    pub fn refresh_comments_now(&mut self) {
        let Some((base, token, _)) = self.social_auth() else {
            return;
        };
        let Some(ctx) = self.comment_context() else {
            return;
        };
        let key = ctx.key.clone();
        self.social.comments_key = Some(key.clone());
        if !self.social.comments_loaded {
            self.social.comments_loading = true;
        }
        self.social.comments_error = None;
        let b = base.clone();
        let t = token.clone();
        let owner = ctx.owner_user_id;
        let page = ctx.page_id.clone();
        let k = key.clone();
        self.spawn_social(move || SocialEvent::Comments {
            key: k,
            result: sync::fetch_comments_request(&b, &t, owner, &page),
        });
        if self.social.collaborators_key.as_deref() != Some(key.as_str()) {
            self.social.collaborators_key = Some(key.clone());
            let b = base;
            let t = token;
            let owner = ctx.owner_user_id;
            let page = ctx.page_id;
            self.spawn_social(move || SocialEvent::Collaborators {
                key,
                result: sync::fetch_collaborators_request(&b, &t, owner, &page),
            });
        }
    }

    pub fn retry_comments(&mut self) {
        self.social.comments_loaded = false;
        self.refresh_comments_now();
    }

    pub fn comment_draft_changed(&mut self) {
        let text = self.social.comment_draft.text.clone();
        let (_, focus) = self.social.comment_draft.range();
        let end = focus.min(text.len());
        let before = &text[..end];
        if let Some(at) = before.rfind('@') {
            let prev_ok = at == 0
                || before[..at]
                    .chars()
                    .next_back()
                    .is_none_or(|c| c.is_whitespace());
            let query = &before[at + 1..];
            if prev_ok && !query.chars().any(char::is_whitespace) && query.len() <= 40 {
                self.social.mention_open = true;
                self.social.mention_query = query.to_lowercase();
                self.social.mention_start = at;
                self.social.mention_end = end;
                return;
            }
        }
        self.social.mention_open = false;
        self.social.mention_query.clear();
    }

    pub fn comment_select_mention(&mut self, user: sync::Collaborator) {
        let text = self.social.comment_draft.text.clone();
        let start = self.social.mention_start.min(text.len());
        let end = self.social.mention_end.min(text.len()).max(start);
        let name = if user.name.trim().is_empty() {
            user.email.clone()
        } else {
            user.name.trim().to_string()
        };
        let inserted = format!("@{name} ");
        let mut next = String::with_capacity(text.len() + inserted.len());
        next.push_str(&text[..start]);
        next.push_str(&inserted);
        next.push_str(&text[end..]);
        let caret = start + inserted.len();
        self.social.comment_draft.replace_text(next);
        self.social.comment_draft.set_selection(caret, caret);
        if !self.social.pending_mentions.iter().any(|u| u.id == user.id) {
            self.social.pending_mentions.push(user);
        }
        self.social.mention_open = false;
        self.social.mention_query.clear();
    }

    pub fn mention_suggestions(&self) -> Vec<&sync::Collaborator> {
        let my_id = self.sync.data.session.as_ref().map(|s| s.user.id);
        let query = self.social.mention_query.trim();
        self.social
            .collaborators
            .iter()
            .filter(|c| Some(c.id) != my_id)
            .filter(|c| {
                query.is_empty()
                    || c.name.to_lowercase().contains(query)
                    || c.email.to_lowercase().contains(query)
            })
            .take(6)
            .collect()
    }

    pub fn cancel_comment_reply(&mut self) {
        self.social.reply_to = None;
        self.social.quote = None;
    }

    pub fn start_comment_reply(&mut self, id: i64) {
        self.social.reply_to = Some(id);
        self.social.editing_comment = None;
    }

    pub fn submit_comment(&mut self) {
        if self.social.submitting {
            return;
        }
        let body = self.social.comment_draft.text.trim().to_string();
        if body.is_empty() {
            return;
        }
        let Some((base, token, _)) = self.social_auth() else {
            self.toast("Sign in with Ocean to comment");
            return;
        };
        let Some(ctx) = self.comment_context() else {
            self.toast("Sync this page before commenting");
            return;
        };
        if !ctx.can_edit {
            self.toast("This page is view-only");
            return;
        }
        let mentions: Vec<i64> = self
            .social
            .pending_mentions
            .iter()
            .filter(|user| {
                let name = if user.name.trim().is_empty() {
                    user.email.as_str()
                } else {
                    user.name.trim()
                };
                body.contains(&format!("@{name}"))
            })
            .map(|u| u.id)
            .collect();
        let key = ctx.key.clone();
        let quote = self.social.quote.clone();
        let parent = self.social.reply_to;
        self.social.submitting = true;
        self.social.comments_error = None;
        let owner = ctx.owner_user_id;
        let page = ctx.page_id;
        self.spawn_social(move || {
            let result = sync::create_comment_request(
                &base,
                &token,
                owner,
                &page,
                &body,
                quote.as_deref(),
                parent,
                &mentions,
            )
            .map(|_| ());
            SocialEvent::CommentChanged {
                key,
                action: "create",
                result,
            }
        });
    }

    pub fn comment_begin_edit(&mut self, id: i64) {
        let Some(comment) = self.social.comments.iter().find(|c| c.id == id) else {
            return;
        };
        self.social.editing_comment = Some((id, TextEdit::new(comment.body.clone())));
    }

    pub fn comment_cancel_edit(&mut self) {
        self.social.editing_comment = None;
    }

    pub fn comment_commit_edit(&mut self) {
        let Some((id, edit)) = self.social.editing_comment.as_ref() else {
            return;
        };
        let id = *id;
        let body = edit.text.trim().to_string();
        if body.is_empty() {
            return;
        }
        let Some((base, token, _)) = self.social_auth() else {
            return;
        };
        let Some(ctx) = self.comment_context() else {
            return;
        };
        self.social.comment_busy_id = Some(id);
        self.spawn_social(move || SocialEvent::CommentChanged {
            key: ctx.key,
            action: "edit",
            result: sync::update_comment_request(&base, &token, id, &body).map(|_| ()),
        });
    }

    pub fn comment_delete(&mut self, id: i64) {
        let Some((base, token, _)) = self.social_auth() else {
            return;
        };
        let Some(ctx) = self.comment_context() else {
            return;
        };
        self.social.comment_busy_id = Some(id);
        self.spawn_social(move || SocialEvent::CommentChanged {
            key: ctx.key,
            action: "delete",
            result: sync::delete_comment_request(&base, &token, id),
        });
    }

    pub fn comment_set_resolved(&mut self, id: i64, resolved: bool) {
        let Some((base, token, _)) = self.social_auth() else {
            return;
        };
        let Some(ctx) = self.comment_context() else {
            return;
        };
        self.social.comment_busy_id = Some(id);
        self.spawn_social(move || SocialEvent::CommentChanged {
            key: ctx.key,
            action: "resolve",
            result: sync::resolve_comment_request(&base, &token, id, resolved).map(|_| ()),
        });
    }

    pub fn open_notifications(&mut self) {
        self.social.notifications_open = true;
        self.refresh_notifications_now();
    }

    pub fn close_notifications(&mut self) {
        self.social.notifications_open = false;
    }

    pub fn toggle_notifications(&mut self) {
        if self.social.notifications_open {
            self.close_notifications();
        } else {
            self.open_notifications();
        }
    }

    pub fn refresh_notifications_now(&mut self) {
        let Some((base, token, _)) = self.social_auth() else {
            return;
        };
        if self.social.notifications_loading {
            return;
        }
        self.social.notifications_loading = true;
        self.social.notifications_error = None;
        self.social.notifications_generation += 1;
        self.spawn_social(move || SocialEvent::Notifications {
            result: sync::fetch_notifications_request(&base, &token, None),
        });
    }

    pub fn mark_notification_read(&mut self, id: i64) {
        let Some((base, token, _)) = self.social_auth() else {
            return;
        };
        if let Some(item) = self.social.notifications.iter_mut().find(|n| n.id == id)
            && !item.read
        {
            item.read = true;
            self.social.unread_count = (self.social.unread_count - 1).max(0);
        }
        self.spawn_social(move || SocialEvent::NotificationsMarked {
            result: sync::mark_notification_read_request(&base, &token, id),
        });
    }

    pub fn mark_all_notifications_read(&mut self) {
        let Some((base, token, _)) = self.social_auth() else {
            return;
        };
        if self.social.unread_count == 0 && self.social.notifications.iter().all(|n| n.read) {
            return;
        }
        for item in &mut self.social.notifications {
            item.read = true;
        }
        self.social.unread_count = 0;
        self.spawn_social(move || SocialEvent::NotificationsMarked {
            result: sync::mark_all_notifications_read_request(&base, &token),
        });
        self.toast("All caught up");
    }

    pub fn notification_clicked(&mut self, id: i64, tx: &mut Tx) {
        let Some(item) = self
            .social
            .notifications
            .iter()
            .find(|n| n.id == id)
            .cloned()
        else {
            return;
        };
        self.mark_notification_read(id);
        self.social.notifications_open = false;
        match item.kind.as_str() {
            "comment" | "mention" => {
                if let (Some(owner), Some(page)) = (item.owner_user_id, item.page_id) {
                    let my_id = self.sync.data.session.as_ref().map(|s| s.user.id);
                    if Some(owner) == my_id {
                        if let Some(local_id) =
                            sync::mapped_local_id(&self.sync.data.workspace, SyncKind::Note, &page)
                        {
                            self.select_note(local_id, tx);
                            self.social.comments_open = true;
                            self.open_comments();
                            return;
                        }
                    } else {
                        self.selected_shared = Some(crate::sharing::SharedKey {
                            owner_user_id: owner,
                            page_id: page.clone(),
                        });
                        self.section = Section::Notes;
                        self.trash_open = false;
                        self.select_shared_page(owner, &page, tx);
                        self.open_comments();
                        return;
                    }
                }
                self.toast("That page isn't available anymore");
            }
            "invitation" => {
                self.section = Section::Notes;
                self.refresh_shared_workspace();
                self.toast("Open Invitations in the sidebar to respond");
            }
            "invite_accepted" | "invite_declined" | "share_revoked" => {
                self.refresh_shared_workspace();
                if item.kind == "share_revoked" {
                    self.toast("Sharing access changed");
                }
            }
            _ => {
                self.toast(if item.title.is_empty() {
                    "Notification"
                } else {
                    &item.title
                });
            }
        }
    }

    pub fn history_remote_revisions(&self) -> Option<&[sync::HistoryRevision]> {
        let key = self.history_remote_context()?.0;
        if self.social.history_remote_loaded_key.as_deref() == Some(key.as_str()) {
            Some(&self.social.history_remote)
        } else {
            None
        }
    }

    pub fn restore_remote_history_revision(&mut self, rev: &sync::HistoryRevision) {
        if let Some(key) = self.selected_shared.clone() {
            if !self.shared_page_can_edit() {
                self.toast("This page is view-only");
                return;
            }
            if let Some(draft) = self.shared.draft.as_mut() {
                draft.title.replace_text(rev.title.clone());
                draft.body.replace_text(rev.body.clone());
                let _ = key;
                self.history_open = false;
                self.toast("Version restored");
            }
            return;
        }
        let Some(id) = self.selected_note else {
            return;
        };
        let Some(note) = self.store.note(id).cloned() else {
            return;
        };
        let before = self.begin_change();
        let now = self.now_ms();
        self.record_history_note(&note, now, "restore", true);
        if let Some(current) = self.store.note_mut(id) {
            current.title = rev.title.clone();
            current.body = rev.body.clone();
            current.updated_ms = now;
        }
        if let Some(draft) = self.note_drafts.get_mut(&id) {
            draft.title.replace_text(rev.title.clone());
            draft.body.replace_text(rev.body.clone());
        }
        self.commit_change("restore version", before);
        self.touch();
        self.nudge_sync();
        self.history_open = false;
        self.toast("Version restored");
    }

    pub fn poll_social(&mut self, clock: f64, _now: i64, tx: &mut Tx) -> bool {
        let mut changed = false;
        let events: Vec<SocialEvent> = self.social.rx.try_iter().collect::<Vec<_>>();
        let _ = TryRecvError::Empty;
        let mut need_comments_refresh = false;
        for event in events {
            match event {
                SocialEvent::Comments { key, result } => {
                    if self.social.comments_key.as_deref() == Some(key.as_str()) {
                        self.social.comments_loading = false;
                        match result {
                            Ok(comments) => {
                                self.social.comments = comments;
                                self.social.comments_loaded = true;
                                self.social.comments_error = None;
                            }
                            Err(err) => self.social.comments_error = Some(err),
                        }
                        changed = true;
                    }
                }
                SocialEvent::Collaborators { key, result } => {
                    if self.social.collaborators_key.as_deref() == Some(key.as_str())
                        && let Ok(list) = result
                    {
                        self.social.collaborators = list;
                    }
                }
                SocialEvent::CommentChanged {
                    key,
                    action,
                    result,
                } => {
                    if action == "create" {
                        self.social.submitting = false;
                    }
                    if matches!(action, "edit" | "delete" | "resolve") {
                        self.social.comment_busy_id = None;
                    }
                    match result {
                        Ok(()) => {
                            if action == "create" {
                                self.social.comment_draft.replace_text("");
                                self.social.reply_to = None;
                                self.social.quote = None;
                                self.social.pending_mentions.clear();
                                self.social.mention_open = false;
                            }
                            if action == "edit" {
                                self.social.editing_comment = None;
                            }
                            if self.social.comments_key.as_deref() == Some(key.as_str()) {
                                need_comments_refresh = true;
                            }
                        }
                        Err(err) => {
                            self.social.comments_error = Some(err.clone());
                            self.toast(err);
                        }
                    }
                    changed = true;
                }
                SocialEvent::Notifications { result } => {
                    self.social.notifications_loading = false;
                    match result {
                        Ok(page) => {
                            let mut new_unread = Vec::new();
                            for item in &page.notifications {
                                if item.id > self.social.last_notification_id && !item.read {
                                    new_unread.push(item.clone());
                                }
                            }
                            let was_loaded = self.social.notifications_fetched_once;
                            self.social.last_notification_id = self
                                .social
                                .last_notification_id
                                .max(page.notifications.iter().map(|n| n.id).max().unwrap_or(0));
                            self.social.notifications = page.notifications;
                            self.social.unread_count = page.unread_count.max(0);
                            self.social.notifications_loaded = true;
                            self.social.notifications_error = None;
                            self.social.notifications_fetched_once = true;
                            if was_loaded
                                && !new_unread.is_empty()
                                && self.hidden_to_tray
                                && self.store.settings.desktop_social_notifications
                            {
                                let summary = if new_unread.len() == 1 {
                                    new_unread[0].title.clone()
                                } else {
                                    format!("{} new notifications", new_unread.len())
                                };
                                self.realtime();
                                crate::tray::notify_info("Sol notifications", &summary);
                            }
                            changed = true;
                        }
                        Err(err) => {
                            self.social.notifications_error = Some(err);
                            self.social.notifications_loading = false;
                            changed = true;
                        }
                    }
                    if self.social.notifications_dirty {
                        self.social.notifications_dirty = false;
                        self.refresh_notifications_now();
                        self.social.next_notifications_refresh =
                            Some(clock + self.notifications_poll_interval());
                    }
                }
                SocialEvent::NotificationsMarked { result } => {
                    if let Err(err) = result {
                        self.toast(err);
                    }
                }
                SocialEvent::History { key, result } => {
                    if self.social.history_remote_loading {
                        self.social.history_remote_loading = false;
                    }
                    if self.social.history_remote_key.as_deref() == Some(key.as_str()) {
                        match result {
                            Ok(list) => {
                                self.social.history_remote = list;
                                self.social.history_remote_loaded_key = Some(key);
                                self.social.history_remote_error = None;
                            }
                            Err(err) => self.social.history_remote_error = Some(err),
                        }
                        changed = true;
                    }
                }
            }
        }

        // Keep the comments drawer in sync with its target page (push-driven while connected).
        let comments_interval = self.comments_poll_interval();
        if self.social.comments_open {
            if let Some(ctx) = self.comment_context() {
                let key = ctx.key;
                if self.social.comments_key.as_deref() != Some(key.as_str()) {
                    self.social.comments.clear();
                    self.social.comments_loaded = false;
                    self.social.collaborators.clear();
                    self.social.collaborators_key = None;
                    self.social.editing_comment = None;
                    self.social.reply_to = None;
                    self.social.quote = None;
                    self.social.pending_mentions.clear();
                    self.social.mention_open = false;
                    self.refresh_comments_now();
                    self.social.next_refresh = Some(clock + comments_interval);
                    changed = true;
                } else if need_comments_refresh
                    || self.social.next_refresh.is_none_or(|at| clock >= at)
                {
                    self.refresh_comments_now();
                    self.social.next_refresh = Some(clock + comments_interval);
                }
                if self.realtime() {
                    let at = self
                        .social
                        .next_refresh
                        .unwrap_or(clock + comments_interval);
                    tx.wake_after_key(WAKE_SOCIAL, Duration::from_secs_f64((at - clock).max(0.05)));
                }
            } else {
                self.social.comments_loading = false;
                self.social.comments_key = None;
            }
        } else {
            self.social.next_refresh = None;
        }

        // Unread badge / window refresh (push-driven while the socket is healthy).
        let notifications_interval = self.notifications_poll_interval();
        if self.social_auth().is_some() && (self.sync.auto_sync || self.social.notifications_open) {
            if self
                .social
                .next_notifications_refresh
                .is_none_or(|at| clock >= at)
            {
                self.refresh_notifications_now();
                self.social.next_notifications_refresh = Some(clock + notifications_interval);
            }
            if self.realtime() {
                let at = self
                    .social
                    .next_notifications_refresh
                    .unwrap_or(clock + notifications_interval);
                tx.wake_after_key(WAKE_SOCIAL, Duration::from_secs_f64((at - clock).max(0.05)));
            }
        }

        // Remote history for synced / shared pages when the history drawer is open.
        if self.history_open {
            if let Some((key, owner, page, _)) = self.history_remote_context()
                && self.social.history_remote_loaded_key.as_deref() != Some(key.as_str())
                && !self.social.history_remote_loading
                && let Some((base, token, _)) = self.social_auth()
            {
                self.social.history_remote_key = Some(key.clone());
                self.social.history_remote_loading = true;
                self.social.history_remote_error = None;
                self.spawn_social(move || SocialEvent::History {
                    key: key.clone(),
                    result: sync::fetch_history_request(&base, &token, owner, &page),
                });
            }
        } else {
            self.social.history_remote_loading = false;
            self.social.history_remote_key = None;
            self.social.history_remote_loaded_key = None;
        }

        changed
    }
}
