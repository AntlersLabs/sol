//! Client-side sharing and live collaboration state for Sol.
//!
//! Pages and page groups are shared by Ocean account email. Shared pages (including every page
//! in a shared group) are live-edited through short polling polls that carry presence, cursor
//! positions and last-writer-safe edits against the page's last known revision.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use rune::{TextEdit, Tx, WakeKey};
use serde_json::Value;

use crate::app::State;
use crate::model::GroupKind;
use crate::realtime::PageKey;
use crate::sync::{self, SyncKind};

/// How often the shared-with-me list refreshes in the background while signed in.
const SHARED_REFRESH_SECONDS: f64 = 10.0;
/// Fallback cadence for the shared-with-me list while the realtime socket is healthy.
const SHARED_REFRESH_REALTIME_SECONDS: f64 = 120.0;
/// How often an open collaborative page polls for edits and presence.
const COLLAB_POLL_SECONDS: f64 = 0.75;
/// How long a collaborative poll sent over the WebSocket may stay unanswered before falling back.
const COLLAB_WS_TIMEOUT_SECONDS: f64 = 5.0;
/// How long after an edit presence still says "typing…".
const TYPING_HOLD_SECONDS: f64 = 1.5;
const WAKE_SHARED: WakeKey = WakeKey::new(7);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareKind {
    Page,
    Group,
    Event,
    Todo,
    TodoGroup,
    Alarm,
    AlarmGroup,
}

impl ShareKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ShareKind::Page => "page",
            ShareKind::Group => "group",
            ShareKind::Event => "event",
            ShareKind::Todo => "todo",
            ShareKind::TodoGroup => "todo_group",
            ShareKind::Alarm => "alarm",
            ShareKind::AlarmGroup => "alarm_group",
        }
    }

    pub fn sync_kind(self) -> SyncKind {
        match self {
            ShareKind::Page => SyncKind::Note,
            ShareKind::Group => SyncKind::PageGroup,
            ShareKind::Event => SyncKind::CalendarEvent,
            ShareKind::Todo => SyncKind::Todo,
            ShareKind::TodoGroup => SyncKind::TodoGroup,
            ShareKind::Alarm => SyncKind::Alarm,
            ShareKind::AlarmGroup => SyncKind::AlarmGroup,
        }
    }

    /// Calendar events are view-only and alarms have no permission levels.
    pub fn is_fixed_permission(self) -> bool {
        matches!(
            self,
            ShareKind::Event | ShareKind::Alarm | ShareKind::AlarmGroup
        )
    }

    pub fn is_alarm(self) -> bool {
        matches!(self, ShareKind::Alarm | ShareKind::AlarmGroup)
    }
}

pub enum SharedActionEvent {
    TodoUpdated {
        generation: u64,
        owner_user_id: i64,
        todo_id: String,
        result: Result<(), String>,
    },
    TodoDeleted {
        generation: u64,
        owner_user_id: i64,
        todo_id: String,
        result: Result<(), String>,
    },
    TodoCreated {
        generation: u64,
        owner_user_id: i64,
        record_id: String,
        result: Result<(), String>,
    },
    AlarmUpdated {
        generation: u64,
        owner_user_id: i64,
        alarm_id: String,
        message: Option<String>,
        result: Result<(), String>,
    },
    AlarmDeleted {
        generation: u64,
        owner_user_id: i64,
        alarm_id: String,
        result: Result<(), String>,
    },
    AlarmSaved {
        generation: u64,
        owner_user_id: i64,
        alarm_id: Option<String>,
        result: Result<(), String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SharedKey {
    pub owner_user_id: i64,
    pub page_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollabStatus {
    Connecting,
    Live,
    Reconnecting,
    Ended,
}

pub enum SharedWorkspaceEvent {
    Loaded {
        generation: u64,
        result: Result<sync::SharedWorkspace, String>,
    },
}

pub enum ShareEvent {
    SharesLoaded {
        generation: u64,
        result: Result<Vec<sync::ShareRecord>, String>,
    },
    ShareCreated {
        generation: u64,
        result: Result<sync::ShareRecord, String>,
    },
    ShareDeleted {
        generation: u64,
        share_id: i64,
        result: Result<(), String>,
    },
    PermissionChanged {
        generation: u64,
        share_id: i64,
        result: Result<sync::ShareRecord, String>,
    },
}

pub enum SharedDeleteEvent {
    Deleted {
        generation: u64,
        key: SharedKey,
        result: Result<(), String>,
    },
}

pub enum SearchEvent {
    Updated {
        generation: u64,
        query: String,
        result: Result<Vec<sync::DirectoryUser>, String>,
    },
}

pub enum InvitationEvent {
    Handled {
        generation: u64,
        invitation_id: i64,
        accepted: bool,
        result: Result<(), String>,
    },
}

pub enum CollabEvent {
    Polled {
        generation: u64,
        result: Result<sync::CollabPoll, sync::CollabPollError>,
    },
}

/// Draft buffers for the currently open shared page (recipient view).
pub struct SharedDraft {
    pub title: TextEdit,
    pub body: TextEdit,
}

pub struct ShareDialog {
    pub kind: ShareKind,
    pub local_id: u64,
    pub resource_id: String,
    pub title: String,
    /// Search text for internal people (name or email).
    pub query: TextEdit,
    /// Selected person from the suggestion list, if any.
    pub selected_user: Option<sync::DirectoryUser>,
    pub suggestions: Vec<sync::DirectoryUser>,
    pub searching: bool,
    pub search_error: Option<String>,
    pub shares: Vec<sync::ShareRecord>,
    /// Permission applied to the next invitation (and re-invites): read / edit / delete.
    pub permission: String,
    pub loading: bool,
    pub loaded: bool,
    pub submitting: bool,
    pub removing: Option<i64>,
    pub permission_pending: Option<i64>,
    pub error: Option<String>,
    pub notice: Option<String>,
}

pub struct CollabSession {
    pub key: SharedKey,
    pub owner_name: String,
    pub owner_email: String,
    /// Local note id when the open page is this account's own shared page.
    pub local_note: Option<u64>,
    pub shared_via_group: bool,
    pub can_delete: bool,
    pub can_edit: bool,
    pub permission: String,
    pub rev: i64,
    pub title_base: String,
    pub body_base: String,
    pub opened_title: String,
    pub opened_body: String,
    pub presence: Vec<sync::CollabPresence>,
    pub status: CollabStatus,
    pub error: Option<String>,
    pub last_activity_clock: f64,
    pub last_title_seen: String,
    pub last_body_seen: String,
    pub last_field: Option<String>,
    pub needs_base: bool,
    pub in_flight: bool,
    pub next_poll_at: f64,
    pub generation: u64,
    pub rx: Option<Receiver<CollabEvent>>,
    /// Request id + start clock for a collaborative poll currently in flight over the WebSocket.
    pub pending_ws: Option<(u64, f64)>,
    /// Next poll goes over HTTP once (after a WebSocket timeout) before trying the socket again.
    pub force_http_once: bool,
}

pub struct SharedUi {
    pub workspace: sync::SharedWorkspace,
    pub workspace_loaded: bool,
    pub workspace_loading: bool,
    pub workspace_refresh_again: bool,
    pub workspace_error: Option<String>,
    pub workspace_rx: Option<Receiver<SharedWorkspaceEvent>>,
    pub workspace_generation: u64,
    pub next_workspace_fetch: Option<f64>,
    /// Locally collapsed shared groups (`owner:group` keys).
    pub collapsed_groups: Vec<String>,
    pub draft: Option<SharedDraft>,
    pub dialog: Option<ShareDialog>,
    pub share_rx: Option<Receiver<ShareEvent>>,
    pub share_generation: u64,
    pub collab: Option<CollabSession>,
    pub collab_generation: u64,
    /// Monotonic id for collaborative polls sent over the realtime socket.
    pub next_collab_request_id: u64,
    /// Whether the compact "Who's here" popover is open from the header cluster.
    pub people_open: bool,
    /// Debounced internal-user directory search for the Share dialog.
    pub search_rx: Option<Receiver<SearchEvent>>,
    pub search_generation: u64,
    pub search_due_at: Option<f64>,
    /// Recipient response to a pending invitation (accept/decline worker).
    pub invitation_rx: Option<Receiver<InvitationEvent>>,
    pub invitation_generation: u64,
    /// `(invitation id, accepting)` while a response is in flight.
    pub invitation_pending: Option<(i64, bool)>,
    /// Recipient delete of a shared page (when permission includes delete).
    pub delete_rx: Option<Receiver<SharedDeleteEvent>>,
    pub delete_generation: u64,
    pub delete_pending: bool,
    /// Inline title editor for a shared to-do (owner id + to-do id, buffer).
    pub todo_edit: Option<(crate::sync::SharedTodoKey, TextEdit)>,
    /// Background mutations of shared to-dos and shared alarms.
    pub action_rx: Option<Receiver<SharedActionEvent>>,
    pub action_tx: Option<mpsc::Sender<SharedActionEvent>>,
    pub action_generation: u64,
    /// Shared alarm occurrences already handled (dismissed/snoozed) this session.
    pub shared_handled: std::collections::HashMap<crate::sync::SharedAlarmKey, i64>,
    /// Shared to-do reminders already announced for their current remind instant.
    pub shared_reminded: std::collections::HashMap<crate::sync::SharedTodoKey, i64>,
}

impl Default for SharedUi {
    fn default() -> Self {
        Self::new()
    }
}

impl SharedUi {
    pub fn new() -> Self {
        Self {
            workspace: sync::SharedWorkspace::default(),
            workspace_loaded: false,
            workspace_loading: false,
            workspace_refresh_again: false,
            workspace_error: None,
            workspace_rx: None,
            workspace_generation: 0,
            next_workspace_fetch: None,
            collapsed_groups: Vec::new(),
            draft: None,
            dialog: None,
            share_rx: None,
            share_generation: 0,
            collab: None,
            collab_generation: 0,
            next_collab_request_id: 0,
            people_open: false,
            search_rx: None,
            search_generation: 0,
            search_due_at: None,
            invitation_rx: None,
            invitation_generation: 0,
            invitation_pending: None,
            delete_rx: None,
            delete_generation: 0,
            delete_pending: false,
            todo_edit: None,
            action_rx: None,
            action_tx: None,
            action_generation: 0,
            shared_handled: std::collections::HashMap::new(),
            shared_reminded: std::collections::HashMap::new(),
        }
    }
}

struct CollabTarget {
    key: SharedKey,
    owner_name: String,
    owner_email: String,
    local_note: Option<u64>,
    shared_via_group: bool,
    permission: String,
    can_edit: bool,
    initial_title: String,
    initial_body: String,
}

fn floor_boundary(text: &str, mut index: usize) -> usize {
    index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// Replaces a text field's contents while keeping the caret near where it was.
pub fn replace_preserving_caret(edit: &mut TextEdit, new_text: &str) {
    if edit.text == new_text {
        return;
    }
    let anchor = floor_boundary(new_text, edit.anchor);
    let focus = floor_boundary(new_text, edit.focus);
    edit.replace_text(new_text.to_string());
    edit.anchor = anchor;
    edit.focus = focus;
}

fn shared_group_key(owner_user_id: i64, group_id: &str) -> String {
    format!("{owner_user_id}:{group_id}")
}

impl State {
    fn persist_shared_sync_state(&self) {
        if let Some(store) = &self.sync.store {
            let _ = store.save(&self.sync.data);
        }
    }

    /// Starts a background sync soon when a change should propagate to collaborators quickly.
    pub(crate) fn nudge_sync(&mut self) {
        if self.sync.data.signed_in() && self.sync.rx.is_none() {
            self.start_sync(false);
        }
    }

    fn workspace_base_note_text(&self, page_id: &str) -> Option<(String, String)> {
        let key = format!("note:{page_id}");
        let data = self.sync.data.workspace.base.get(&key)?.data.as_ref()?;
        Some((
            data.get("title")?.as_str()?.to_string(),
            data.get("body")?.as_str()?.to_string(),
        ))
    }

    fn stop_collab_session(&mut self) {
        self.shared.collab.take();
        self.shared.collab_generation += 1;
        self.shared.people_open = false;
    }

    /// Clears all account-scoped sharing state (sign-out, session expiry, account switch).
    pub fn reset_shared_state(&mut self) {
        self.selected_shared = None;
        self.shared.workspace = sync::SharedWorkspace::default();
        self.shared.workspace_loaded = false;
        self.shared.workspace_loading = false;
        self.shared.workspace_refresh_again = false;
        self.shared.workspace_error = None;
        self.shared.workspace_rx = None;
        self.shared.workspace_generation += 1;
        self.shared.next_workspace_fetch = None;
        self.shared.collapsed_groups.clear();
        self.shared.draft = None;
        self.shared.dialog = None;
        self.shared.share_rx = None;
        self.shared.share_generation += 1;
        self.shared.people_open = false;
        self.shared.search_rx = None;
        self.shared.search_generation += 1;
        self.shared.search_due_at = None;
        self.shared.invitation_rx = None;
        self.shared.invitation_generation += 1;
        self.shared.invitation_pending = None;
        self.shared.delete_rx = None;
        self.shared.delete_generation += 1;
        self.shared.delete_pending = false;
        self.shared.todo_edit = None;
        self.shared.action_rx = None;
        self.shared.action_tx = None;
        self.shared.action_generation += 1;
        self.shared.shared_handled.clear();
        self.shared.shared_reminded.clear();
        self.calendar.shared_view = None;
        self.realtime.stop();
        self.stop_collab_session();
    }

    fn collab_texts(&self, local_note: Option<u64>) -> Option<(String, String)> {
        if let Some(id) = local_note {
            self.note_drafts
                .get(&id)
                .map(|draft| (draft.title.text.clone(), draft.body.text.clone()))
        } else {
            self.shared
                .draft
                .as_ref()
                .map(|draft| (draft.title.text.clone(), draft.body.text.clone()))
        }
    }

    fn apply_collab_remote(
        &mut self,
        local_note: Option<u64>,
        title: Option<&str>,
        body: Option<&str>,
        updated_ms: i64,
    ) {
        if let Some(id) = local_note {
            let mut store_changed = false;
            if let Some(draft) = self.note_drafts.get_mut(&id) {
                if let Some(title) = title {
                    replace_preserving_caret(&mut draft.title, title);
                }
                if let Some(body) = body {
                    replace_preserving_caret(&mut draft.body, body);
                }
            }
            if let Some(note) = self.store.note_mut(id) {
                if let Some(title) = title
                    && note.title != title
                {
                    note.title = title.to_string();
                    store_changed = true;
                }
                if let Some(body) = body
                    && note.body != body
                {
                    note.body = body.to_string();
                    store_changed = true;
                }
                if store_changed {
                    note.updated_ms = note.updated_ms.max(updated_ms);
                }
            }
            if store_changed {
                self.touch();
            }
        } else if let Some(draft) = self.shared.draft.as_mut() {
            if let Some(title) = title {
                replace_preserving_caret(&mut draft.title, title);
            }
            if let Some(body) = body {
                replace_preserving_caret(&mut draft.body, body);
            }
            self.shared_last_draft = Some((draft.title.text.clone(), draft.body.text.clone()));
            self.shared_undo_pending = None;
        }
    }

    // ----- shared workspace -------------------------------------------------

    /// Refreshes the shared-with-me and shared-by-me lists in the background.
    pub fn refresh_shared_workspace(&mut self) {
        if !self.sync.data.signed_in() {
            return;
        }
        if self.shared.workspace_loading {
            self.shared.workspace_refresh_again = true;
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        self.shared.workspace_generation += 1;
        let generation = self.shared.workspace_generation;
        self.shared.workspace_loading = true;
        self.shared.workspace_rx = None;
        let (sender, receiver) = mpsc::channel();
        self.shared.workspace_rx = Some(receiver);
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::fetch_shared_workspace_request(&base_url, &session.token);
            let _ = sender.send(SharedWorkspaceEvent::Loaded { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    fn apply_shared_workspace(&mut self, workspace: sync::SharedWorkspace) {
        let previous = std::mem::replace(&mut self.shared.workspace, workspace);
        self.shared.workspace_loaded = true;
        self.shared.workspace_error = None;
        if let Some((key, _)) = &self.shared.todo_edit
            && !self
                .shared
                .workspace
                .with_me
                .todos
                .iter()
                .any(|todo| todo.owner_user_id == key.owner_user_id && todo.todo_id == key.todo_id)
        {
            self.shared.todo_edit = None;
        }
        if let Some(view) = &self.calendar.shared_view
            && !self.shared.workspace.with_me.events.iter().any(|event| {
                event.owner_user_id == view.owner_user_id && event.event_id == view.event_id
            })
        {
            self.calendar.shared_view = None;
        }

        if let Some(key) = self.selected_shared.clone() {
            if self.shared.workspace.with_me.pages.iter().any(|page| {
                page.owner_user_id == key.owner_user_id
                    && page.page_id == key.page_id
                    && !page.can_edit()
            }) {
                self.note_preview = true;
                self.format_shortcuts_open = false;
            }
            let existed =
                previous.with_me.pages.iter().any(|page| {
                    page.owner_user_id == key.owner_user_id && page.page_id == key.page_id
                });
            let exists =
                self.shared.workspace.with_me.pages.iter().any(|page| {
                    page.owner_user_id == key.owner_user_id && page.page_id == key.page_id
                });
            if existed && !exists {
                self.selected_shared = None;
                self.shared.draft = None;
                self.stop_collab_session();
                if self.section == crate::app::Section::Notes {
                    self.selected_note = self
                        .store
                        .notes_in_sidebar_order()
                        .first()
                        .map(|note| note.id);
                }
                self.toast("This page is no longer shared with you");
            }
        }
    }

    fn poll_shared_workspace(&mut self) -> bool {
        let Some(rx) = self.shared.workspace_rx.as_ref() else {
            return false;
        };
        let outcome = match rx.try_recv() {
            Ok(event) => Some(event),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.shared.workspace_rx = None;
                self.shared.workspace_loading = false;
                if self.sync.data.signed_in() {
                    self.shared.workspace_error =
                        Some("Couldn't load shared pages. Please try again.".into());
                }
                return true;
            }
        };
        let Some(SharedWorkspaceEvent::Loaded { generation, result }) = outcome else {
            return false;
        };
        if generation != self.shared.workspace_generation {
            return false;
        }
        self.shared.workspace_rx = None;
        self.shared.workspace_loading = false;
        match result {
            Ok(workspace) => self.apply_shared_workspace(workspace),
            Err(message) => {
                if self.sync.data.signed_in() {
                    self.shared.workspace_error = Some(sync::friendly_share_error(&message));
                }
            }
        }
        if self.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.loaded && !dialog.loading && !dialog.submitting && dialog.removing.is_none()
        }) {
            self.start_share_refresh();
        }
        if self.shared.workspace_refresh_again {
            self.shared.workspace_refresh_again = false;
            self.refresh_shared_workspace();
        }
        true
    }

    // ----- owner sharing dialog ---------------------------------------------

    /// Opens the Share dialog for one of the account's own pages.
    pub fn open_share_for_note(&mut self, id: u64, tx: &mut Tx) {
        self.open_share_dialog(ShareKind::Page, id, tx);
    }

    /// Opens the Share dialog for one of the account's own page groups.
    pub fn open_share_for_group(&mut self, id: u64, tx: &mut Tx) {
        self.open_share_dialog(ShareKind::Group, id, tx);
    }

    /// Opens the Share dialog for one of the account's own calendar events.
    pub fn open_share_for_event(&mut self, id: u64, tx: &mut Tx) {
        self.open_share_dialog(ShareKind::Event, id, tx);
    }

    /// Opens the Share dialog for one of the account's own to-dos.
    pub fn open_share_for_todo(&mut self, id: u64, tx: &mut Tx) {
        self.open_share_dialog(ShareKind::Todo, id, tx);
    }

    /// Opens the Share dialog for one of the account's own to-do groups.
    pub fn open_share_for_todo_group(&mut self, id: u64, tx: &mut Tx) {
        self.open_share_dialog(ShareKind::TodoGroup, id, tx);
    }

    /// Opens the Share dialog for one of the account's own alarms.
    pub fn open_share_for_alarm(&mut self, id: u64, tx: &mut Tx) {
        self.open_share_dialog(ShareKind::Alarm, id, tx);
    }

    /// Opens the Share dialog for one of the account's own alarm groups.
    pub fn open_share_for_alarm_group(&mut self, id: u64, tx: &mut Tx) {
        self.open_share_dialog(ShareKind::AlarmGroup, id, tx);
    }

    fn open_share_dialog(&mut self, kind: ShareKind, local_id: u64, tx: &mut Tx) {
        if self.sync.data.session.is_none() {
            self.open_account();
            self.toast("Sign in with Ocean to share");
            return;
        }
        let title = match kind {
            ShareKind::Page => match self.store.note(local_id) {
                Some(note) => {
                    let title = note.title.trim();
                    if title.is_empty() {
                        "Untitled".to_string()
                    } else {
                        title.to_string()
                    }
                }
                None => return,
            },
            ShareKind::Group => match self.store.page_group(local_id) {
                Some(group) => group.name.clone(),
                None => return,
            },
            ShareKind::Event => match self.store.event(local_id) {
                Some(event) => {
                    let title = event.title.trim();
                    if title.is_empty() {
                        "Untitled event".to_string()
                    } else {
                        title.to_string()
                    }
                }
                None => return,
            },
            ShareKind::Todo => match self.store.todo(local_id) {
                Some(todo) => {
                    let title = todo.title.trim();
                    if title.is_empty() {
                        "Untitled to-do".to_string()
                    } else {
                        title.to_string()
                    }
                }
                None => return,
            },
            ShareKind::TodoGroup => match self.store.group(GroupKind::Todos, local_id) {
                Some(group) => group.name.clone(),
                None => return,
            },
            ShareKind::Alarm => match self.store.alarm(local_id) {
                Some(alarm) => {
                    let label = alarm.label.trim();
                    if label.is_empty() {
                        "Untitled alarm".to_string()
                    } else {
                        label.to_string()
                    }
                }
                None => return,
            },
            ShareKind::AlarmGroup => match self.store.group(GroupKind::Alarms, local_id) {
                Some(group) => group.name.clone(),
                None => return,
            },
        };
        sync::ensure_mappings(&self.store, &mut self.sync.data.workspace);
        let Some(resource_id) =
            sync::mapped_remote_id(&self.sync.data.workspace, kind.sync_kind(), local_id)
        else {
            self.toast("Couldn't prepare this for sharing. Try again in a moment.");
            return;
        };
        self.persist_shared_sync_state();
        self.settings_open = false;
        self.account_open = false;
        self.group_editor = None;
        self.group_picker = None;
        self.alarm_editor = None;
        self.todo_edit = None;
        self.calendar.editor = None;
        if self.sync.rx.is_none() {
            self.start_sync(false);
        }
        self.shared.share_generation += 1;
        self.shared.share_rx = None;
        self.shared.people_open = false;
        self.format_shortcuts_open = false;
        self.shared.search_rx = None;
        self.shared.search_due_at = None;
        self.shared.search_generation += 1;
        self.shared.dialog = Some(ShareDialog {
            kind,
            local_id,
            resource_id,
            title,
            query: TextEdit::default(),
            selected_user: None,
            suggestions: Vec::new(),
            searching: false,
            search_error: None,
            shares: Vec::new(),
            permission: if kind == ShareKind::Event {
                sync::PERMISSION_READ.to_string()
            } else {
                sync::PERMISSION_EDIT.to_string()
            },
            loading: true,
            loaded: false,
            submitting: false,
            removing: None,
            permission_pending: None,
            error: None,
            notice: None,
        });
        self.start_share_fetch();
        tx.focus("share-email", false);
    }

    pub fn close_share_dialog(&mut self) {
        if self.shared.dialog.take().is_some() {
            self.shared.share_generation += 1;
            self.shared.share_rx = None;
            self.shared.search_generation += 1;
            self.shared.search_rx = None;
            self.shared.search_due_at = None;
        }
    }

    fn start_share_fetch(&mut self) {
        let Some(dialog) = self.shared.dialog.as_mut() else {
            return;
        };
        if dialog.submitting || dialog.removing.is_some() {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        dialog.loading = true;
        dialog.error = None;
        let kind = dialog.kind.as_str();
        let resource_id = dialog.resource_id.clone();
        self.shared.share_generation += 1;
        let generation = self.shared.share_generation;
        let (sender, receiver) = mpsc::channel();
        self.shared.share_rx = Some(receiver);
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::fetch_shares_request(&base_url, &session.token, kind, &resource_id);
            let _ = sender.send(ShareEvent::SharesLoaded { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    pub fn retry_share_dialog(&mut self) {
        self.start_share_fetch();
    }

    /// Background refresh of the open dialog's list (keeps statuses current without flicker).
    fn start_share_refresh(&mut self) {
        let Some(dialog) = self.shared.dialog.as_ref() else {
            return;
        };
        if dialog.loading || dialog.submitting || dialog.removing.is_some() {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let kind = dialog.kind.as_str();
        let resource_id = dialog.resource_id.clone();
        self.shared.share_generation += 1;
        let generation = self.shared.share_generation;
        let (sender, receiver) = mpsc::channel();
        self.shared.share_rx = Some(receiver);
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::fetch_shares_request(&base_url, &session.token, kind, &resource_id);
            let _ = sender.send(ShareEvent::SharesLoaded { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Sends an invitation to the selected internal Sol account.
    pub fn submit_share(&mut self) {
        let Some(dialog) = self.shared.dialog.as_ref() else {
            return;
        };
        if dialog.submitting || dialog.removing.is_some() {
            return;
        }
        let email = if let Some(user) = &dialog.selected_user {
            user.email.trim().to_ascii_lowercase()
        } else {
            let query = dialog.query.text.trim().to_ascii_lowercase();
            if query.is_empty() {
                if let Some(dialog) = self.shared.dialog.as_mut() {
                    dialog.error = Some("Search for a person by name or email.".into());
                    dialog.notice = None;
                }
                return;
            }
            if query.contains('@') {
                query
            } else if dialog.suggestions.len() == 1 {
                dialog.suggestions[0].email.trim().to_ascii_lowercase()
            } else {
                if let Some(dialog) = self.shared.dialog.as_mut() {
                    dialog.error = Some("Choose a person from the suggestions.".into());
                    dialog.notice = None;
                }
                return;
            }
        };
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        let (kind, resource_id) = (dialog.kind.as_str(), dialog.resource_id.clone());
        let permission = sync::normalize_permission(&dialog.permission).to_string();
        if let Some(dialog) = self.shared.dialog.as_mut() {
            dialog.submitting = true;
            dialog.error = None;
            dialog.notice = None;
        }
        self.shared.share_generation += 1;
        let generation = self.shared.share_generation;
        let (sender, receiver) = mpsc::channel();
        self.shared.share_rx = Some(receiver);
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::create_share_request(
                &base_url,
                &session.token,
                kind,
                &resource_id,
                &email,
                &permission,
            );
            let _ = sender.send(ShareEvent::ShareCreated { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Picks the permission applied to the next invitation (or re-invite).
    pub fn select_share_permission(&mut self, permission: &str) {
        if let Some(dialog) = self.shared.dialog.as_mut() {
            if dialog.kind == ShareKind::Event {
                // Shared calendar events are view-only for now.
                dialog.permission = sync::PERMISSION_READ.to_string();
                return;
            }
            if dialog.kind.is_alarm() {
                // Shared alarms are collaborative without permission levels.
                dialog.permission = sync::PERMISSION_EDIT.to_string();
                return;
            }
            dialog.permission = sync::normalize_permission(permission).to_string();
            dialog.error = None;
        }
    }

    /// Cycles one share row's permission (view only -> can edit -> can edit & delete).
    pub fn cycle_share_permission(&mut self, share_id: i64) {
        let Some(dialog) = self.shared.dialog.as_ref() else {
            return;
        };
        if dialog.submitting || dialog.removing.is_some() || dialog.permission_pending.is_some() {
            return;
        }
        if dialog.kind.is_fixed_permission() {
            return;
        }
        let Some(share) = dialog.shares.iter().find(|share| share.id == share_id) else {
            return;
        };
        let permission = sync::next_permission(&share.permission);
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        if let Some(dialog) = self.shared.dialog.as_mut() {
            dialog.permission_pending = Some(share_id);
            dialog.error = None;
            dialog.notice = None;
        }
        self.shared.share_generation += 1;
        let generation = self.shared.share_generation;
        let (sender, receiver) = mpsc::channel();
        self.shared.share_rx = Some(receiver);
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::update_share_permission_request(
                &base_url,
                &session.token,
                share_id,
                permission,
            );
            let _ = sender.send(ShareEvent::PermissionChanged {
                generation,
                share_id,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Directory search input changed: clear the old selection/suggestions and debounce a query.
    pub fn people_query_changed(&mut self) {
        let query = if let Some(dialog) = self.shared.dialog.as_mut() {
            dialog.selected_user = None;
            dialog.suggestions.clear();
            dialog.search_error = None;
            dialog.error = None;
            dialog.notice = None;
            let trimmed = dialog.query.text.trim().to_string();
            dialog.searching = !trimmed.is_empty();
            trimmed
        } else {
            return;
        };
        self.shared.search_generation += 1;
        self.shared.search_rx = None;
        self.shared.search_due_at = if query.is_empty() {
            None
        } else {
            Some(self.last_clock + 0.18)
        };
    }

    pub fn select_share_suggestion(&mut self, user: sync::DirectoryUser, tx: &mut Tx) {
        if let Some(dialog) = self.shared.dialog.as_mut() {
            dialog.query.replace_text(user.email.clone());
            dialog.selected_user = Some(user);
            dialog.suggestions.clear();
            dialog.searching = false;
            dialog.search_error = None;
            dialog.error = None;
            dialog.notice = None;
        }
        self.shared.search_generation += 1;
        self.shared.search_rx = None;
        self.shared.search_due_at = None;
        tx.focus("share-submit", false);
    }

    pub fn clear_share_selection(&mut self, tx: &mut Tx) {
        if let Some(dialog) = self.shared.dialog.as_mut() {
            dialog.selected_user = None;
            dialog.query.replace_text("");
            dialog.suggestions.clear();
            dialog.searching = false;
            dialog.search_error = None;
            dialog.error = None;
        }
        self.shared.search_generation += 1;
        self.shared.search_rx = None;
        self.shared.search_due_at = None;
        tx.focus("share-email", false);
    }

    fn poll_people_search(&mut self, clock: f64) -> bool {
        let received = self
            .shared
            .search_rx
            .as_ref()
            .map(|rx| match rx.try_recv() {
                Ok(event) => Ok(Some(event)),
                Err(TryRecvError::Empty) => Ok(None),
                Err(TryRecvError::Disconnected) => Err(()),
            });
        match received {
            Some(Ok(Some(SearchEvent::Updated {
                generation,
                query,
                result,
            }))) => {
                self.shared.search_rx = None;
                if generation != self.shared.search_generation {
                    return false;
                }
                let Some(dialog) = self.shared.dialog.as_mut() else {
                    return false;
                };
                dialog.searching = false;
                if dialog.selected_user.is_some() || dialog.query.text.trim() != query.trim() {
                    return true;
                }
                match result {
                    Ok(users) => {
                        dialog.suggestions = users;
                        dialog.search_error = None;
                    }
                    Err(message) => {
                        dialog.suggestions.clear();
                        dialog.search_error = Some(sync::friendly_share_error(&message));
                    }
                }
                return true;
            }
            Some(Err(())) => {
                self.shared.search_rx = None;
                if let Some(dialog) = self.shared.dialog.as_mut() {
                    dialog.searching = false;
                    dialog.search_error = Some("Couldn't search for people right now.".into());
                }
                return true;
            }
            _ => {}
        }

        let Some(due) = self.shared.search_due_at else {
            return false;
        };
        if clock < due || self.shared.search_rx.is_some() {
            return false;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return false;
        };
        let Some(dialog) = self.shared.dialog.as_mut() else {
            return false;
        };
        if dialog.selected_user.is_some() {
            self.shared.search_due_at = None;
            return false;
        }
        let query = dialog.query.text.trim().to_string();
        if query.is_empty() {
            self.shared.search_due_at = None;
            dialog.searching = false;
            return false;
        }
        self.shared.search_due_at = None;
        self.shared.search_generation += 1;
        let generation = self.shared.search_generation;
        dialog.searching = true;
        let (sender, receiver) = mpsc::channel();
        self.shared.search_rx = Some(receiver);
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        let request_query = query.clone();
        std::thread::spawn(move || {
            let result = sync::search_users_request(&base_url, &session.token, &request_query);
            let _ = sender.send(SearchEvent::Updated {
                generation,
                query: request_query,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
        true
    }

    /// Removes one person's access to the open page/group.
    pub fn remove_share(&mut self, share_id: i64) {
        let Some(dialog) = self.shared.dialog.as_mut() else {
            return;
        };
        if dialog.submitting || dialog.removing.is_some() {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        dialog.removing = Some(share_id);
        dialog.error = None;
        dialog.notice = None;
        self.shared.share_generation += 1;
        let generation = self.shared.share_generation;
        let (sender, receiver) = mpsc::channel();
        self.shared.share_rx = Some(receiver);
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::delete_share_request(&base_url, &session.token, share_id);
            let _ = sender.send(ShareEvent::ShareDeleted {
                generation,
                share_id,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    fn poll_share_events(&mut self) -> bool {
        let Some(rx) = self.shared.share_rx.as_ref() else {
            return false;
        };
        let outcome = match rx.try_recv() {
            Ok(event) => Some(Ok(event)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(())),
        };
        let Some(outcome) = outcome else {
            return false;
        };
        self.shared.share_rx = None;
        if outcome.is_err() {
            if let Some(dialog) = self.shared.dialog.as_mut() {
                dialog.loading = false;
                dialog.submitting = false;
                dialog.removing = None;
                dialog.permission_pending = None;
                dialog.error = Some("Sharing stopped unexpectedly. Please try again.".into());
            }
            return true;
        }
        let Ok(event) = outcome else {
            return false;
        };
        match event {
            ShareEvent::SharesLoaded { generation, result } => {
                if generation != self.shared.share_generation {
                    return false;
                }
                let Some(dialog) = self.shared.dialog.as_mut() else {
                    return false;
                };
                dialog.loading = false;
                match result {
                    Ok(shares) => {
                        dialog.shares = shares;
                        dialog.loaded = true;
                        dialog.error = None;
                    }
                    Err(message) => {
                        dialog.error = Some(sync::friendly_share_error(&message));
                    }
                }
            }
            ShareEvent::ShareCreated { generation, result } => {
                if generation != self.shared.share_generation {
                    return false;
                }
                let Some(dialog) = self.shared.dialog.as_mut() else {
                    return false;
                };
                dialog.submitting = false;
                match result {
                    Ok(share) => {
                        if let Some(existing) = dialog.shares.iter_mut().find(|s| s.id == share.id)
                        {
                            *existing = share.clone();
                        } else {
                            dialog.shares.push(share.clone());
                        }
                        let display = share
                            .name
                            .clone()
                            .filter(|name| !name.trim().is_empty())
                            .unwrap_or_else(|| share.email.clone());
                        let pending = share.pending();
                        dialog.query.replace_text("");
                        dialog.selected_user = None;
                        dialog.suggestions.clear();
                        dialog.searching = false;
                        dialog.search_error = None;
                        dialog.error = None;
                        dialog.notice = Some(if pending {
                            format!("Invitation sent to {display}")
                        } else {
                            format!("{display} already has access")
                        });
                        self.shared.search_generation += 1;
                        self.shared.search_rx = None;
                        self.shared.search_due_at = None;
                        self.refresh_shared_workspace();
                    }
                    Err(message) => {
                        dialog.error = Some(sync::friendly_share_error(&message));
                    }
                }
            }
            ShareEvent::ShareDeleted {
                generation,
                share_id,
                result,
            } => {
                if generation != self.shared.share_generation {
                    return false;
                }
                let Some(dialog) = self.shared.dialog.as_mut() else {
                    return false;
                };
                dialog.removing = None;
                match result {
                    Ok(()) => {
                        let was_pending = dialog
                            .shares
                            .iter()
                            .find(|share| share.id == share_id)
                            .is_some_and(|share| share.pending());
                        dialog.shares.retain(|share| share.id != share_id);
                        dialog.error = None;
                        dialog.notice = Some(if was_pending {
                            "Invitation cancelled".into()
                        } else {
                            "Access revoked".into()
                        });
                        self.refresh_shared_workspace();
                    }
                    Err(message) => {
                        dialog.error = Some(sync::friendly_share_error(&message));
                    }
                }
            }
            ShareEvent::PermissionChanged {
                generation,
                share_id,
                result,
            } => {
                if generation != self.shared.share_generation {
                    return false;
                }
                let Some(dialog) = self.shared.dialog.as_mut() else {
                    return false;
                };
                dialog.permission_pending = None;
                match result {
                    Ok(share) => {
                        if let Some(existing) =
                            dialog.shares.iter_mut().find(|row| row.id == share_id)
                        {
                            *existing = share.clone();
                        }
                        dialog.error = None;
                        dialog.notice = Some(format!(
                            "{} can now {}",
                            share
                                .name
                                .clone()
                                .filter(|name| !name.trim().is_empty())
                                .unwrap_or_else(|| share.email.clone()),
                            match sync::normalize_permission(&share.permission) {
                                sync::PERMISSION_READ => "view only",
                                sync::PERMISSION_DELETE => "edit and delete",
                                _ => "edit",
                            }
                        ));
                        self.refresh_shared_workspace();
                    }
                    Err(message) => {
                        dialog.error = Some(sync::friendly_share_error(&message));
                    }
                }
            }
        }
        true
    }

    /// Accepts or declines a pending invitation from the sidebar.
    pub fn respond_invitation(&mut self, invitation_id: i64, accept: bool) {
        if self.shared.invitation_pending.is_some() || !self.sync.data.signed_in() {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        self.shared.invitation_pending = Some((invitation_id, accept));
        self.shared.invitation_generation += 1;
        let generation = self.shared.invitation_generation;
        let (sender, receiver) = mpsc::channel();
        self.shared.invitation_rx = Some(receiver);
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = if accept {
                sync::accept_invitation_request(&base_url, &session.token, invitation_id)
            } else {
                sync::decline_invitation_request(&base_url, &session.token, invitation_id)
            };
            let _ = sender.send(InvitationEvent::Handled {
                generation,
                invitation_id,
                accepted: accept,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    fn poll_invitation_events(&mut self) -> bool {
        let received = self
            .shared
            .invitation_rx
            .as_ref()
            .map(|rx| match rx.try_recv() {
                Ok(event) => Ok(event),
                Err(TryRecvError::Empty) => Err(false),
                Err(TryRecvError::Disconnected) => Err(true),
            });
        match received {
            Some(Ok(InvitationEvent::Handled {
                generation,
                invitation_id: _,
                accepted,
                result,
            })) => {
                self.shared.invitation_rx = None;
                self.shared.invitation_pending = None;
                if generation != self.shared.invitation_generation {
                    return false;
                }
                match result {
                    Ok(()) => {
                        self.toast(if accepted {
                            "Invitation accepted"
                        } else {
                            "Invitation declined"
                        });
                    }
                    Err(message) => {
                        self.toast(sync::friendly_share_error(&message));
                    }
                }
                self.refresh_shared_workspace();
                true
            }
            Some(Err(true)) => {
                self.shared.invitation_rx = None;
                self.shared.invitation_pending = None;
                self.toast("Couldn't update the invitation. Please try again.");
                self.refresh_shared_workspace();
                true
            }
            _ => false,
        }
    }

    // ----- shared page selection & sidebar helpers --------------------------

    pub fn shared_page(&self) -> Option<&sync::SharedPage> {
        let key = self.selected_shared.as_ref()?;
        self.shared
            .workspace
            .with_me
            .pages
            .iter()
            .find(|page| page.owner_user_id == key.owner_user_id && page.page_id == key.page_id)
    }

    /// Effective permission of the open shared page (live session wins over the last workspace
    /// snapshot so permission changes arrive on the next collaborative poll).
    pub fn shared_page_permission(&self) -> &'static str {
        if let Some(session) = self.shared_collab_for_selected() {
            if !session.can_edit {
                return sync::PERMISSION_READ;
            }
            return if session.can_delete {
                sync::PERMISSION_DELETE
            } else {
                sync::PERMISSION_EDIT
            };
        }
        self.shared_page()
            .map(|page| sync::normalize_permission(&page.permission))
            .unwrap_or(sync::PERMISSION_EDIT)
    }

    pub fn shared_page_can_edit(&self) -> bool {
        self.selected_shared.is_some() && self.shared_page_permission() != sync::PERMISSION_READ
    }

    pub fn shared_page_can_delete(&self) -> bool {
        self.selected_shared.is_some() && self.shared_page_permission() == sync::PERMISSION_DELETE
    }

    /// Deletes the open shared page via the owner-scoped collab endpoint. Only available when the
    /// recipient was granted delete permission.
    pub fn delete_shared_page(&mut self) {
        if !self.shared_page_can_delete() || self.shared.delete_pending {
            return;
        }
        let Some(key) = self.selected_shared.clone() else {
            return;
        };
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        self.shared.delete_pending = true;
        self.shared.delete_generation += 1;
        let generation = self.shared.delete_generation;
        let (sender, receiver) = mpsc::channel();
        self.shared.delete_rx = Some(receiver);
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::delete_shared_page_request(
                &base_url,
                &session.token,
                key.owner_user_id,
                &key.page_id,
            );
            let _ = sender.send(SharedDeleteEvent::Deleted {
                generation,
                key,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    fn poll_shared_delete(&mut self) -> bool {
        let received = self
            .shared
            .delete_rx
            .as_ref()
            .map(|rx| match rx.try_recv() {
                Ok(event) => Ok(event),
                Err(TryRecvError::Empty) => Err(false),
                Err(TryRecvError::Disconnected) => Err(true),
            });
        match received {
            Some(Ok(SharedDeleteEvent::Deleted {
                generation,
                key,
                result,
            })) => {
                self.shared.delete_rx = None;
                self.shared.delete_pending = false;
                if generation != self.shared.delete_generation {
                    return false;
                }
                match result {
                    Ok(()) => {
                        if self.selected_shared.as_ref() == Some(&key) {
                            self.selected_shared = None;
                            self.shared.draft = None;
                            self.stop_collab_session();
                            if self.section == crate::app::Section::Notes {
                                self.selected_note = self
                                    .store
                                    .notes_in_sidebar_order()
                                    .first()
                                    .map(|note| note.id);
                            }
                        }
                        self.toast("Page moved to Trash");
                        self.refresh_shared_workspace();
                    }
                    Err(message) => {
                        self.toast(sync::friendly_share_error(&message));
                        self.refresh_shared_workspace();
                    }
                }
                true
            }
            Some(Err(true)) => {
                self.shared.delete_rx = None;
                self.shared.delete_pending = false;
                self.toast("Couldn't delete this page. Please try again.");
                true
            }
            _ => false,
        }
    }

    pub fn select_shared_page(&mut self, owner_user_id: i64, page_id: &str, tx: &mut Tx) {
        let Some(page) = self
            .shared
            .workspace
            .with_me
            .pages
            .iter()
            .find(|page| page.owner_user_id == owner_user_id && page.page_id == page_id)
            .cloned()
        else {
            return;
        };
        let key = SharedKey {
            owner_user_id,
            page_id: page_id.to_string(),
        };
        self.sidebar_arrange = None;
        if self.selected_shared.as_ref() == Some(&key)
            && self.shared.draft.is_some()
            && self.section == crate::app::Section::Notes
        {
            return;
        }
        self.stop_collab_session();
        self.selected_shared = Some(key);
        self.selected_note = None;
        self.section = crate::app::Section::Notes;
        self.find = None;
        self.note_preview = true;
        self.format_shortcuts_open = false;
        self.alarm_editor = None;
        self.todo_edit = None;
        self.group_editor = None;
        self.group_picker = None;
        self.settings_open = false;
        self.account_open = false;
        self.shared.draft = Some(SharedDraft {
            title: TextEdit::new(page.title),
            body: TextEdit::new(page.body),
        });
        tx.instant();
    }

    /// Called when selecting a local page: leaves any shared page view.
    pub(crate) fn leave_shared_page(&mut self) {
        if self.selected_shared.take().is_some() {
            self.shared.draft = None;
            self.find = None;
            self.stop_collab_session();
        }
    }

    pub fn shared_group_collapsed(&self, owner_user_id: i64, group_id: &str) -> bool {
        self.shared
            .collapsed_groups
            .contains(&shared_group_key(owner_user_id, group_id))
    }

    pub fn toggle_shared_group(&mut self, owner_user_id: i64, group_id: &str) {
        let key = shared_group_key(owner_user_id, group_id);
        if let Some(index) = self
            .shared
            .collapsed_groups
            .iter()
            .position(|existing| existing == &key)
        {
            self.shared.collapsed_groups.remove(index);
        } else {
            self.shared.collapsed_groups.push(key);
        }
    }

    pub fn note_is_shared(&self, id: u64) -> bool {
        let ws = &self.sync.data.workspace;
        if let Some(remote) = sync::mapped_remote_id(ws, SyncKind::Note, id)
            && self.shared.workspace.by_me.pages.contains(&remote)
        {
            return true;
        }
        self.store
            .note(id)
            .and_then(|note| note.group_id)
            .and_then(|gid| sync::mapped_remote_id(ws, SyncKind::PageGroup, gid))
            .is_some_and(|group| self.shared.workspace.by_me.groups.contains(&group))
    }

    pub fn group_is_shared(&self, id: u64) -> bool {
        sync::mapped_remote_id(&self.sync.data.workspace, SyncKind::PageGroup, id)
            .is_some_and(|group| self.shared.workspace.by_me.groups.contains(&group))
    }

    pub fn shared_collab_for_note(&self, id: u64) -> Option<&CollabSession> {
        self.shared
            .collab
            .as_ref()
            .filter(|session| session.local_note == Some(id))
    }

    pub fn shared_collab_for_selected(&self) -> Option<&CollabSession> {
        let key = self.selected_shared.as_ref()?;
        self.shared
            .collab
            .as_ref()
            .filter(|session| session.local_note.is_none() && &session.key == key)
    }

    pub fn active_collab_texts(&self) -> Option<(String, String)> {
        let session = self.active_collab_session()?;
        self.collab_texts(session.local_note)
    }

    /// The live collaboration session for whichever Notes page is open (shared or local).
    pub fn active_collab_session(&self) -> Option<&CollabSession> {
        if self.section != crate::app::Section::Notes {
            return None;
        }
        if self.selected_shared.is_some() {
            self.shared_collab_for_selected()
        } else {
            self.selected_note
                .and_then(|id| self.shared_collab_for_note(id))
        }
    }

    pub fn toggle_people_popover(&mut self) {
        if self.active_collab_session().is_some() {
            self.shared.people_open = !self.shared.people_open;
        }
    }

    // ----- live collaboration session ---------------------------------------

    fn desired_collab_target(&self) -> Option<CollabTarget> {
        if self.section != crate::app::Section::Notes {
            return None;
        }
        let session = self.sync.data.session.as_ref()?;
        if let Some(key) = self.selected_shared.clone() {
            let page = self.shared.workspace.with_me.pages.iter().find(|page| {
                page.owner_user_id == key.owner_user_id && page.page_id == key.page_id
            })?;
            let draft = self.shared.draft.as_ref()?;
            return Some(CollabTarget {
                key,
                owner_name: page.owner_name.clone(),
                owner_email: page.owner_email.clone(),
                local_note: None,
                shared_via_group: page.shared_via_group,
                permission: page.permission.clone(),
                can_edit: page.can_edit(),
                initial_title: draft.title.text.clone(),
                initial_body: draft.body.text.clone(),
            });
        }
        if !self.shared.workspace_loaded {
            return None;
        }
        let note_id = self.selected_note?;
        let note = self.store.note(note_id)?;
        let remote = sync::mapped_remote_id(&self.sync.data.workspace, SyncKind::Note, note_id)?;
        let shared_page = self
            .shared
            .workspace
            .by_me
            .pages
            .iter()
            .any(|id| id == &remote);
        let shared_group = note
            .group_id
            .and_then(|gid| {
                sync::mapped_remote_id(&self.sync.data.workspace, SyncKind::PageGroup, gid)
            })
            .is_some_and(|group| self.shared.workspace.by_me.groups.contains(&group));
        if !shared_page && !shared_group {
            return None;
        }
        let draft = self.note_drafts.get(&note_id);
        let (initial_title, initial_body) = draft
            .map(|draft| (draft.title.text.clone(), draft.body.text.clone()))
            .unwrap_or_else(|| (note.title.clone(), note.body.clone()));
        Some(CollabTarget {
            key: SharedKey {
                owner_user_id: session.user.id,
                page_id: remote,
            },
            owner_name: session.user.name.clone(),
            owner_email: session.user.email.clone(),
            local_note: Some(note_id),
            shared_via_group: shared_group && !shared_page,
            permission: sync::PERMISSION_DELETE.to_string(),
            can_edit: true,
            initial_title,
            initial_body,
        })
    }

    fn start_collab_session(&mut self, target: CollabTarget, clock: f64) {
        self.shared.collab_generation += 1;
        self.shared.people_open = false;
        let generation = self.shared.collab_generation;
        self.shared.collab = Some(CollabSession {
            key: target.key,
            owner_name: target.owner_name,
            owner_email: target.owner_email,
            local_note: target.local_note,
            shared_via_group: target.shared_via_group,
            can_delete: false,
            can_edit: target.can_edit,
            permission: target.permission,
            rev: 0,
            title_base: String::new(),
            body_base: String::new(),
            opened_title: target.initial_title.clone(),
            opened_body: target.initial_body.clone(),
            presence: Vec::new(),
            status: CollabStatus::Connecting,
            error: None,
            last_activity_clock: -10_000.0,
            last_title_seen: target.initial_title,
            last_body_seen: target.initial_body,
            last_field: None,
            needs_base: true,
            in_flight: false,
            next_poll_at: clock,
            generation,
            rx: None,
            pending_ws: None,
            force_http_once: false,
        });
    }

    fn start_collab_poll(&mut self, clock: f64) {
        let Some(session) = self.shared.collab.as_ref() else {
            return;
        };
        let Some(account) = self.sync.data.session.as_ref() else {
            return;
        };
        let local_note = session.local_note;
        let can_edit = session.can_edit;
        let (
            title_text,
            body_text,
            title_focused,
            body_focused,
            title_focus,
            title_anchor,
            body_focus,
            body_anchor,
        ) = if let Some(id) = local_note {
            let Some(draft) = self.note_drafts.get(&id) else {
                return;
            };
            (
                draft.title.text.clone(),
                draft.body.text.clone(),
                draft.title.focused,
                draft.body.focused,
                draft.title.focus as i64,
                draft.title.anchor as i64,
                draft.body.focus as i64,
                draft.body.anchor as i64,
            )
        } else {
            let Some(draft) = self.shared.draft.as_ref() else {
                return;
            };
            (
                draft.title.text.clone(),
                draft.body.text.clone(),
                draft.title.focused,
                draft.body.focused,
                draft.title.focus as i64,
                draft.title.anchor as i64,
                draft.body.focus as i64,
                draft.body.anchor as i64,
            )
        };
        let mut field: Option<String> = None;
        let mut cursor: Option<i64> = None;
        let mut selection_end: Option<i64> = None;
        let mut resolved_field = session.last_field.clone();
        if can_edit && !self.note_preview {
            if title_focused {
                resolved_field = Some("title".into());
            } else if body_focused {
                resolved_field = Some("body".into());
            }
            let active = resolved_field.as_deref().unwrap_or("body");
            field = Some(active.to_string());
            if active == "title" {
                cursor = Some(title_focus);
                selection_end = Some(title_anchor);
            } else {
                cursor = Some(body_focus);
                selection_end = Some(body_anchor);
            }
        }
        let typing = can_edit && clock - session.last_activity_clock <= TYPING_HOLD_SECONDS;
        let mut request = sync::CollabPollRequest {
            owner_user_id: session.key.owner_user_id,
            device_id: self.sync.data.device_id.clone(),
            field,
            typing,
            cursor,
            selection_end,
            push_title: None,
            push_title_base: None,
            push_body: None,
            push_body_base: None,
        };
        if can_edit && !session.needs_base {
            if title_text != session.title_base {
                request.push_title = Some(title_text);
                request.push_title_base = Some(session.title_base.clone());
            }
            if body_text != session.body_base {
                request.push_body = Some(body_text);
                request.push_body_base = Some(session.body_base.clone());
            }
        }
        let base_url = self.sync_base_url();
        let token = account.token.clone();
        let page_id = session.key.page_id.clone();
        let generation = session.generation;
        let owner_user_id = session.key.owner_user_id;
        if self.realtime.connected
            && !session.force_http_once
            && let Ok(payload) = serde_json::to_value(&request)
        {
            self.shared.next_collab_request_id = self.shared.next_collab_request_id.wrapping_add(1);
            let request_id = self.shared.next_collab_request_id;
            let key = PageKey {
                owner_user_id,
                page_id: page_id.clone(),
            };
            if self.realtime.send_collab(request_id, key, payload)
                && let Some(session) = self.shared.collab.as_mut()
            {
                session.last_field = if can_edit { resolved_field } else { None };
                session.in_flight = true;
                session.next_poll_at = clock + COLLAB_POLL_SECONDS;
                session.pending_ws = Some((request_id, clock));
                session.rx = None;
                return;
            }
        }
        if let Some(session) = self.shared.collab.as_mut() {
            session.last_field = if can_edit { resolved_field } else { None };
            session.in_flight = true;
            session.next_poll_at = clock + COLLAB_POLL_SECONDS;
            session.pending_ws = None;
            session.force_http_once = false;
            let (sender, receiver) = mpsc::channel();
            session.rx = Some(receiver);
            let waker = self.waker.clone();
            std::thread::spawn(move || {
                let result = sync::collab_poll_request(&base_url, &token, &page_id, &request);
                let _ = sender.send(CollabEvent::Polled { generation, result });
                if let Some(wake) = waker {
                    wake();
                }
            });
        }
    }

    fn apply_collab_failure(
        &mut self,
        mut session: CollabSession,
        error: sync::CollabPollError,
        clock: f64,
    ) {
        match error {
            sync::CollabPollError::Other(message) => {
                session.status = CollabStatus::Reconnecting;
                session.error = Some(message);
                session.next_poll_at = clock + 1.5;
                self.shared.collab = Some(session);
            }
            sync::CollabPollError::Unauthorized(message) => {
                // Try the ordinary sync path, which can rotate an expiring token.
                session.status = CollabStatus::Reconnecting;
                session.error = Some(message);
                session.next_poll_at = clock + 3.0;
                self.shared.collab = Some(session);
                self.nudge_sync();
            }
            sync::CollabPollError::Unavailable(message) => {
                let local_still_exists = session
                    .local_note
                    .is_some_and(|id| self.store.note(id).is_some());
                if local_still_exists {
                    // The owner's own page may simply not have finished its first sync
                    // yet; keep the session and retry softly instead of dropping it.
                    session.status = CollabStatus::Reconnecting;
                    session.error = Some("Waiting for this page to finish syncing…".into());
                    session.next_poll_at = clock + 1.5;
                    self.shared.collab = Some(session);
                    self.nudge_sync();
                } else {
                    let selected_shared = self
                        .selected_shared
                        .as_ref()
                        .is_some_and(|key| key == &session.key);
                    if selected_shared && session.local_note.is_none() {
                        self.selected_shared = None;
                        self.shared.draft = None;
                        if self.section == crate::app::Section::Notes {
                            self.selected_note = self
                                .store
                                .notes_in_sidebar_order()
                                .first()
                                .map(|note| note.id);
                        }
                    }
                    self.shared.collab_generation += 1;
                    self.toast(sync::friendly_share_error(&message));
                    self.refresh_shared_workspace();
                }
            }
        }
    }

    fn filter_collab_presence(
        &self,
        presence: Vec<sync::CollabPresence>,
    ) -> Vec<sync::CollabPresence> {
        let my_id = self
            .sync
            .data
            .session
            .as_ref()
            .map(|session| session.user.id);
        let my_device = self.sync.data.device_id.as_str();
        presence
            .into_iter()
            .filter(|entry| !(Some(entry.user_id) == my_id && entry.device_id == my_device))
            .collect()
    }

    fn poll_collab_events(&mut self, clock: f64, now: i64) -> bool {
        let mut changed = false;
        if let Some(session) = self.shared.collab.as_mut()
            && let Some((_id, started)) = session.pending_ws
            && clock - started >= COLLAB_WS_TIMEOUT_SECONDS
        {
            session.pending_ws = None;
            session.in_flight = false;
            session.force_http_once = true;
            session.status = CollabStatus::Reconnecting;
            session.error = Some("Live updates are taking longer than expected.".into());
            session.next_poll_at = clock;
            changed = true;
        }
        let outcome = {
            let Some(session) = self.shared.collab.as_ref() else {
                return changed;
            };
            let Some(rx) = session.rx.as_ref() else {
                return changed;
            };
            match rx.try_recv() {
                Ok(event) => Some(Ok(event)),
                Err(TryRecvError::Empty) => return changed,
                Err(TryRecvError::Disconnected) => Some(Err(())),
            }
        };
        let Some(outcome) = outcome else {
            return changed;
        };
        let Some(mut session) = self.shared.collab.take() else {
            return changed;
        };
        session.rx = None;
        session.in_flight = false;
        session.pending_ws = None;
        match outcome {
            Err(()) => {
                session.status = CollabStatus::Reconnecting;
                session.error = Some("Live updates stopped unexpectedly.".into());
                session.next_poll_at = clock + 1.5;
                self.shared.collab = Some(session);
            }
            Ok(CollabEvent::Polled { generation, result }) => {
                if generation != session.generation {
                    self.shared.collab = Some(session);
                    return changed;
                }
                match result {
                    Ok(poll) => {
                        let keep = self.apply_collab_poll(&mut session, poll, now);
                        if keep {
                            self.shared.collab = Some(session);
                        }
                    }
                    Err(error) => self.apply_collab_failure(session, error, clock),
                }
            }
        }
        true
    }

    /// Applies a pushed collaborative response / page update or an error from the realtime worker.
    pub(crate) fn handle_realtime_collab(&mut self, value: &Value, clock: f64, now: i64) -> bool {
        let kind = value
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match kind {
            "collab" => {
                let Some(request_id) = value.get("request_id").and_then(Value::as_u64) else {
                    return false;
                };
                let Some(owner_user_id) = value.get("owner_user_id").and_then(Value::as_i64) else {
                    return false;
                };
                let Some(page_id) = value.get("page_id").and_then(Value::as_str) else {
                    return false;
                };
                let Some(poll) = value
                    .get("poll")
                    .cloned()
                    .and_then(|raw| serde_json::from_value::<sync::CollabPoll>(raw).ok())
                else {
                    return false;
                };
                let Some(mut session) = self.shared.collab.take() else {
                    return false;
                };
                if session.key.owner_user_id != owner_user_id
                    || session.key.page_id != page_id
                    || !matches!(session.pending_ws, Some((id, _)) if id == request_id)
                {
                    self.shared.collab = Some(session);
                    return false;
                }
                session.pending_ws = None;
                session.in_flight = false;
                session.rx = None;
                if poll.page.rev > 0 && session.rev > 0 && poll.page.rev < session.rev {
                    session.presence = self.filter_collab_presence(poll.presence);
                    session.status = CollabStatus::Live;
                    session.error = None;
                    self.shared.collab = Some(session);
                    return true;
                }
                let keep = self.apply_collab_poll(&mut session, poll, now);
                if keep {
                    self.shared.collab = Some(session);
                }
                true
            }
            "collab_page" => {
                let Some(owner_user_id) = value.get("owner_user_id").and_then(Value::as_i64) else {
                    return false;
                };
                let Some(page_id) = value.get("page_id").and_then(Value::as_str) else {
                    return false;
                };
                let Some(mut page) = value
                    .get("page")
                    .cloned()
                    .and_then(|raw| serde_json::from_value::<sync::CollabPage>(raw).ok())
                else {
                    return false;
                };
                let Some(mut session) = self.shared.collab.take() else {
                    return false;
                };
                if session.key.owner_user_id != owner_user_id
                    || session.key.page_id != page_id
                    || session.rx.is_some()
                {
                    self.shared.collab = Some(session);
                    return false;
                }
                if page.rev > 0 && session.rev > 0 && page.rev < session.rev {
                    self.shared.collab = Some(session);
                    return false;
                }
                // A pushed page snapshot comes from another participant's collab poll, so its
                // permission fields describe *that* viewer. Keep our own effective permission;
                // only our direct poll response is allowed to change edit/delete access.
                page.can_delete = session.can_delete;
                page.can_edit = session.can_edit;
                page.permission = session.permission.clone();
                let poll = sync::CollabPoll {
                    available: true,
                    page,
                    presence: session.presence.clone(),
                    conflict_title: false,
                    conflict_body: false,
                };
                let keep = self.apply_collab_poll(&mut session, poll, now);
                if keep {
                    self.shared.collab = Some(session);
                }
                true
            }
            "collab_error" => {
                let Some(request_id) = value.get("request_id").and_then(Value::as_u64) else {
                    return false;
                };
                let Some(mut session) = self.shared.collab.take() else {
                    return false;
                };
                if !matches!(session.pending_ws, Some((id, _)) if id == request_id) {
                    self.shared.collab = Some(session);
                    return false;
                }
                session.pending_ws = None;
                session.in_flight = false;
                session.rx = None;
                let status = value.get("status").and_then(Value::as_u64).unwrap_or(0) as u16;
                let message = value
                    .get("message")
                    .and_then(Value::as_str)
                    .map(sync::friendly_share_error)
                    .unwrap_or_else(|| "Live updates were interrupted.".into());
                if status == 0 {
                    session.status = CollabStatus::Reconnecting;
                    session.error = Some(message);
                    session.next_poll_at = clock;
                    session.force_http_once = true;
                    self.shared.collab = Some(session);
                    return true;
                }
                let error = if status == 401 {
                    sync::CollabPollError::Unauthorized(message)
                } else if status == 403 || status == 404 {
                    sync::CollabPollError::Unavailable(message)
                } else {
                    sync::CollabPollError::Other(message)
                };
                self.apply_collab_failure(session, error, clock);
                true
            }
            _ => false,
        }
    }

    /// Reconnects an open collaborative page over HTTP as soon as the socket drops.
    pub(crate) fn realtime_collab_disconnected(&mut self, clock: f64) {
        if let Some(session) = self.shared.collab.as_mut() {
            if session.pending_ws.take().is_some() {
                session.in_flight = false;
                session.status = CollabStatus::Reconnecting;
                session.error = Some("Reconnecting live updates…".into());
            }
            if session.next_poll_at.is_finite() {
                session.next_poll_at = session.next_poll_at.min(clock);
            }
        }
        if self.sync.data.signed_in() {
            let fallback = clock + SHARED_REFRESH_SECONDS;
            self.shared.next_workspace_fetch = Some(
                self.shared
                    .next_workspace_fetch
                    .map_or(fallback, |due| due.min(fallback)),
            );
        }
    }

    /// Forces the active collaborative page to refresh immediately (e.g. after a share change).
    pub(crate) fn force_collab_refresh(&mut self, clock: f64) {
        if let Some(session) = self.shared.collab.as_mut() {
            session.next_poll_at = clock;
        }
    }

    /// Whichever page currently needs page-level push events (live collab or comments).
    pub(crate) fn realtime_page_key(&self) -> Option<PageKey> {
        if let Some(session) = &self.shared.collab {
            return Some(PageKey {
                owner_user_id: session.key.owner_user_id,
                page_id: session.key.page_id.clone(),
            });
        }
        if self.social.comments_open {
            let ctx = self.comment_context()?;
            return Some(PageKey {
                owner_user_id: ctx.owner_user_id,
                page_id: ctx.page_id,
            });
        }
        None
    }

    fn apply_collab_poll(
        &mut self,
        session: &mut CollabSession,
        poll: sync::CollabPoll,
        now: i64,
    ) -> bool {
        let Some((current_title, current_body)) = self.collab_texts(session.local_note) else {
            return false;
        };
        let mut apply_title: Option<String> = None;
        let mut apply_body: Option<String> = None;
        let mut conflict = false;
        let was_editable = session.can_edit;
        let read_only = !poll.page.editable();
        let updated_ms = if poll.page.updated_ms > 0 {
            poll.page.updated_ms
        } else {
            session.rev.max(0) + now
        };
        if read_only {
            // View-only recipients mirror the server copy; any stale edit attempt is discarded.
            session.needs_base = false;
            session.title_base = poll.page.title.clone();
            session.body_base = poll.page.body.clone();
            if current_title != poll.page.title {
                apply_title = Some(poll.page.title.clone());
            }
            if current_body != poll.page.body {
                apply_body = Some(poll.page.body.clone());
            }
        } else if session.needs_base {
            session.needs_base = false;
            if session.local_note.is_some() {
                // The owner's local draft is the source for unsynced edits. Apply the server's
                // version only where the local text still matches the last known server base.
                if let Some((base_title, base_body)) =
                    self.workspace_base_note_text(&session.key.page_id)
                {
                    if current_title == base_title && current_title != poll.page.title {
                        apply_title = Some(poll.page.title.clone());
                    }
                    if current_body == base_body && current_body != poll.page.body {
                        apply_body = Some(poll.page.body.clone());
                    }
                }
            } else {
                // A shared draft starts from the last workspace snapshot; if the user hasn't
                // typed yet, bring in anything newer from the server.
                if current_title == session.opened_title && current_title != poll.page.title {
                    apply_title = Some(poll.page.title.clone());
                }
                if current_body == session.opened_body && current_body != poll.page.body {
                    apply_body = Some(poll.page.body.clone());
                }
            }
            session.title_base = poll.page.title.clone();
            session.body_base = poll.page.body.clone();
        } else {
            let old_title = session.title_base.clone();
            let old_body = session.body_base.clone();
            if poll.conflict_title {
                conflict = true;
                session.title_base = poll.page.title.clone();
            } else {
                if current_title == old_title && poll.page.title != current_title {
                    apply_title = Some(poll.page.title.clone());
                }
                session.title_base = poll.page.title.clone();
            }
            if poll.conflict_body {
                conflict = true;
                session.body_base = poll.page.body.clone();
            } else {
                if current_body == old_body && poll.page.body != current_body {
                    apply_body = Some(poll.page.body.clone());
                }
                session.body_base = poll.page.body.clone();
            }
        }
        session.rev = poll.page.rev;
        session.can_delete = poll.page.can_delete;
        session.can_edit = !read_only;
        session.permission = poll.page.permission.clone();
        session.presence = self.filter_collab_presence(poll.presence);
        session.status = CollabStatus::Live;
        session.error = None;
        let rendered_title = apply_title.clone();
        let rendered_body = apply_body.clone();
        if apply_title.is_some() || apply_body.is_some() {
            self.apply_collab_remote(
                session.local_note,
                apply_title.as_deref(),
                apply_body.as_deref(),
                updated_ms,
            );
        }
        if session.local_note.is_none()
            && let Some(page) = self.shared.workspace.with_me.pages.iter_mut().find(|page| {
                page.owner_user_id == session.key.owner_user_id
                    && page.page_id == session.key.page_id
            })
        {
            if let Some(title) = rendered_title {
                page.title = title;
            } else if current_title == poll.page.title {
                // The server accepted our pushed text; keep the sidebar in step. A pending local
                // edit leaves the sidebar at the last accepted title until the next poll.
                page.title = poll.page.title.clone();
            }
            if let Some(body) = rendered_body {
                page.body = body;
            } else if current_body == poll.page.body {
                page.body = poll.page.body.clone();
            }
            page.updated_ms = poll.page.updated_ms;
            page.permission = poll.page.permission.clone();
        }
        if read_only && session.local_note.is_none() {
            if self.selected_shared.as_ref() == Some(&session.key) {
                self.note_preview = true;
                self.format_shortcuts_open = false;
            }
            if was_editable {
                self.toast("This page is now view-only");
            }
        }
        if let Some((title, body)) = self.collab_texts(session.local_note) {
            session.last_title_seen = title;
            session.last_body_seen = body;
        }
        if conflict && !read_only {
            self.toast("Someone else updated this page — your edit will be saved in a moment");
        }
        true
    }

    // ----- shared to-dos and alarms -----------------------------------------

    pub fn shared_todo(&self, owner_user_id: i64, todo_id: &str) -> Option<&sync::SharedTodo> {
        self.shared
            .workspace
            .with_me
            .todos
            .iter()
            .find(|todo| todo.owner_user_id == owner_user_id && todo.todo_id == todo_id)
    }

    pub fn shared_alarm(&self, owner_user_id: i64, alarm_id: &str) -> Option<&sync::SharedAlarm> {
        self.shared
            .workspace
            .with_me
            .alarms
            .iter()
            .find(|alarm| alarm.owner_user_id == owner_user_id && alarm.alarm_id == alarm_id)
    }

    pub fn todo_group_is_shared(&self, id: u64) -> bool {
        sync::mapped_remote_id(&self.sync.data.workspace, SyncKind::TodoGroup, id)
            .is_some_and(|group| self.shared.workspace.by_me.todo_groups.contains(&group))
    }

    pub fn alarm_group_is_shared(&self, id: u64) -> bool {
        sync::mapped_remote_id(&self.sync.data.workspace, SyncKind::AlarmGroup, id)
            .is_some_and(|group| self.shared.workspace.by_me.alarm_groups.contains(&group))
    }

    pub fn todo_is_shared(&self, id: u64) -> bool {
        let ws = &self.sync.data.workspace;
        if let Some(remote) = sync::mapped_remote_id(ws, SyncKind::Todo, id)
            && self.shared.workspace.by_me.todos.contains(&remote)
        {
            return true;
        }
        self.store
            .todo(id)
            .and_then(|todo| todo.group_id)
            .and_then(|gid| sync::mapped_remote_id(ws, SyncKind::TodoGroup, gid))
            .is_some_and(|group| self.shared.workspace.by_me.todo_groups.contains(&group))
    }

    pub fn alarm_is_shared(&self, id: u64) -> bool {
        let ws = &self.sync.data.workspace;
        if let Some(remote) = sync::mapped_remote_id(ws, SyncKind::Alarm, id)
            && self.shared.workspace.by_me.alarms.contains(&remote)
        {
            return true;
        }
        self.store
            .alarm(id)
            .and_then(|alarm| alarm.group_id)
            .and_then(|gid| sync::mapped_remote_id(ws, SyncKind::AlarmGroup, gid))
            .is_some_and(|group| self.shared.workspace.by_me.alarm_groups.contains(&group))
    }

    fn shared_action_sender(&mut self) -> Option<mpsc::Sender<SharedActionEvent>> {
        if self.shared.action_tx.is_none() || self.shared.action_rx.is_none() {
            let (sender, receiver) = mpsc::channel();
            self.shared.action_rx = Some(receiver);
            self.shared.action_tx = Some(sender.clone());
            Some(sender)
        } else {
            self.shared.action_tx.clone()
        }
    }

    fn spawn_shared_todo_patch(&mut self, key: &sync::SharedTodoKey, patch: &serde_json::Value) {
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let Some(sender) = self.shared_action_sender() else {
            return;
        };
        let generation = self.shared.action_generation;
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        let owner_user_id = key.owner_user_id;
        let todo_id = key.todo_id.clone();
        let patch = patch.clone();
        std::thread::spawn(move || {
            let result = sync::update_shared_todo_request(
                &base_url,
                &session.token,
                owner_user_id,
                &todo_id,
                &patch,
            );
            let _ = sender.send(SharedActionEvent::TodoUpdated {
                generation,
                owner_user_id,
                todo_id,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    pub fn toggle_shared_todo(&mut self, key: &sync::SharedTodoKey, done: bool) {
        let now = self.now_ms();
        let Some(todo) = self.shared_todo(key.owner_user_id, &key.todo_id).cloned() else {
            return;
        };
        if !todo.can_edit() {
            self.toast("This to-do is view-only");
            return;
        }
        let completed_ms = done.then_some(now);
        if let Some(existing) = self
            .shared
            .workspace
            .with_me
            .todos
            .iter_mut()
            .find(|todo| todo.owner_user_id == key.owner_user_id && todo.todo_id == key.todo_id)
        {
            existing.done = done;
            existing.completed_ms = completed_ms;
        }
        if done {
            self.shared.shared_reminded.remove(key);
        }
        let patch = serde_json::json!({ "done": done, "completed_ms": completed_ms });
        self.spawn_shared_todo_patch(key, &patch);
    }

    pub fn begin_shared_todo_edit(&mut self, owner_user_id: i64, todo_id: &str, tx: &mut Tx) {
        let Some(todo) = self.shared_todo(owner_user_id, todo_id).cloned() else {
            return;
        };
        if !todo.can_edit() {
            self.toast("This to-do is view-only");
            return;
        }
        let key = todo.key();
        let focus = format!("shared-todo-edit-{owner_user_id}-{todo_id}");
        self.shared.todo_edit = Some((key, TextEdit::new(todo.title)));
        tx.focus(focus, false);
    }

    pub fn commit_shared_todo_edit(&mut self) {
        let Some((key, edit)) = self.shared.todo_edit.take() else {
            return;
        };
        let title = edit.text.trim().to_string();
        if title.is_empty() {
            return;
        }
        let Some(todo) = self.shared_todo(key.owner_user_id, &key.todo_id).cloned() else {
            return;
        };
        if !todo.can_edit() || todo.title == title {
            return;
        }
        if let Some(existing) = self
            .shared
            .workspace
            .with_me
            .todos
            .iter_mut()
            .find(|todo| todo.owner_user_id == key.owner_user_id && todo.todo_id == key.todo_id)
        {
            existing.title = title.clone();
        }
        let patch = serde_json::json!({ "title": title });
        self.spawn_shared_todo_patch(&key, &patch);
    }

    pub fn cancel_shared_todo_edit(&mut self) {
        self.shared.todo_edit = None;
    }

    pub fn delete_shared_todo(&mut self, owner_user_id: i64, todo_id: &str) {
        let Some(todo) = self.shared_todo(owner_user_id, todo_id).cloned() else {
            return;
        };
        if !todo.can_delete() {
            self.toast("Only people with edit and delete access can delete this to-do");
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let Some(sender) = self.shared_action_sender() else {
            return;
        };
        let generation = self.shared.action_generation;
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        let todo_id = todo_id.to_string();
        std::thread::spawn(move || {
            let result = sync::delete_shared_todo_request(
                &base_url,
                &session.token,
                owner_user_id,
                &todo_id,
            );
            let _ = sender.send(SharedActionEvent::TodoDeleted {
                generation,
                owner_user_id,
                todo_id,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    pub fn add_shared_todo(&mut self, owner_user_id: i64, group_id: &str) {
        let Some(group) = self
            .shared
            .workspace
            .with_me
            .todo_groups
            .iter()
            .find(|group| group.owner_user_id == owner_user_id && group.group_id == group_id)
            .cloned()
        else {
            return;
        };
        if !group.can_edit() {
            self.toast("This to-do group is view-only");
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let Some(sender) = self.shared_action_sender() else {
            return;
        };
        let generation = self.shared.action_generation;
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        let now = self.now_ms();
        let group_id = group_id.to_string();
        let data = serde_json::json!({
            "title": "New to-do",
            "done": false,
            "priority": "medium",
            "created_ms": now,
            "group_id": group_id,
            "order": 0,
        });
        std::thread::spawn(move || {
            let outcome = sync::create_shared_todo_request(
                &base_url,
                &session.token,
                owner_user_id,
                &group_id,
                &data,
            );
            let record_id = outcome.as_ref().ok().cloned().unwrap_or_default();
            let result = outcome.map(|_| ());
            let _ = sender.send(SharedActionEvent::TodoCreated {
                generation,
                owner_user_id,
                record_id,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    pub fn toggle_shared_alarm(&mut self, key: &sync::SharedAlarmKey, enabled: bool) {
        let Some(alarm) = self.shared_alarm(key.owner_user_id, &key.alarm_id).cloned() else {
            return;
        };
        let _ = alarm;
        let now = self.now_ms();
        if let Some(existing) = self
            .shared
            .workspace
            .with_me
            .alarms
            .iter_mut()
            .find(|alarm| {
                alarm.owner_user_id == key.owner_user_id && alarm.alarm_id == key.alarm_id
            })
        {
            existing.enabled = enabled;
            if !enabled {
                existing.snooze_until_ms = None;
            }
        }
        self.shared.shared_handled.insert(key.clone(), now);
        let patch = serde_json::json!({ "action": "set_enabled", "enabled": enabled });
        self.spawn_shared_alarm_patch(key, &patch, None);
    }

    pub fn delete_shared_alarm(&mut self, owner_user_id: i64, alarm_id: &str) {
        if self.shared_alarm(owner_user_id, alarm_id).is_none() {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let Some(sender) = self.shared_action_sender() else {
            return;
        };
        let generation = self.shared.action_generation;
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        let alarm_id = alarm_id.to_string();
        std::thread::spawn(move || {
            let result = sync::delete_shared_alarm_request(
                &base_url,
                &session.token,
                owner_user_id,
                &alarm_id,
            );
            let _ = sender.send(SharedActionEvent::AlarmDeleted {
                generation,
                owner_user_id,
                alarm_id,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    fn spawn_shared_alarm_patch(
        &mut self,
        key: &sync::SharedAlarmKey,
        patch: &serde_json::Value,
        message: Option<String>,
    ) {
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let Some(sender) = self.shared_action_sender() else {
            return;
        };
        let generation = self.shared.action_generation;
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        let owner_user_id = key.owner_user_id;
        let alarm_id = key.alarm_id.clone();
        let patch = patch.clone();
        std::thread::spawn(move || {
            let result = sync::update_shared_alarm_request(
                &base_url,
                &session.token,
                owner_user_id,
                &alarm_id,
                &patch,
            );
            let _ = sender.send(SharedActionEvent::AlarmUpdated {
                generation,
                owner_user_id,
                alarm_id,
                message,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Sends a shared alarm ringing action (dismiss/snooze) after the local workspace was updated.
    pub fn sync_shared_alarm_action(&mut self, key: &sync::SharedAlarmKey, action: &str) {
        let patch = serde_json::json!({ "action": action });
        self.spawn_shared_alarm_patch(key, &patch, None);
    }

    /// Saves a shared alarm editor draft through the shared endpoints.
    pub fn submit_shared_alarm_save(
        &mut self,
        owner_user_id: i64,
        alarm_id: Option<String>,
        group_id: &str,
        data: serde_json::Value,
    ) {
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let Some(sender) = self.shared_action_sender() else {
            return;
        };
        let generation = self.shared.action_generation;
        let base_url = self.sync_base_url();
        let waker = self.waker.clone();
        let group_id = group_id.to_string();
        std::thread::spawn(move || {
            let result = match &alarm_id {
                Some(id) => sync::update_shared_alarm_request(
                    &base_url,
                    &session.token,
                    owner_user_id,
                    id,
                    &data,
                ),
                None => sync::create_shared_alarm_request(
                    &base_url,
                    &session.token,
                    owner_user_id,
                    &group_id,
                    &data,
                )
                .map(|_| ()),
            };
            let _ = sender.send(SharedActionEvent::AlarmSaved {
                generation,
                owner_user_id,
                alarm_id,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    pub fn complete_shared_todo_reminder(&mut self, owner_user_id: i64, todo_id: &str) {
        crate::tray::close_shared_todo_notification(owner_user_id, todo_id);
        let Some(todo) = self.shared_todo(owner_user_id, todo_id).cloned() else {
            return;
        };
        let key = todo.key();
        if todo.can_edit() && !todo.done {
            self.toggle_shared_todo(&key, true);
        }
    }

    pub fn snooze_shared_todo_reminder(&mut self, owner_user_id: i64, todo_id: &str) {
        crate::tray::close_shared_todo_notification(owner_user_id, todo_id);
        let Some(todo) = self.shared_todo(owner_user_id, todo_id).cloned() else {
            return;
        };
        if !todo.can_edit() || todo.done {
            return;
        }
        let key = todo.key();
        let remind_ms = self.now_ms() + crate::reminders::SNOOZE_TODO_MS;
        if let Some(existing) = self
            .shared
            .workspace
            .with_me
            .todos
            .iter_mut()
            .find(|item| item.owner_user_id == owner_user_id && item.todo_id == todo_id)
        {
            existing.remind_ms = Some(remind_ms);
        }
        self.shared.shared_reminded.remove(&key);
        let patch = serde_json::json!({ "remind_ms": remind_ms, "reminded_for_ms": null });
        self.spawn_shared_todo_patch(&key, &patch);
        self.toast("Reminder snoozed 10 minutes");
    }

    fn poll_shared_actions(&mut self, tx: &mut Tx) -> bool {
        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = &self.shared.action_rx {
            loop {
                match rx.try_recv() {
                    Ok(event) => events.push(event),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.shared.action_rx = None;
            self.shared.action_tx = None;
        }
        if events.is_empty() {
            return disconnected;
        }
        let mut changed = false;
        for event in events {
            match event {
                SharedActionEvent::TodoUpdated {
                    generation,
                    owner_user_id: _,
                    todo_id: _,
                    result,
                } => {
                    if generation != self.shared.action_generation {
                        continue;
                    }
                    match result {
                        Ok(()) => self.refresh_shared_workspace(),
                        Err(message) => {
                            self.toast(sync::friendly_share_error(&message));
                            self.refresh_shared_workspace();
                        }
                    }
                    changed = true;
                }
                SharedActionEvent::TodoDeleted {
                    generation,
                    owner_user_id,
                    todo_id,
                    result,
                } => {
                    if generation != self.shared.action_generation {
                        continue;
                    }
                    match result {
                        Ok(()) => {
                            if self.shared.todo_edit.as_ref().is_some_and(|(key, _)| {
                                key.owner_user_id == owner_user_id && key.todo_id == todo_id
                            }) {
                                self.shared.todo_edit = None;
                            }
                            self.toast("To-do deleted");
                            self.refresh_shared_workspace();
                        }
                        Err(message) => {
                            self.toast(sync::friendly_share_error(&message));
                            self.refresh_shared_workspace();
                        }
                    }
                    changed = true;
                }
                SharedActionEvent::TodoCreated {
                    generation,
                    owner_user_id,
                    record_id,
                    result,
                } => {
                    if generation != self.shared.action_generation {
                        continue;
                    }
                    match result {
                        Ok(()) => {
                            self.toast("To-do added");
                            if !record_id.is_empty() {
                                let focus = format!("shared-todo-edit-{owner_user_id}-{record_id}");
                                self.shared.todo_edit = Some((
                                    sync::SharedTodoKey {
                                        owner_user_id,
                                        todo_id: record_id,
                                    },
                                    TextEdit::new("New to-do"),
                                ));
                                tx.focus(focus, false);
                            }
                            self.refresh_shared_workspace();
                        }
                        Err(message) => self.toast(sync::friendly_share_error(&message)),
                    }
                    changed = true;
                }
                SharedActionEvent::AlarmUpdated {
                    generation,
                    owner_user_id: _,
                    alarm_id: _,
                    message,
                    result,
                } => {
                    if generation != self.shared.action_generation {
                        continue;
                    }
                    match result {
                        Ok(()) => {
                            if let Some(message) = message {
                                self.toast(message);
                            }
                            self.refresh_shared_workspace();
                        }
                        Err(message) => {
                            self.toast(sync::friendly_share_error(&message));
                            self.refresh_shared_workspace();
                        }
                    }
                    changed = true;
                }
                SharedActionEvent::AlarmDeleted {
                    generation,
                    owner_user_id: _,
                    alarm_id: _,
                    result,
                } => {
                    if generation != self.shared.action_generation {
                        continue;
                    }
                    match result {
                        Ok(()) => {
                            self.toast("Alarm deleted");
                            self.refresh_shared_workspace();
                        }
                        Err(message) => {
                            self.toast(sync::friendly_share_error(&message));
                            self.refresh_shared_workspace();
                        }
                    }
                    changed = true;
                }
                SharedActionEvent::AlarmSaved {
                    generation,
                    owner_user_id: _,
                    alarm_id,
                    result,
                } => {
                    if generation != self.shared.action_generation {
                        continue;
                    }
                    match result {
                        Ok(()) => {
                            self.toast(if alarm_id.is_some() {
                                "Alarm saved"
                            } else {
                                "Alarm added"
                            });
                            self.refresh_shared_workspace();
                        }
                        Err(message) => self.toast(sync::friendly_share_error(&message)),
                    }
                    changed = true;
                }
            }
        }
        let _ = tx;
        changed
    }

    /// Enabled shared alarms due at `now`, sorted by priority then instant.
    pub fn shared_due_alarms<Tz: chrono::TimeZone>(
        &self,
        now: i64,
        tz: &Tz,
    ) -> Vec<(sync::SharedAlarmKey, sync::SharedAlarm, i64)> {
        let mut due: Vec<(
            sync::SharedAlarmKey,
            sync::SharedAlarm,
            i64,
            crate::model::Priority,
        )> = self
            .shared
            .workspace
            .with_me
            .alarms
            .iter()
            .filter_map(|alarm| {
                let key = alarm.key();
                let mut model = alarm.to_alarm();
                let handled_at = self.shared.shared_handled.get(&key).copied();
                let baseline = handled_at.unwrap_or(self.session_start_ms);
                // A stale past snooze must not re-ring after the user already handled it locally.
                if handled_at.is_some_and(|handled| {
                    model
                        .snooze_until_ms
                        .is_some_and(|snooze| snooze <= handled)
                }) {
                    model.snooze_until_ms = None;
                }
                if !crate::alarm::is_due(&model, baseline, now, tz) {
                    return None;
                }
                let at = if let Some(snooze) = model.snooze_until_ms {
                    snooze
                } else {
                    crate::alarm::occurrence_after(&model, baseline, tz).unwrap_or(i64::MAX)
                };
                Some((key, alarm.clone(), at, model.priority))
            })
            .collect();
        due.sort_by(|a, b| {
            b.3.cmp(&a.3)
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.0.owner_user_id.cmp(&b.0.owner_user_id))
                .then_with(|| a.0.alarm_id.cmp(&b.0.alarm_id))
        });
        due.into_iter()
            .map(|(key, alarm, at, _)| (key, alarm, at))
            .collect()
    }

    pub fn shared_soonest_ring<Tz: chrono::TimeZone>(&self, now: i64, tz: &Tz) -> Option<i64> {
        self.shared
            .workspace
            .with_me
            .alarms
            .iter()
            .filter_map(|alarm| {
                let key = alarm.key();
                let handled_at = self.shared.shared_handled.get(&key).copied();
                let mut model = alarm.to_alarm();
                if handled_at.is_some_and(|handled| {
                    model
                        .snooze_until_ms
                        .is_some_and(|snooze| snooze <= handled)
                }) {
                    model.snooze_until_ms = None;
                }
                crate::alarm::next_ring_ms(&model, now, tz)
            })
            .min()
    }

    pub fn due_shared_todo_reminders(&self, now: i64) -> Vec<sync::SharedTodo> {
        let mut due: Vec<sync::SharedTodo> = self
            .shared
            .workspace
            .with_me
            .todos
            .iter()
            .filter(|todo| {
                let key = todo.key();
                !todo.done
                    && todo.remind_ms.is_some_and(|at| {
                        at <= now && self.shared.shared_reminded.get(&key).copied() != Some(at)
                    })
            })
            .cloned()
            .collect();
        due.sort_by(|a, b| {
            a.remind_ms
                .cmp(&b.remind_ms)
                .then_with(|| a.owner_user_id.cmp(&b.owner_user_id))
                .then_with(|| a.todo_id.cmp(&b.todo_id))
        });
        due
    }

    pub fn next_shared_reminder_ms(&self, after_ms: i64) -> Option<i64> {
        self.shared
            .workspace
            .with_me
            .todos
            .iter()
            .filter(|todo| {
                let key = todo.key();
                !todo.done
                    && todo.remind_ms.is_some_and(|at| at > after_ms)
                    && self.shared.shared_reminded.get(&key).copied() != todo.remind_ms
            })
            .filter_map(|todo| todo.remind_ms)
            .min()
    }

    /// One poll tick for sharing, presence and live collaborative page state.
    pub(crate) fn poll_shared(&mut self, clock: f64, now: i64, tx: &mut Tx) -> bool {
        let mut changed = self.poll_shared_workspace();
        if self.poll_share_events() {
            changed = true;
        }
        if self.poll_people_search(clock) {
            changed = true;
        }
        if self.poll_invitation_events() {
            changed = true;
        }
        if self.poll_shared_delete() {
            changed = true;
        }
        if self.poll_shared_actions(tx) {
            changed = true;
        }

        // Match the active collaboration session to whatever page is open right now.
        let desired = if self.sync.data.signed_in() {
            self.desired_collab_target()
        } else {
            None
        };
        let same_session = matches!(
            (&desired, &self.shared.collab),
            (Some(target), Some(session))
                if session.key == target.key && session.local_note == target.local_note
        );
        if !same_session {
            match desired {
                Some(target) => {
                    self.start_collab_session(target, clock);
                    changed = true;
                }
                None => {
                    if self.shared.collab.is_some() {
                        self.stop_collab_session();
                        changed = true;
                    }
                }
            }
        }

        if self.sync.data.signed_in() {
            if !self.shared.workspace_loaded
                && !self.shared.workspace_loading
                && self.shared.workspace_rx.is_none()
            {
                self.refresh_shared_workspace();
                changed = true;
            }
            let interval = if self.realtime.connected {
                SHARED_REFRESH_REALTIME_SECONDS
            } else {
                SHARED_REFRESH_SECONDS
            };
            let due = *self
                .shared
                .next_workspace_fetch
                .get_or_insert(clock + interval);
            if clock >= due {
                self.shared.next_workspace_fetch = Some(clock + interval);
                if !self.shared.workspace_loading {
                    self.refresh_shared_workspace();
                    changed = true;
                }
            }
        } else {
            self.shared.next_workspace_fetch = None;
        }

        if self.poll_collab_events(clock, now) {
            changed = true;
        }

        // Note local typing activity for presence.
        let active_local = self
            .shared
            .collab
            .as_ref()
            .and_then(|session| session.local_note);
        if let Some((title, body)) = self.collab_texts(active_local)
            && let Some(session) = self.shared.collab.as_mut()
            && (title != session.last_title_seen || body != session.last_body_seen)
        {
            session.last_title_seen = title;
            session.last_body_seen = body;
            session.last_activity_clock = clock;
            changed = true;
        }

        let should_poll = self.shared.collab.as_ref().is_some_and(|session| {
            !session.in_flight
                && session.rx.is_none()
                && clock >= session.next_poll_at
                && session.status != CollabStatus::Ended
        });
        if should_poll {
            self.start_collab_poll(clock);
            changed = true;
        }

        if self.realtime() && self.sync.data.signed_in() {
            let mut next_wake: Option<f64> = None;
            if let Some(due) = self.shared.next_workspace_fetch {
                next_wake = Some(next_wake.map_or(due, |current: f64| current.min(due)));
            }
            if let Some(session) = &self.shared.collab
                && session.rx.is_none()
                && session.next_poll_at.is_finite()
            {
                next_wake = Some(next_wake.map_or(session.next_poll_at, |current: f64| {
                    current.min(session.next_poll_at)
                }));
            }
            if let Some(due) = next_wake {
                let wait = (due - clock).max(0.05);
                tx.wake_after_key(WAKE_SHARED, Duration::from_secs_f64(wait));
            }
        }
        changed
    }
}
