//! Application state and behaviour for Sol: drafts, navigation, alarms, settings and persistence.
//! Views read this state; handlers mutate it through the methods here.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike, Weekday};
use rune::{AppHandle, CloseResponse, Image, ImageCache, LiveRegion, TextEdit, Tx, WakeKey, Waker};
use rune_kit::{HourCycle, TimeValue, TimeWheelState};

use crate::alarm;
use crate::attachments;
use crate::calendar_ui::CalendarUi;
use crate::format::{self, FormatAction};
use crate::history_store::{HistoryStore, PageRevision};
use crate::model::*;
use crate::pdf;
use crate::realtime::RealtimeUi;
use crate::reminders;
use crate::sharing::{SharedKey, SharedUi};
use crate::social::SocialUi;
use crate::sound::SoundEngine;
use crate::storage::Storage;
use crate::sync::{self, SyncFailure, SyncFetch, SyncPlan, SyncState, SyncStore, WorkspaceSync};
use crate::theme::resolve_dark;
use crate::transfer;
use crate::tray::{self, TrayCommand};
use crate::undo::UndoStack;
use crate::updater::{self, UpdateInfo};

const WAKE_ALARM: WakeKey = WakeKey::new(1);
const WAKE_CLOCK: WakeKey = WakeKey::new(2);
const WAKE_RING_PUMP: WakeKey = WakeKey::new(3);
const WAKE_AUTOSAVE: WakeKey = WakeKey::new(4);
const WAKE_UPDATE: WakeKey = WakeKey::new(5);
const WAKE_SYNC: WakeKey = WakeKey::new(6);
const WAKE_REMINDER: WakeKey = WakeKey::new(8);
/// Seconds without edits before the store is written to disk.
const AUTOSAVE_DELAY: f64 = 0.5;
/// Real sessions re-check GitHub for a newer release every six hours (plus once at startup).
const UPDATE_CHECK_INTERVAL: f64 = 6.0 * 3600.0;
/// How long transient toasts stay on screen (logical clock seconds).
const TOAST_SECONDS: f64 = 2.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Notes,
    Todos,
    Calendar,
    Alarms,
    /// Bundled release notes and author credits.
    Releases,
}

/// The sidebar row currently in double-click rearrange mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrangeItem {
    Page(u64),
    Group(u64),
}

/// A page or page group being dragged in the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarDrag {
    Page(u64),
    Group(u64),
}

/// The sidebar row currently under an in-flight drag, with insert-before/after placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidebarDrop {
    pub drag: SidebarDrag,
    pub target: SidebarDrag,
    pub after: bool,
}

/// A destructive Trash action waiting for confirmation in a small modal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrashConfirm {
    Note(u64),
    Empty,
}

/// Values chosen in the to-do schedule dialog and stored on a to-do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TodoScheduleValue {
    pub due_ms: Option<i64>,
    pub reminder_offset_min: Option<i32>,
    pub remind_ms: Option<i64>,
    pub repeat: Option<TodoRepeat>,
}

/// Which to-do a schedule dialog edits (None = the next added to-do).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TodoScheduleTarget {
    New,
    Todo(u64),
}

/// Inline schedule dialog for a due date/time, reminder and repeat pattern.
pub struct TodoScheduleEditor {
    pub target: TodoScheduleTarget,
    pub due_date: Option<NaiveDate>,
    pub time_buf: TextEdit,
    pub reminder_offset_min: Option<i32>,
    pub repeat: Option<TodoRepeat>,
    pub weekly_days: u8,
    pub calendar_year: i32,
    pub calendar_month: u32,
    pub error: Option<String>,
}

/// Coalesced text edit waiting to be pushed onto the undo stack.
pub struct PendingUndo {
    pub label: String,
    pub before: Store,
    pub due_clock: f64,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Notes,
        Section::Todos,
        Section::Calendar,
        Section::Alarms,
        Section::Releases,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Notes => "Notes",
            Section::Todos => "To-dos",
            Section::Calendar => "Calendar",
            Section::Alarms => "Alarms",
            Section::Releases => "What's New",
        }
    }
}

/// Edit buffers for one note page. `TextEdit` is the source of truth while typing; `poll`
/// copies changes into the `Store`.
pub struct NoteDraft {
    pub title: TextEdit,
    pub body: TextEdit,
}

impl NoteDraft {
    pub fn from_note(note: &Note) -> Self {
        NoteDraft {
            title: TextEdit::new(note.title.clone()),
            body: TextEdit::new(note.body.clone()),
        }
    }
}

/// The alarm editor panel (create when `id` is None, otherwise edit).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlarmEditorShared {
    pub owner_user_id: i64,
    pub owner_name: String,
    /// Existing shared alarm id, or None when adding a new alarm to a shared group.
    pub alarm_id: Option<String>,
    pub group_id: String,
    pub group_name: String,
}

pub struct AlarmEditor {
    pub id: Option<u64>,
    pub hour: u8,
    pub minute: u8,
    pub time_buf: TextEdit,
    /// Drum picker state synchronized with `time_buf`/`hour`/`minute`.
    pub time_wheel: TimeWheelState,
    pub label: TextEdit,
    pub priority: Priority,
    pub repeat: Repeat,
    /// Monthly day of month (1–31) when the editor is in monthly-repeat mode.
    pub monthly_day: Option<u8>,
    /// Chosen calendar date: the exact date for one-shot alarms, or the start date from which a
    /// repeating alarm's weekly/monthly schedule applies.
    pub date: NaiveDate,
    /// Whether the calendar popup is open.
    pub calendar_open: bool,
    /// Month currently shown in the calendar popup.
    pub calendar_year: i32,
    pub calendar_month: u32,
    /// Alarm group chosen in the editor (None = ungrouped).
    pub group_id: Option<u64>,
    /// When set, this editor is editing/creating an alarm in someone else's shared group.
    pub shared: Option<AlarmEditorShared>,
    pub error: Option<String>,
}

/// Where the in-app updater currently stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Ready,
    Failed,
}

/// Messages sent from the update worker thread back to the UI thread.
pub enum UpdateEvent {
    Checked(Result<Option<UpdateInfo>, String>),
    Downloaded(Result<PathBuf, String>),
}

/// In-app updater state: the last check result, an optional in-flight operation and test overrides.
pub struct UpdateUi {
    pub phase: UpdatePhase,
    pub info: Option<UpdateInfo>,
    pub error: Option<String>,
    pub downloaded: Option<PathBuf>,
    pub receiver: Option<Receiver<UpdateEvent>>,
    /// Override the GitHub API base (tests / mirrors).
    pub api_base: Option<String>,
    /// Override the GitHub repository (`owner/name`).
    pub repo: Option<String>,
    /// Override the folder update files are downloaded into (tests).
    pub download_dir: Option<PathBuf>,
}

impl Default for UpdateUi {
    fn default() -> Self {
        UpdateUi {
            phase: UpdatePhase::Idle,
            info: None,
            error: None,
            downloaded: None,
            receiver: None,
            api_base: None,
            repo: None,
            download_dir: None,
        }
    }
}

/// What a group picker/dialog is acting on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupPick {
    /// Move a page into the chosen page group.
    Page(u64),
    /// Move a to-do into the chosen to-do group.
    Todo(u64),
    /// Move an alarm into the chosen alarm group.
    Alarm(u64),
    /// Choose the target group for the next to-do added from the add row.
    NewTodo,
}

impl GroupPick {
    pub fn kind(self) -> GroupKind {
        match self {
            GroupPick::Page(_) => GroupKind::Pages,
            GroupPick::Todo(_) | GroupPick::NewTodo => GroupKind::Todos,
            GroupPick::Alarm(_) => GroupKind::Alarms,
        }
    }
}

/// Editor state for creating or renaming a group (pages, to-dos or alarms).
pub struct GroupEditor {
    pub kind: GroupKind,
    /// None = creating a new group, Some(id) = renaming that group.
    pub id: Option<u64>,
    pub name: TextEdit,
    /// When creating from a picker, move this item (or set the new-to-do target) into the new group.
    pub assign: Option<GroupPick>,
    pub error: Option<String>,
}

/// The alarm currently ringing. Only one rings at a time; other due alarms queue behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RingShared {
    pub key: crate::sync::SharedAlarmKey,
    pub owner_name: String,
    pub label: String,
    pub time_text: String,
    pub repeat_label: String,
}

pub struct Ring {
    pub alarm_id: u64,
    pub priority: Priority,
    pub since_ms: i64,
    /// Set when the ringing alarm came from another account's shared workspace.
    pub shared: Option<RingShared>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncPhase {
    StartingAuth,
    AwaitingBrowser,
    Exchanging,
    Syncing,
}

/// In-memory PKCE verifier for one in-progress browser sign-in.
pub struct PendingAuth {
    pub state: String,
    pub verifier: String,
    pub base_url: String,
}

pub struct PlannedSync {
    pub plan: SyncPlan,
    pub manual: bool,
    pub base_url: String,
    pub token: String,
}

pub enum SyncEvent {
    AuthStarted {
        generation: u64,
        result: Result<String, String>,
    },
    AuthExchanged {
        generation: u64,
        result: Result<sync::AuthExchange, String>,
    },
    Synced {
        generation: u64,
        result: Result<SyncFetch, SyncFailure>,
    },
}

pub enum SessionEvent {
    Updated {
        generation: u64,
        result: Result<Vec<sync::AccountSession>, String>,
        notice: Option<&'static str>,
    },
}

pub enum McpEvent {
    Loaded {
        generation: u64,
        result: Result<Vec<sync::McpToken>, String>,
    },
    Generated {
        generation: u64,
        result: Result<sync::CreatedMcpToken, String>,
    },
    Revoked {
        generation: u64,
        key_id: i64,
        result: Result<(), String>,
    },
}

pub enum AttachmentEvent {
    Uploaded {
        attachment_id: String,
        result: Result<String, String>,
    },
    Downloaded {
        attachment_id: String,
        result: Result<sync::RemoteAttachment, String>,
    },
}

/// Export formats offered from a page menu and Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Markdown,
    BundleZip,
    Pdf,
    AllZip,
}

pub enum AvatarEvent {
    Loaded {
        generation: u64,
        result: Result<Vec<u8>, String>,
    },
}

/// Account/sync UI state plus the blocking worker channel.
pub struct SyncUi {
    pub data: SyncState,
    pub store: Option<SyncStore>,
    pub phase: Option<SyncPhase>,
    pub error: Option<String>,
    pub pending_auth: Option<PendingAuth>,
    pub pending_sync: Option<PlannedSync>,
    pub rx: Option<Receiver<SyncEvent>>,
    pub generation: u64,
    /// Device sessions for the signed-in account (Account window).
    pub sessions: Vec<sync::AccountSession>,
    pub sessions_loaded: bool,
    pub sessions_loading: bool,
    pub sessions_error: Option<String>,
    pub sessions_rx: Option<Receiver<SessionEvent>>,
    pub sessions_generation: u64,
    /// Personal MCP keys for the signed-in account (Settings).
    pub mcp_tokens: Vec<sync::McpToken>,
    pub mcp_tokens_loaded: bool,
    pub mcp_tokens_loading: bool,
    pub mcp_error: Option<String>,
    pub mcp_rx: Option<Receiver<McpEvent>>,
    pub mcp_generation: u64,
    /// Newly generated MCP key secret, shown once until Settings closes.
    pub mcp_new_key: Option<sync::CreatedMcpToken>,
    /// Background download of the Ocean profile photo from its R2/S3 URL.
    pub avatar_rx: Option<Receiver<AvatarEvent>>,
    pub avatar_requested_url: Option<String>,
    pub avatar_generation: u64,
    /// Logical-clock deadline of the next automatic sync.
    pub next_sync_at: Option<f64>,
    /// Enables the interval sync loop (real sessions set this; tests may opt in).
    pub auto_sync: bool,
    /// Test/dev override for the backend base URL.
    pub backend_override: Option<String>,
    /// Last Ocean authorize URL produced by the backend (used to reopen the browser).
    pub last_auth_url: Option<String>,
}

impl SyncUi {
    fn new(mut data: SyncState, store: Option<SyncStore>) -> Self {
        data.normalize();
        Self {
            data,
            store,
            phase: None,
            error: None,
            pending_auth: None,
            pending_sync: None,
            rx: None,
            generation: 0,
            sessions: Vec::new(),
            sessions_loaded: false,
            sessions_loading: false,
            sessions_error: None,
            sessions_rx: None,
            sessions_generation: 0,
            mcp_tokens: Vec::new(),
            mcp_tokens_loaded: false,
            mcp_tokens_loading: false,
            mcp_error: None,
            mcp_rx: None,
            mcp_generation: 0,
            mcp_new_key: None,
            avatar_rx: None,
            avatar_requested_url: None,
            avatar_generation: 0,
            next_sync_at: None,
            auto_sync: false,
            backend_override: None,
            last_auth_url: None,
        }
    }
}

fn mcp_error_copy(message: &str, fallback: &str) -> String {
    let lower = message.to_ascii_lowercase();
    if lower.contains("session expired") || lower.contains("session ended") {
        "Your session ended. Sign in again to manage MCP keys.".to_string()
    } else {
        fallback.to_string()
    }
}

fn next_mcp_key_name(tokens: &[sync::McpToken]) -> String {
    for number in 1..=10_000 {
        let name = format!("MCP key {number}");
        if !tokens.iter().any(|token| token.name == name) {
            return name;
        }
    }
    "MCP key".to_string()
}

pub struct State {
    pub store: Store,
    pub section: Section,

    // Notes
    pub selected_note: Option<u64>,
    /// Shared page currently open from another Ocean account (None when editing local pages).
    pub selected_shared: Option<SharedKey>,
    /// Sidebar page or group exposed to inline up/down reorder controls (set by double-click).
    pub sidebar_arrange: Option<ArrangeItem>,
    /// Page or group currently being dragged in the sidebar.
    pub sidebar_dragging: Option<SidebarDrag>,
    /// Hovered drop target for the active sidebar drag.
    pub sidebar_drop: Option<SidebarDrop>,
    pub note_drafts: HashMap<u64, NoteDraft>,
    pub note_search: TextEdit,
    pub note_preview: bool,
    /// In-page find bar state while reading or editing a note (`Ctrl/Cmd+F`).
    pub find: Option<crate::find::NoteFind>,
    /// Ctrl/Cmd+K quick open over actions, pages, to-dos, events and alarms.
    pub command_palette: Option<crate::palette::CommandPalette>,
    /// Tray/global quick capture overlay state.
    pub quick_capture: Option<crate::quick_capture::QuickCapture>,
    /// Set by the tray command thread; consumed on the next poll to focus the overlay.
    pub pending_quick_capture: bool,
    /// Page export menu popover.
    pub note_menu_open: bool,
    /// Decoded local attachment images keyed by attachment id.
    pub attachment_images: HashMap<String, Image>,
    /// Attachments whose decode was already attempted (prevents retry loops).
    pub attempted_images: std::collections::HashSet<String>,
    /// Demo/headless attachment bytes when no data directory exists.
    pub memory_attachments: HashMap<String, Vec<u8>>,
    /// Background attachment upload/download worker channel and in-flight ids.
    pub attachment_rx: Option<Receiver<AttachmentEvent>>,
    pub attachment_uploading: std::collections::HashSet<String>,
    pub attachment_downloading: std::collections::HashSet<String>,
    /// Whether the main Notes pane is showing Trash.
    pub trash_open: bool,
    /// Pending confirmation for Delete forever / Empty trash.
    pub trash_confirm: Option<TrashConfirm>,
    /// Inline page history drawer.
    pub history_open: bool,
    /// Selected revision index in the history drawer.
    pub history_selected: usize,
    /// Undo/redo stack and coalesced text edit wait.
    pub undo: UndoStack,
    pub undo_pending: Option<PendingUndo>,
    /// Undo snapshots for the open shared page's draft (local edits only).
    pub shared_undo: Vec<(String, String)>,
    pub shared_redo: Vec<(String, String)>,
    pub shared_undo_pending: Option<((String, String), f64)>,
    pub shared_last_draft: Option<(String, String)>,
    pub shared_undo_key: Option<SharedKey>,
    pub history: HistoryStore,
    /// The editor's on-demand "Formatting shortcuts" popover.
    pub format_shortcuts_open: bool,
    /// Group create/rename dialog (None when closed).
    pub group_editor: Option<GroupEditor>,
    /// What the open group picker dialog is moving/choosing (None when closed).
    pub group_picker: Option<GroupPick>,

    // To-dos
    pub todo_new: TextEdit,
    /// Priority applied to the next added to-do (cycled with the pill in the add row).
    pub todo_new_priority: Priority,
    /// To-do group for the next added to-do (None = ungrouped).
    pub todo_new_group: Option<u64>,
    pub todo_edit: Option<(u64, TextEdit)>,
    pub todo_filter: TodoFilter,
    /// Schedule chosen for the next to-do added from the add row.
    pub todo_new_schedule: TodoScheduleValue,
    /// Open schedule dialog, if any.
    pub todo_schedule: Option<TodoScheduleEditor>,

    // Alarms
    pub alarm_editor: Option<AlarmEditor>,
    pub ring: Option<Ring>,
    pub engine: SoundEngine,
    pub handled: HashMap<u64, i64>,
    pub session_start_ms: i64,

    // Branding & updates
    /// Embedded SOL logo, decoded once in `setup_images` (None before setup / in bare unit tests).
    pub logo: Option<Image>,
    /// Embedded Ocean logo (copied from the Ocean repo) for the Account window.
    pub ocean_logo: Option<Image>,
    /// Downloaded Ocean/R2/S3 profile photo; initials are the fallback until it decodes.
    pub avatar_image: Option<Image>,
    pub image_cache: Option<ImageCache>,
    /// In-app updater state (checks GitHub Releases, downloads and installs updates).
    pub update: UpdateUi,
    /// Cloud account + local-first sync state and worker.
    pub sync: SyncUi,
    /// Page sharing and live collaboration state.
    pub shared: SharedUi,
    /// Comments, notifications and remote history state.
    pub social: SocialUi,
    /// Personal calendar view, event editor and shared-event viewer state.
    pub calendar: CalendarUi,
    /// Feature-flagged WebSocket push transport (HTTP polling remains the fallback).
    pub realtime: RealtimeUi,
    /// Waker from `AppSpec::setup`, used by update worker threads to trigger a poll.
    pub waker: Option<Waker>,
    /// Logical-clock deadline of the next periodic update check (real sessions).
    pub next_update_check: Option<f64>,

    // Background tray & window lifecycle (real sessions; headless/tests simulate via fields)
    /// Real system tray handle; dropping it removes the icon. None in demo/headless runs.
    pub tray: Option<rune::Tray>,
    /// Commands sent by the tray callback thread, drained in `poll`.
    pub tray_rx: Option<Receiver<TrayCommand>>,
    /// Why the tray could not be created, if it failed in a real session.
    pub tray_error: Option<String>,
    /// Whether a tray icon is active (real icon, or simulated in tests).
    pub tray_available: bool,
    /// Whether a desktop tray host is displaying the icon (None until the host answers).
    pub tray_host_shown: Option<bool>,
    /// Last menu checkmark state pushed to the tray, to avoid redundant updates.
    pub tray_menu_muted: Option<bool>,
    /// Last alarm-ringing menu state pushed to the tray.
    pub tray_menu_ringing: Option<bool>,
    /// Last tooltip pushed to the tray.
    pub tray_tooltip: Option<String>,
    /// Whether the one-time "still running in the tray" notification was shown.
    pub tray_hint_shown: bool,
    /// App handle used to hide, reopen and quit the window from state handlers.
    pub app_handle: Option<AppHandle<State>>,
    /// True while the close button has tucked the window into the system tray.
    pub hidden_to_tray: bool,
    /// Set when the tray's Quit command was handled (lets tests observe the request).
    pub quit_requested: bool,

    // Settings and overlays
    pub settings_open: bool,
    /// Dedicated Account / Ocean sign-in window.
    pub account_open: bool,
    pub notice: Option<String>,
    /// Last failure applying the "open at startup" preference to the OS (real sessions only).
    pub autostart_error: Option<String>,

    // Persistence and clock
    pub storage: Option<Storage>,
    pub fixture_now_ms: Option<i64>,
    pub silent_audio: bool,
    pub dirty: bool,
    pub save_due: Option<f64>,
    pub save_error: Option<String>,
    pub saved_flash: Option<f64>,
    pub last_saved_ms: Option<i64>,
    pub last_clock: f64,
    pub last_minute: i64,
    /// Last wall-clock second seen by `poll`, used to tick countdowns live.
    pub last_second: i64,
    pub toast: Option<(String, f64)>,
    /// When true the current toast offers an Undo button for the last store change.
    pub toast_undo: bool,
}

impl State {
    /// `AppSpec::init`: headless CLI runs use the deterministic fixture, real runs load from disk.
    pub fn init() -> Self {
        if rune::is_headless() {
            Self::demo()
        } else {
            Self::interactive()
        }
    }

    /// Deterministic fixture with no disk or audio access, used by headless runs and tests.
    pub fn demo() -> Self {
        let now = demo_now_ms();
        let store = Store::seeded(now);
        Self::assemble(store, None, Some(now), true, None)
    }

    /// Fixture seeded at an explicit instant (tests that drive the clock).
    pub fn demo_at(now_ms: i64) -> Self {
        let store = Store::seeded(now_ms);
        Self::assemble(store, None, Some(now_ms), true, None)
    }

    /// Loads from an explicit storage on a fixed clock with audio disabled (tests, isolated runs).
    pub fn with_storage_and_clock(storage: Storage, now_ms: i64) -> Self {
        let loaded = storage.load(now_ms);
        Self::assemble(
            loaded.store,
            Some(storage),
            Some(now_ms),
            true,
            loaded.notice,
        )
    }

    /// A real session: loads from the user's data folder, saves changes there, plays audio.
    pub fn interactive() -> Self {
        let storage = Storage::for_current_user();
        let now = current_unix_ms();
        let loaded = storage.load(now);
        let mut state = Self::assemble(loaded.store, Some(storage), None, false, loaded.notice);
        state.sync.auto_sync = true;
        state.reconcile_autostart();
        state
    }

    /// Makes the OS startup registration match the saved preference (Windows Run key, Linux XDG
    /// autostart). Demo fixtures, headless runs and tests never touch OS startup state.
    pub fn reconcile_autostart(&mut self) {
        if !self.realtime() {
            return;
        }
        match crate::autostart::apply_current(self.store.settings.open_at_startup) {
            Ok(()) => self.autostart_error = None,
            Err(err) => self.autostart_error = Some(err),
        }
    }

    /// Toggles "Open Sol at startup", applying it to the OS immediately in real sessions.
    pub fn toggle_open_at_startup(&mut self) {
        let target = !self.store.settings.open_at_startup;
        if self.realtime()
            && let Err(err) = crate::autostart::apply_current(target)
        {
            self.autostart_error = Some(err);
            self.toast("Couldn't change the startup setting");
            return;
        }
        self.store.settings.open_at_startup = target;
        self.autostart_error = None;
        self.touch();
        self.toast(if target {
            "Sol will open at startup"
        } else {
            "Sol won't open at startup"
        });
    }

    fn assemble(
        store: Store,
        storage: Option<Storage>,
        fixture_now_ms: Option<i64>,
        silent_audio: bool,
        notice: Option<String>,
    ) -> Self {
        let now = fixture_now_ms.unwrap_or_else(current_unix_ms);
        let mut store = store;
        let cutoff = now.saturating_sub(30 * 24 * 60 * 60 * 1000);
        store.purge_trash_older_than(cutoff);
        let attachment_dir = storage.as_ref().map(|st| st.data_dir().to_path_buf());
        attachments::gc_unreferenced(&mut store, attachment_dir.as_deref(), now);
        let drafts = store
            .notes
            .iter()
            .map(|n| (n.id, NoteDraft::from_note(n)))
            .collect();
        let selected_note = store.notes_in_sidebar_order().first().map(|n| n.id);
        let sync_ui = match &storage {
            Some(storage) => {
                let sync_store = SyncStore::in_dir(storage.data_dir());
                let data = sync_store.load();
                SyncUi::new(data, Some(sync_store))
            }
            None => SyncUi::new(SyncState::default(), None),
        };
        let section = match std::env::var("SOL_SECTION").ok().as_deref() {
            Some("todos") => Section::Todos,
            Some("calendar") => Section::Calendar,
            Some("alarms") => Section::Alarms,
            Some("releases") => Section::Releases,
            _ => Section::Notes,
        };
        State {
            store,
            section,
            selected_note,
            selected_shared: None,
            sidebar_arrange: None,
            sidebar_dragging: None,
            sidebar_drop: None,
            note_drafts: drafts,
            note_search: TextEdit::default(),
            note_preview: true,
            find: None,
            command_palette: None,
            quick_capture: None,
            pending_quick_capture: false,
            note_menu_open: false,
            attachment_images: HashMap::new(),
            attempted_images: std::collections::HashSet::new(),
            memory_attachments: HashMap::new(),
            attachment_rx: None,
            attachment_uploading: std::collections::HashSet::new(),
            attachment_downloading: std::collections::HashSet::new(),
            trash_open: false,
            trash_confirm: None,
            history_open: false,
            history_selected: 0,
            undo: UndoStack::new(),
            undo_pending: None,
            shared_undo: Vec::new(),
            shared_redo: Vec::new(),
            shared_undo_pending: None,
            shared_last_draft: None,
            shared_undo_key: None,
            history: match &storage {
                Some(st) => HistoryStore::in_dir(st.data_dir()),
                None => HistoryStore::memory(),
            },
            format_shortcuts_open: false,
            group_editor: None,
            group_picker: None,
            todo_new: TextEdit::default(),
            todo_new_priority: Priority::Medium,
            todo_new_group: None,
            todo_edit: None,
            todo_filter: TodoFilter::Active,
            todo_new_schedule: TodoScheduleValue::default(),
            todo_schedule: None,
            alarm_editor: None,
            ring: None,
            engine: SoundEngine::new(),
            handled: HashMap::new(),
            session_start_ms: now,
            logo: None,
            ocean_logo: None,
            avatar_image: None,
            image_cache: None,
            update: UpdateUi::default(),
            sync: sync_ui,
            shared: SharedUi::new(),
            social: SocialUi::new(),
            calendar: CalendarUi::new(now),
            realtime: RealtimeUi::new(),
            waker: None,
            next_update_check: None,
            tray: None,
            tray_rx: None,
            tray_error: None,
            tray_available: false,
            tray_host_shown: None,
            tray_menu_muted: None,
            tray_menu_ringing: None,
            tray_tooltip: None,
            tray_hint_shown: false,
            app_handle: None,
            hidden_to_tray: false,
            quit_requested: false,
            settings_open: false,
            account_open: false,
            notice,
            autostart_error: None,
            storage,
            fixture_now_ms,
            silent_audio,
            dirty: false,
            save_due: None,
            save_error: None,
            saved_flash: None,
            last_saved_ms: None,
            last_clock: 0.0,
            last_minute: now.div_euclid(60_000),
            last_second: now.div_euclid(1000),
            toast: None,
            toast_undo: false,
        }
    }

    /// Called once from `AppSpec::setup`: decodes the embedded SOL logo before the first frame.
    pub fn setup_images(&mut self, waker: Waker) {
        let cache = ImageCache::new(waker.clone());
        let bytes: std::sync::Arc<[u8]> = include_bytes!("../assets/icons/sol-256.png")
            .as_slice()
            .into();
        let logo = cache.load(bytes);
        let _ = logo.wait();
        self.logo = Some(logo);
        let ocean_bytes: std::sync::Arc<[u8]> = include_bytes!("../assets/icons/ocean-256.png")
            .as_slice()
            .into();
        let ocean_logo = cache.load(ocean_bytes);
        let _ = ocean_logo.wait();
        self.ocean_logo = Some(ocean_logo);
        self.image_cache = Some(cache);
        self.waker = Some(waker.clone());
        // Real sessions check GitHub Releases in the background right after startup. Headless
        // runs, demo fixtures and tests never touch the network on their own.
        if self.realtime() {
            tray::set_notification_waker(waker.clone());
            self.start_update_check();
            self.setup_tray(waker);
        }
    }

    // ----- system tray & background operation --------------------------------

    /// Creates the tray icon in real sessions. Headless/demo runs never call this.
    fn setup_tray(&mut self, waker: Waker) {
        match tray::spawn(waker) {
            Ok((handle, rx)) => {
                self.tray = Some(handle);
                self.tray_rx = Some(rx);
                self.tray_available = true;
                self.tray_error = None;
                self.tray_menu_muted = Some(self.store.settings.muted);
                self.tray_menu_ringing = Some(false);
            }
            Err(err) => {
                self.tray = None;
                self.tray_rx = None;
                self.tray_available = false;
                self.tray_error = Some(err);
            }
        }
    }

    /// Whether closing the window should hide Sol into the system tray instead of quitting.
    pub fn should_hide_on_close(&self) -> bool {
        self.store.settings.close_to_tray && self.tray_available
    }

    /// Handles a user-initiated window close (close button, Alt+F4, window menu). With a live
    /// tray and the setting on, the window hides and the app keeps running so alarms ring;
    /// otherwise closing proceeds normally and exits Sol.
    pub fn handle_close_request(&mut self) -> CloseResponse {
        if !self.should_hide_on_close() {
            return CloseResponse::Close;
        }
        self.hidden_to_tray = true;
        if let Some(handle) = &self.app_handle {
            handle.hide();
        }
        if !self.tray_hint_shown && self.realtime() && self.app_handle.is_some() {
            self.tray_hint_shown = true;
            tray::notify_info(
                "Sol is still running",
                "Alarms keep ringing in the background. Use the tray icon to open or quit Sol.",
            );
        }
        CloseResponse::Defer
    }

    /// Shows and focuses the main window (creating it if needed); `token` is the Wayland
    /// activation token from a tray primary click, when the desktop provided one.
    pub fn open_window(&mut self, token: Option<String>) {
        if let Some(handle) = &self.app_handle {
            match token.filter(|t| !t.is_empty()) {
                Some(token) => handle.activate(token),
                None => handle.open(),
            }
        }
        self.hidden_to_tray = false;
    }

    /// Called by the app's single-instance reopen hook: the default Rune behaviour brings the
    /// hidden window back, we just remember that it is visible again.
    pub fn mark_reopened(&mut self) {
        self.hidden_to_tray = false;
    }

    /// Toggles "Keep alarms running when closed" (hides to tray instead of quitting).
    pub fn toggle_close_to_tray(&mut self) {
        self.store.settings.close_to_tray = !self.store.settings.close_to_tray;
        self.touch();
        let on = self.store.settings.close_to_tray;
        self.toast(if on {
            "Closing the window keeps Sol in the tray"
        } else {
            "Closing the window quits Sol"
        });
    }

    /// Executes one tray menu/icon command. Returns true when state changed.
    pub fn handle_tray_command(&mut self, command: TrayCommand) -> bool {
        match command {
            TrayCommand::Open { token } => {
                self.open_window(token);
                true
            }
            TrayCommand::QuickCapture => {
                self.open_window(None);
                self.pending_quick_capture = true;
                true
            }
            TrayCommand::ToggleMute => {
                self.store.settings.muted = !self.store.settings.muted;
                self.touch();
                true
            }
            TrayCommand::Quit => {
                self.quit_requested = true;
                let _ = self.save_now();
                if let Some(handle) = &self.app_handle {
                    handle.quit();
                }
                true
            }
            TrayCommand::SnoozeAlarm => {
                if self.ring.is_some() {
                    self.ring_snooze();
                    true
                } else {
                    false
                }
            }
            TrayCommand::DismissAlarm => {
                if self.ring.is_some() {
                    self.ring_dismiss();
                    true
                } else {
                    false
                }
            }
            TrayCommand::HostShown(shown) => {
                self.tray_host_shown = Some(shown);
                true
            }
        }
    }

    /// Executes a click on a system notification. Snooze / Dismiss buttons control the ringing
    /// alarm without opening the window; clicking the notification body brings Sol forward.
    pub fn handle_notification_click(&mut self, click: &rune_notify::Click) -> bool {
        if let Some(rest) = click.id.strip_prefix(tray::SHARED_TODO_NOTIFICATION_PREFIX) {
            let Some((owner_raw, todo_id)) = rest.split_once(':') else {
                return false;
            };
            let Ok(owner_user_id) = owner_raw.parse::<i64>() else {
                return false;
            };
            let todo_id = todo_id.to_string();
            match click.action() {
                Some(tray::ACTION_COMPLETE) => {
                    self.complete_shared_todo_reminder(owner_user_id, &todo_id);
                    return true;
                }
                Some(tray::ACTION_SNOOZE) => {
                    self.snooze_shared_todo_reminder(owner_user_id, &todo_id);
                    return true;
                }
                _ => {
                    self.open_window(None);
                    self.section = Section::Todos;
                    self.todo_filter = TodoFilter::Active;
                    return true;
                }
            }
        }
        if let Some(raw_id) = click.id.strip_prefix(tray::TODO_NOTIFICATION_PREFIX) {
            let Ok(todo_id) = raw_id.parse::<u64>() else {
                return false;
            };
            match click.action() {
                Some(tray::ACTION_COMPLETE) => {
                    self.complete_todo_reminder(todo_id);
                    return true;
                }
                Some(tray::ACTION_SNOOZE) => {
                    self.snooze_todo_reminder(todo_id);
                    return true;
                }
                _ => {
                    self.open_window(None);
                    self.section = Section::Todos;
                    self.todo_filter = TodoFilter::Active;
                    return true;
                }
            }
        }
        match click.action() {
            Some(tray::ACTION_SNOOZE) => {
                if self.ring.is_some() {
                    self.ring_snooze();
                    true
                } else {
                    false
                }
            }
            Some(tray::ACTION_DISMISS) => {
                if self.ring.is_some() {
                    self.ring_dismiss();
                    true
                } else {
                    false
                }
            }
            _ => {
                self.open_window(None);
                true
            }
        }
    }

    /// Pushes menu/tooltip changes to the real tray icon when its state differs.
    fn sync_tray(&mut self) {
        let Some(tray) = &self.tray else {
            return;
        };
        let muted = self.store.settings.muted;
        let ringing = self.ring.is_some();
        if self.tray_menu_muted != Some(muted) || self.tray_menu_ringing != Some(ringing) {
            tray.set_menu(tray::menu(muted, ringing));
            self.tray_menu_muted = Some(muted);
            self.tray_menu_ringing = Some(ringing);
        }
        let tooltip = match &self.ring {
            Some(ring) => {
                let label = if let Some(shared) = &ring.shared {
                    shared.label.trim().to_string()
                } else {
                    self.store
                        .alarm(ring.alarm_id)
                        .map(|a| a.label.trim().to_string())
                        .unwrap_or_default()
                };
                if label.is_empty() {
                    "Sol — alarm ringing!".to_string()
                } else {
                    format!("Sol — alarm: {label}")
                }
            }
            None => "Sol — alarms keep running in the background".to_string(),
        };
        if self.tray_tooltip.as_deref() != Some(tooltip.as_str()) {
            tray.set_tooltip(&tooltip);
            self.tray_tooltip = Some(tooltip);
        }
    }

    // ----- in-app updates ----------------------------------------------------

    fn update_download_dir(&self) -> std::path::PathBuf {
        self.update
            .download_dir
            .clone()
            .unwrap_or_else(updater::updates_dir)
    }

    fn update_marker_writable(&self) -> bool {
        self.update.download_dir.is_some() || self.realtime()
    }

    /// Checks the latest GitHub release on a worker thread. Manual checks work in any session
    /// (tests point `update.api_base` / `update.repo` at a local mock server).
    pub fn start_update_check(&mut self) {
        if matches!(
            self.update.phase,
            UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::Ready
        ) {
            return;
        }
        let api = self
            .update
            .api_base
            .clone()
            .unwrap_or_else(updater::api_base);
        let repo = self
            .update
            .repo
            .clone()
            .unwrap_or_else(updater::default_repo);
        let platform = updater::Platform::current();
        let (sender, receiver) = mpsc::channel();
        let waker = self.waker.clone();
        self.update.receiver = Some(receiver);
        self.update.error = None;
        self.update.phase = UpdatePhase::Checking;
        std::thread::spawn(move || {
            let result = updater::check_latest(&api, &repo, updater::CURRENT_VERSION, platform);
            let _ = sender.send(UpdateEvent::Checked(result));
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Downloads the available update on a worker thread.
    pub fn start_update_download(&mut self) {
        if self.update.phase != UpdatePhase::Available {
            return;
        }
        let Some(info) = self.update.info.clone() else {
            return;
        };
        let dir = self.update_download_dir();
        let dest = updater::download_path(&dir, &info.asset_name);
        let (sender, receiver) = mpsc::channel();
        let waker = self.waker.clone();
        self.update.receiver = Some(receiver);
        self.update.error = None;
        self.update.phase = UpdatePhase::Downloading;
        std::thread::spawn(move || {
            let result = updater::download_asset(&info, &dest).map(|()| dest);
            let _ = sender.send(UpdateEvent::Downloaded(result));
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    fn poll_updates(&mut self) -> bool {
        let Some(result) = self.update.receiver.as_ref().map(|rx| rx.try_recv()) else {
            return false;
        };
        match result {
            Ok(event) => {
                self.update.receiver = None;
                match event {
                    UpdateEvent::Checked(Ok(Some(info))) => {
                        self.update.info = Some(info);
                        self.update.phase = UpdatePhase::Available;
                        if self.store.settings.auto_update {
                            // Automatically stage the verified download; installing still waits for
                            // a normal quit/restart so active work is never interrupted.
                            self.start_update_download();
                        }
                    }
                    UpdateEvent::Checked(Ok(None)) => {
                        self.update.info = None;
                        self.update.phase = UpdatePhase::UpToDate;
                    }
                    UpdateEvent::Checked(Err(err)) => {
                        self.update.phase = UpdatePhase::Failed;
                        self.update.error = Some(err);
                    }
                    UpdateEvent::Downloaded(Ok(path)) => {
                        let mut pending_error = None;
                        if self.store.settings.auto_update
                            && self.update_marker_writable()
                            && let Some(info) = self.update.info.clone()
                        {
                            let dir = self.update_download_dir();
                            if let Err(err) = updater::write_pending(&dir, &info, &path) {
                                pending_error = Some(err);
                            }
                        }
                        if let Some(err) = pending_error {
                            self.update.phase = UpdatePhase::Failed;
                            self.update.error = Some(err);
                        } else {
                            self.update.downloaded = Some(path);
                            self.update.phase = UpdatePhase::Ready;
                        }
                    }
                    UpdateEvent::Downloaded(Err(err)) => {
                        self.update.phase = UpdatePhase::Failed;
                        self.update.error = Some(err);
                    }
                }
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.update.receiver = None;
                self.update.phase = UpdatePhase::Failed;
                self.update.error = Some("The update worker stopped unexpectedly.".into());
                true
            }
        }
    }

    /// Toggles automatic update installation. Turning it on while a release is available starts the
    /// background download right away; turning it on after a manual download stages the pending
    /// install; turning it off waits for **Restart & update** instead.
    pub fn toggle_auto_update(&mut self) {
        let on = !self.store.settings.auto_update;
        self.store.settings.auto_update = on;
        self.touch();
        if self.update_marker_writable() {
            let dir = self.update_download_dir();
            if on {
                match self.update.phase {
                    UpdatePhase::Available => self.start_update_download(),
                    UpdatePhase::Ready => {
                        if let (Some(info), Some(source)) =
                            (self.update.info.clone(), self.update.downloaded.clone())
                        {
                            let _ = updater::write_pending(&dir, &info, &source);
                        }
                    }
                    _ => {}
                }
            } else {
                updater::remove_pending(&dir);
            }
        } else if on && self.update.phase == UpdatePhase::Available {
            self.start_update_download();
        }
        self.toast(if on {
            "Updates install automatically when Sol quits"
        } else {
            "Updates wait for Restart & update"
        });
    }

    /// Installs a downloaded automatic update on normal quit (real sessions only): the helper
    /// replaces the binary without relaunching, so the next launch opens the new version.
    pub fn install_ready_update_on_quit(&mut self) {
        if !self.realtime() || !self.store.settings.auto_update {
            return;
        }
        if self.update.phase != UpdatePhase::Ready {
            return;
        }
        let (Some(info), Some(source)) = (self.update.info.clone(), self.update.downloaded.clone())
        else {
            return;
        };
        if !updater::can_replace_install(&info.install_target) {
            return;
        }
        let _ = updater::spawn_helper_with_launch(&info, &source, false);
    }

    /// Hands the downloaded update to the new binary's helper mode and exits so it can replace
    /// this installation and relaunch Sol. Disabled in demo/headless sessions so tests and
    /// screenshots can never replace running binaries.
    pub fn apply_update_and_restart(&mut self) {
        if self.silent_audio {
            self.toast("Updates are disabled in demo mode");
            return;
        }
        let (Some(info), Some(source)) = (self.update.info.clone(), self.update.downloaded.clone())
        else {
            return;
        };
        if self.update.phase != UpdatePhase::Ready {
            return;
        }
        if !updater::can_replace_install(&info.install_target) {
            self.update.phase = UpdatePhase::Failed;
            self.update.error = Some(
                "Sol can't replace itself in this folder. Download the installer from GitHub Releases."
                    .into(),
            );
            self.toast("Couldn't update this install folder");
            return;
        }
        let _ = self.save_now();
        match updater::spawn_helper(&info, &source) {
            Ok(()) => std::process::exit(0),
            Err(err) => {
                self.update.phase = UpdatePhase::Failed;
                self.update.error = Some(err);
                self.toast("Couldn't start the update helper");
            }
        }
    }

    // ----- account & local-first sync ---------------------------------------

    pub fn sync_base_url(&self) -> String {
        sync::backend_url(
            self.sync.backend_override.as_deref(),
            &self.sync.data.server_url,
        )
    }

    fn persist_sync_state(&mut self) {
        if let Some(store) = self.sync.store.clone() {
            let _ = store.save(&self.sync.data);
        }
    }

    fn load_sessions(&mut self) {
        if !self.sync.data.signed_in() {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        self.sync.sessions_generation += 1;
        let generation = self.sync.sessions_generation;
        self.sync.sessions_loading = true;
        self.sync.sessions_error = None;
        let (sender, receiver) = mpsc::channel();
        self.sync.sessions_rx = Some(receiver);
        let waker = self.waker.clone();
        let token = session.token;
        std::thread::spawn(move || {
            let result = sync::fetch_sessions_request(&base_url, &token);
            let _ = sender.send(SessionEvent::Updated {
                generation,
                result,
                notice: None,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    fn update_sessions(&mut self, session_ids: Vec<i64>, notice: &'static str) {
        if session_ids.is_empty() {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        self.sync.sessions_generation += 1;
        let generation = self.sync.sessions_generation;
        self.sync.sessions_loading = true;
        self.sync.sessions_error = None;
        let (sender, receiver) = mpsc::channel();
        self.sync.sessions_rx = Some(receiver);
        let waker = self.waker.clone();
        let token = session.token;
        std::thread::spawn(move || {
            let result = sync::revoke_sessions_request(&base_url, &token, &session_ids);
            let _ = sender.send(SessionEvent::Updated {
                generation,
                result,
                notice: Some(notice),
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Signs one other device out of the signed-in account.
    pub fn revoke_account_session(&mut self, id: i64) {
        if self.sync.sessions_loading {
            return;
        }
        self.update_sessions(vec![id], "Device signed out");
    }

    /// Signs every other device out, keeping this device signed in.
    pub fn sign_out_other_sessions(&mut self) {
        if self.sync.sessions_loading {
            return;
        }
        let ids: Vec<i64> = self
            .sync
            .sessions
            .iter()
            .filter(|session| !session.current)
            .map(|session| session.id)
            .collect();
        self.update_sessions(ids, "Other devices signed out");
    }

    /// Retries loading the device list in the Account window.
    pub fn retry_sessions(&mut self) {
        if !self.sync.sessions_loading {
            self.load_sessions();
        }
    }

    fn reset_mcp_state(&mut self) {
        self.sync.mcp_tokens.clear();
        self.sync.mcp_tokens_loaded = false;
        self.sync.mcp_tokens_loading = false;
        self.sync.mcp_error = None;
        self.sync.mcp_rx = None;
        self.sync.mcp_generation += 1;
        self.sync.mcp_new_key = None;
    }

    fn load_mcp_tokens(&mut self) {
        if !self.sync.data.signed_in() || self.sync.mcp_tokens_loading {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        self.sync.mcp_generation += 1;
        let generation = self.sync.mcp_generation;
        self.sync.mcp_tokens_loading = true;
        self.sync.mcp_error = None;
        let (sender, receiver) = mpsc::channel();
        self.sync.mcp_rx = Some(receiver);
        let waker = self.waker.clone();
        let token = session.token;
        std::thread::spawn(move || {
            let result = sync::fetch_mcp_tokens_request(&base_url, &token);
            let _ = sender.send(McpEvent::Loaded { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Retries loading the MCP key list after a failed request.
    pub fn retry_mcp_tokens(&mut self) {
        if !self.sync.mcp_tokens_loading {
            self.load_mcp_tokens();
        }
    }

    /// Turns the MCP settings panel on or off and loads the account's keys when enabled.
    pub fn toggle_mcp_enabled(&mut self) {
        self.store.settings.mcp_enabled = !self.store.settings.mcp_enabled;
        self.touch();
        if self.store.settings.mcp_enabled {
            self.load_mcp_tokens();
        } else {
            self.sync.mcp_generation += 1;
            self.sync.mcp_rx = None;
            self.sync.mcp_tokens_loading = false;
            self.sync.mcp_error = None;
            self.sync.mcp_new_key = None;
        }
    }

    /// Generates a new personal MCP key. The secret is shown once in Settings.
    pub fn generate_mcp_key(&mut self) {
        if !self.sync.data.signed_in() || self.sync.mcp_tokens_loading {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        let name = next_mcp_key_name(&self.sync.mcp_tokens);
        self.sync.mcp_generation += 1;
        let generation = self.sync.mcp_generation;
        self.sync.mcp_tokens_loading = true;
        self.sync.mcp_error = None;
        let (sender, receiver) = mpsc::channel();
        self.sync.mcp_rx = Some(receiver);
        let waker = self.waker.clone();
        let token = session.token;
        std::thread::spawn(move || {
            let result = sync::create_mcp_token_request(&base_url, &token, &name);
            let _ = sender.send(McpEvent::Generated { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Revokes one personal MCP key so it stops working immediately.
    pub fn revoke_mcp_key(&mut self, key_id: i64) {
        if !self.sync.data.signed_in() || self.sync.mcp_tokens_loading {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        self.sync.mcp_generation += 1;
        let generation = self.sync.mcp_generation;
        self.sync.mcp_tokens_loading = true;
        self.sync.mcp_error = None;
        let (sender, receiver) = mpsc::channel();
        self.sync.mcp_rx = Some(receiver);
        let waker = self.waker.clone();
        let token = session.token;
        std::thread::spawn(move || {
            let result = sync::revoke_mcp_token_request(&base_url, &token, key_id);
            let _ = sender.send(McpEvent::Revoked {
                generation,
                key_id,
                result,
            });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    /// Starts Ocean sign-in: PKCE verifier stays in memory; backend returns a browser URL.
    pub fn start_ocean_sign_in(&mut self) {
        if self.sync.data.signed_in()
            || matches!(
                self.sync.phase,
                Some(SyncPhase::StartingAuth | SyncPhase::Exchanging)
            )
        {
            return;
        }
        let base_url = self.sync_base_url();
        self.sync.data.server_url = base_url.clone();
        let (verifier, challenge) = sync::generate_pkce();
        let state = sync::generate_state();
        self.sync.generation += 1;
        let generation = self.sync.generation;
        self.sync.pending_auth = Some(PendingAuth {
            state: state.clone(),
            verifier,
            base_url: base_url.clone(),
        });
        self.sync.pending_sync = None;
        self.sync.last_auth_url = None;
        self.sync.error = None;
        self.sync.phase = Some(SyncPhase::StartingAuth);
        let (sender, receiver) = mpsc::channel();
        self.sync.rx = Some(receiver);
        let waker = self.waker.clone();
        let device = sync::device_label();
        std::thread::spawn(move || {
            let result = sync::start_auth_request(&base_url, &state, &challenge, &device);
            let _ = sender.send(SyncEvent::AuthStarted { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    pub fn cancel_sign_in(&mut self) {
        if !matches!(
            self.sync.phase,
            Some(SyncPhase::StartingAuth | SyncPhase::AwaitingBrowser | SyncPhase::Exchanging)
        ) {
            return;
        }
        self.sync.generation += 1;
        self.sync.rx = None;
        self.sync.pending_auth = None;
        self.sync.phase = None;
        self.sync.error = None;
        self.sync.last_auth_url = None;
        self.toast("Sign-in cancelled");
    }

    /// Reopens the Ocean sign-in page in the system browser.
    pub fn reopen_auth_url(&mut self, tx: &mut Tx) {
        if let Some(url) = self.sync.last_auth_url.clone() {
            let _ = tx.open_url(&url);
            self.toast("Opened Ocean sign-in in your browser");
        }
    }

    /// Handles a `sol://auth/callback?...` deep link from the browser sign-in flow.
    /// Returns true when the link was an auth callback (even if it was rejected).
    pub fn handle_auth_callback(&mut self, url: &str) -> bool {
        let Some(callback) = sync::parse_auth_callback(url) else {
            return false;
        };
        self.account_open = true;
        self.settings_open = false;
        self.open_window(None);
        let Some(pending) = self.sync.pending_auth.take() else {
            self.sync.error =
                Some("That sign-in link expired. Start sign-in again from Settings.".into());
            self.toast(sync::friendly_error_message("That sign-in link expired."));
            return true;
        };
        if callback.state.as_deref() != Some(pending.state.as_str()) {
            self.sync.pending_auth = Some(pending);
            self.sync.error = Some("That sign-in link was for a different sign-in attempt.".into());
            self.toast(sync::friendly_error_message(
                "That sign-in link was for a different sign-in attempt.",
            ));
            return true;
        }
        if let Some(error) = callback.error.clone() {
            let detail = callback
                .error_description
                .clone()
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| error.clone());
            self.sync.generation += 1;
            self.sync.rx = None;
            self.sync.phase = None;
            self.sync.last_auth_url = None;
            self.sync.error = Some(detail.clone());
            self.toast(sync::friendly_error_message(&detail));
            return true;
        }
        let Some(code) = callback.code.clone().filter(|code| !code.trim().is_empty()) else {
            self.sync.pending_auth = Some(pending);
            self.sync.error = Some("The sign-in link was missing its code. Try again.".into());
            self.toast(sync::friendly_error_message(
                "The sign-in link was missing its code.",
            ));
            return true;
        };

        self.account_open = true;
        self.settings_open = false;
        self.open_window(None);
        self.sync.data.server_url = pending.base_url.clone();
        self.sync.generation += 1;
        let generation = self.sync.generation;
        self.sync.phase = Some(SyncPhase::Exchanging);
        self.sync.error = None;
        self.sync.last_auth_url = None;
        let base_url = pending.base_url;
        let verifier = pending.verifier;
        let device_id = self.sync.data.device_id.clone();
        let (sender, receiver) = mpsc::channel();
        self.sync.rx = Some(receiver);
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::exchange_auth_code_request(&base_url, &code, &verifier, &device_id);
            let _ = sender.send(SyncEvent::AuthExchanged { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
        true
    }

    pub fn sign_out(&mut self) {
        let Some(session) = self.sync.data.session.take() else {
            return;
        };
        let base_url = self.sync_base_url();
        if self.sync.auto_sync {
            let token = session.token.clone();
            std::thread::spawn(move || sync::logout_request(&base_url, &token));
        }
        self.sync.generation += 1;
        self.sync.rx = None;
        self.sync.pending_auth = None;
        self.sync.pending_sync = None;
        self.sync.phase = None;
        self.sync.error = None;
        self.sync.last_auth_url = None;
        self.sync.next_sync_at = None;
        self.sync.sessions.clear();
        self.sync.sessions_loaded = false;
        self.sync.sessions_loading = false;
        self.sync.sessions_error = None;
        self.sync.sessions_rx = None;
        self.sync.sessions_generation += 1;
        self.reset_mcp_state();
        self.sync.data.last_sync_ms = None;
        self.undo.clear();
        self.undo_pending = None;
        self.shared_undo.clear();
        self.shared_redo.clear();
        self.shared_undo_pending = None;
        self.history_open = false;
        self.social.reset();
        self.reset_shared_state();
        if self.section == Section::Notes && self.selected_note.is_none() {
            self.selected_note = self.store.notes_in_sidebar_order().first().map(|n| n.id);
        }
        self.persist_sync_state();
        self.toast("Signed out — your notes stay on this device");
    }

    /// Manual "Sync now" action from Settings or the sidebar account row.
    pub fn sync_now(&mut self) {
        if !self.sync.data.signed_in() {
            self.toast("Sign in with Ocean to sync");
            return;
        }
        if self.sync.rx.is_some() {
            self.toast("Sync already in progress");
            return;
        }
        self.start_sync(true);
    }

    pub(crate) fn start_sync(&mut self, manual: bool) {
        if self.sync.rx.is_some() || !self.sync.data.signed_in() {
            return;
        }
        let Some(session) = self.sync.data.session.clone() else {
            return;
        };
        let base_url = self.sync_base_url();
        self.sync.data.server_url = base_url.clone();
        let now = self.now_ms();
        let plan = sync::prepare_sync(&self.store, &mut self.sync.data.workspace, now);
        let cursor = self.sync.data.workspace.cursor;
        let device_id = self.sync.data.device_id.clone();
        let token = session.token;
        self.sync.generation += 1;
        let generation = self.sync.generation;
        let client_time_ms = plan.client_time_ms;
        let changes = plan.changes.clone();
        self.sync.pending_sync = Some(PlannedSync {
            plan,
            manual,
            base_url: base_url.clone(),
            token: token.clone(),
        });
        self.sync.phase = Some(SyncPhase::Syncing);
        self.sync.error = None;
        self.sync.next_sync_at = Some(self.last_clock + self.sync_interval_seconds());
        let (sender, receiver) = mpsc::channel();
        self.sync.rx = Some(receiver);
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::fetch_sync(
                &base_url,
                &token,
                &device_id,
                cursor,
                client_time_ms,
                &changes,
            );
            let _ = sender.send(SyncEvent::Synced { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
        self.persist_sync_state();
    }

    fn apply_refreshed_session(&mut self, refreshed: Option<sync::AuthExchange>) {
        if let Some(exchange) = refreshed
            && let Some(session) = self.sync.data.session.as_mut()
        {
            session.token = exchange.token;
            session.expires_at = exchange.expires_at;
            session.user = exchange.user;
        }
    }

    fn handle_sync_event(&mut self, event: SyncEvent, clock: f64, now: i64, tx: &mut Tx) -> bool {
        match event {
            SyncEvent::AuthStarted { generation, result } => {
                if generation != self.sync.generation {
                    return false;
                }
                self.sync.rx = None;
                match result {
                    Ok(url) => {
                        self.sync.phase = Some(SyncPhase::AwaitingBrowser);
                        self.sync.last_auth_url = Some(url.clone());
                        let _ = tx.open_url(&url);
                        self.toast("Finish signing in with Ocean in your browser");
                    }
                    Err(message) => {
                        self.sync.phase = None;
                        self.sync.pending_auth = None;
                        self.sync.error = Some(message.clone());
                        self.toast(sync::friendly_error_message(&message));
                    }
                }
                true
            }
            SyncEvent::AuthExchanged { generation, result } => {
                if generation != self.sync.generation {
                    return false;
                }
                self.sync.rx = None;
                match result {
                    Ok(exchange) => {
                        let base_url = self.sync_base_url();
                        let owner = sync::workspace_owner(&base_url, exchange.user.id);
                        if self.sync.data.workspace.owner.as_deref() != Some(owner.as_str()) {
                            self.sync.data.workspace = WorkspaceSync {
                                owner: Some(owner),
                                ..WorkspaceSync::default()
                            };
                        }
                        self.sync.data.server_url = base_url;
                        self.sync.data.session = Some(sync::Session {
                            token: exchange.token,
                            expires_at: exchange.expires_at,
                            user: exchange.user.clone(),
                        });
                        self.sync.phase = None;
                        self.sync.error = None;
                        self.sync.pending_auth = None;
                        self.sync.pending_sync = None;
                        self.sync.next_sync_at = None;
                        self.sync.data.last_sync_ms = None;
                        self.persist_sync_state();
                        self.reset_mcp_state();
                        self.refresh_shared_workspace();
                        self.toast(format!("Signed in as {}", exchange.user.name));
                        if self.account_open {
                            self.load_sessions();
                        }
                        if self.sync.auto_sync {
                            self.start_sync(false);
                        }
                    }
                    Err(message) => {
                        self.sync.phase = None;
                        self.sync.pending_auth = None;
                        self.sync.error = Some(message.clone());
                        self.toast(sync::friendly_error_message(&message));
                    }
                }
                true
            }
            SyncEvent::Synced { generation, result } => {
                if generation != self.sync.generation {
                    return false;
                }
                self.sync.rx = None;
                let Some(pending) = self.sync.pending_sync.take() else {
                    self.sync.phase = None;
                    return true;
                };
                match result {
                    Ok(fetch) => {
                        self.apply_refreshed_session(fetch.refreshed.clone());
                        let outcome = sync::apply_sync_pages(
                            &mut self.store,
                            &mut self.sync.data.workspace,
                            &self.sync.data.device_id,
                            &pending.plan,
                            &fetch.pages,
                            now,
                        );
                        let server_time = fetch
                            .pages
                            .last()
                            .map(|page| page.server_time_ms)
                            .unwrap_or(now);
                        self.sync.data.last_sync_ms = Some(server_time);
                        self.sync.phase = None;
                        self.sync.error = None;
                        if outcome.store_changed {
                            self.after_remote_sync();
                        }
                        // Queue a follow-up batch immediately when more local changes remain
                        // (for example workspaces larger than the per-request limit).
                        let follow_up =
                            sync::prepare_sync(&self.store, &mut self.sync.data.workspace, now);
                        let has_follow_up = follow_up.total_changes > 0;
                        self.persist_sync_state();
                        if pending.manual {
                            let message = if outcome.pulled > 0
                                || outcome.conflicts > 0
                                || pending.plan.total_changes > 0
                            {
                                "Sync complete"
                            } else {
                                "Already up to date"
                            };
                            self.toast(message);
                        } else if outcome.pristine_replaced {
                            self.toast("Synced with your account");
                        }
                        if has_follow_up && self.sync.auto_sync {
                            self.start_sync(false);
                        } else if !self.sync.auto_sync {
                            self.sync.next_sync_at = None;
                        } else {
                            self.sync.next_sync_at = Some(clock + self.sync_interval_seconds());
                        }
                    }
                    Err(failure) => {
                        self.apply_refreshed_session(failure.refreshed.clone());
                        match failure.error {
                            sync::SyncFetchError::Unauthorized(message) => {
                                self.sync.data.session = None;
                                self.sync.phase = None;
                                self.sync.error = Some(message);
                                self.sync.next_sync_at = None;
                                self.sync.data.last_sync_ms = None;
                                self.persist_sync_state();
                                self.toast("Your session ended — sign in again to keep syncing");
                                self.sync.sessions.clear();
                                self.sync.sessions_loaded = false;
                                self.sync.sessions_loading = false;
                                self.sync.sessions_error = None;
                                self.sync.sessions_rx = None;
                                self.sync.sessions_generation += 1;
                                self.reset_mcp_state();
                                self.reset_shared_state();
                            }
                            sync::SyncFetchError::Other(message) => {
                                self.sync.phase = None;
                                self.sync.error = Some(message.clone());
                                self.persist_sync_state();
                                if pending.manual {
                                    self.toast(sync::friendly_error_message(&message));
                                }
                                self.sync.next_sync_at = if self.sync.auto_sync {
                                    Some(clock + 15.0)
                                } else {
                                    None
                                };
                            }
                        }
                    }
                }
                true
            }
        }
    }

    fn ensure_avatar(&mut self) {
        if !self.sync.data.signed_in() {
            if self.sync.avatar_requested_url.is_some() || self.sync.avatar_rx.is_some() {
                self.sync.avatar_generation += 1;
                self.sync.avatar_rx = None;
                self.sync.avatar_requested_url = None;
            }
            self.avatar_image = None;
            return;
        }
        let url = self
            .sync
            .data
            .session
            .as_ref()
            .and_then(|session| session.user.avatar_url.clone())
            .map(|url| url.trim().to_string())
            .filter(|url| !url.is_empty());
        let Some(url) = url else {
            if self.sync.avatar_requested_url.is_some() || self.sync.avatar_rx.is_some() {
                self.sync.avatar_generation += 1;
                self.sync.avatar_rx = None;
                self.sync.avatar_requested_url = None;
            }
            self.avatar_image = None;
            return;
        };
        if self.sync.avatar_requested_url.as_deref() == Some(url.as_str()) {
            return;
        }
        self.sync.avatar_requested_url = Some(url.clone());
        self.sync.avatar_generation += 1;
        let generation = self.sync.avatar_generation;
        self.sync.avatar_rx = None;
        self.avatar_image = None;
        if !sync::allowed_avatar_url(&url) {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        self.sync.avatar_rx = Some(receiver);
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let result = sync::fetch_avatar_bytes(&url);
            let _ = sender.send(AvatarEvent::Loaded { generation, result });
            if let Some(wake) = waker {
                wake();
            }
        });
    }

    fn poll_avatar(&mut self) -> bool {
        let received = self.sync.avatar_rx.as_ref().map(|rx| match rx.try_recv() {
            Ok(event) => Ok(event),
            Err(TryRecvError::Empty) => Err(false),
            Err(TryRecvError::Disconnected) => Err(true),
        });
        match received {
            Some(Ok(AvatarEvent::Loaded { generation, result })) => {
                if generation != self.sync.avatar_generation {
                    return false;
                }
                self.sync.avatar_rx = None;
                if let Ok(bytes) = result
                    && let Some(cache) = &self.image_cache
                {
                    let bytes: std::sync::Arc<[u8]> = bytes.into();
                    let image = cache.load_scaled(bytes, 64.0, 2.0);
                    self.avatar_image = Some(image);
                }
                true
            }
            Some(Err(true)) => {
                self.sync.avatar_rx = None;
                true
            }
            _ => false,
        }
    }

    fn poll_sessions(&mut self) -> bool {
        let received = self
            .sync
            .sessions_rx
            .as_ref()
            .map(|rx| match rx.try_recv() {
                Ok(event) => Ok(event),
                Err(TryRecvError::Empty) => Err(false),
                Err(TryRecvError::Disconnected) => Err(true),
            });
        match received {
            Some(Ok(SessionEvent::Updated {
                generation,
                result,
                notice,
            })) => {
                if generation != self.sync.sessions_generation {
                    return false;
                }
                self.sync.sessions_rx = None;
                self.sync.sessions_loading = false;
                match result {
                    Ok(sessions) => {
                        self.sync.sessions = sessions;
                        self.sync.sessions_loaded = true;
                        self.sync.sessions_error = None;
                        if let Some(notice) = notice {
                            self.toast(notice);
                        }
                    }
                    Err(message) => {
                        self.sync.sessions_error = Some(message);
                    }
                }
                true
            }
            Some(Err(true)) => {
                self.sync.sessions_rx = None;
                self.sync.sessions_loading = false;
                self.sync.sessions_error =
                    Some("The device list worker stopped unexpectedly.".into());
                true
            }
            _ => false,
        }
    }

    fn poll_mcp(&mut self) -> bool {
        let received = self.sync.mcp_rx.as_ref().map(|rx| match rx.try_recv() {
            Ok(event) => Ok(event),
            Err(TryRecvError::Empty) => Err(false),
            Err(TryRecvError::Disconnected) => Err(true),
        });
        match received {
            Some(Ok(McpEvent::Loaded { generation, result })) => {
                if generation != self.sync.mcp_generation {
                    return false;
                }
                self.sync.mcp_rx = None;
                self.sync.mcp_tokens_loading = false;
                match result {
                    Ok(tokens) => {
                        self.sync.mcp_tokens = tokens;
                        self.sync.mcp_tokens_loaded = true;
                        self.sync.mcp_error = None;
                    }
                    Err(message) => {
                        self.sync.mcp_error = Some(mcp_error_copy(
                            &message,
                            "Couldn't load your MCP keys. Please try again.",
                        ));
                    }
                }
                true
            }
            Some(Ok(McpEvent::Generated { generation, result })) => {
                if generation != self.sync.mcp_generation {
                    return false;
                }
                self.sync.mcp_rx = None;
                self.sync.mcp_tokens_loading = false;
                match result {
                    Ok(created) => {
                        let info = created.info.clone();
                        self.sync.mcp_tokens.retain(|token| token.id != info.id);
                        self.sync.mcp_tokens.push(info);
                        self.sync
                            .mcp_tokens
                            .sort_by_key(|token| std::cmp::Reverse(token.id));
                        self.sync.mcp_tokens_loaded = true;
                        self.sync.mcp_error = None;
                        self.sync.mcp_new_key = Some(created);
                        self.toast("MCP key generated");
                    }
                    Err(message) => {
                        self.sync.mcp_error = Some(mcp_error_copy(
                            &message,
                            "Couldn't generate a key. Please try again.",
                        ));
                    }
                }
                true
            }
            Some(Ok(McpEvent::Revoked {
                generation,
                key_id,
                result,
            })) => {
                if generation != self.sync.mcp_generation {
                    return false;
                }
                self.sync.mcp_rx = None;
                self.sync.mcp_tokens_loading = false;
                match result {
                    Ok(()) => {
                        self.sync.mcp_tokens.retain(|token| token.id != key_id);
                        if self
                            .sync
                            .mcp_new_key
                            .as_ref()
                            .is_some_and(|key| key.info.id == key_id)
                        {
                            self.sync.mcp_new_key = None;
                        }
                        self.sync.mcp_error = None;
                        self.toast("MCP key revoked");
                    }
                    Err(message) => {
                        self.sync.mcp_error = Some(mcp_error_copy(
                            &message,
                            "Couldn't revoke that key. Please try again.",
                        ));
                    }
                }
                true
            }
            Some(Err(true)) => {
                self.sync.mcp_rx = None;
                self.sync.mcp_tokens_loading = false;
                self.sync.mcp_error =
                    Some("Couldn't update your MCP keys. Please try again.".to_string());
                true
            }
            _ => false,
        }
    }

    fn poll_sync(&mut self, clock: f64, now: i64, tx: &mut Tx) -> bool {
        let mut changed = self.poll_sessions();
        if self.poll_mcp() {
            changed = true;
        }
        if self.poll_avatar() {
            changed = true;
        }
        let received = self.sync.rx.as_ref().map(|rx| match rx.try_recv() {
            Ok(event) => Ok(event),
            Err(TryRecvError::Empty) => Err(false),
            Err(TryRecvError::Disconnected) => Err(true),
        });
        match received {
            Some(Ok(event)) => {
                changed |= self.handle_sync_event(event, clock, now, tx);
            }
            Some(Err(true)) => {
                self.sync.rx = None;
                self.sync.pending_auth = None;
                self.sync.pending_sync = None;
                self.sync.phase = None;
                self.sync.error = Some("The sync worker stopped unexpectedly.".into());
                self.sync.next_sync_at = if self.sync.auto_sync && self.sync.data.signed_in() {
                    Some(clock + 15.0)
                } else {
                    None
                };
                changed = true;
            }
            _ => {}
        }

        let auto = self.sync.auto_sync;
        if auto && self.sync.data.signed_in() {
            if self.sync.rx.is_none() {
                let due = self.sync.next_sync_at.unwrap_or(clock);
                if clock >= due {
                    self.start_sync(false);
                    changed = true;
                } else {
                    tx.wake_at_key(WAKE_SYNC, due);
                }
            }
        } else if !self.sync.data.signed_in() {
            self.sync.next_sync_at = None;
        }
        self.ensure_avatar();
        changed
    }

    /// Called after remote changes touched the local store: refresh drafts/selection and schedule save.
    fn after_remote_sync(&mut self) {
        self.note_drafts
            .retain(|id, _| self.store.note(*id).is_some_and(|note| !note.is_trashed()));
        for note in self.store.notes.iter().filter(|n| !n.is_trashed()) {
            match self.note_drafts.get_mut(&note.id) {
                Some(draft) => {
                    if draft.title.text != note.title {
                        draft.title.replace_text(note.title.clone());
                    }
                    if draft.body.text != note.body {
                        draft.body.replace_text(note.body.clone());
                    }
                }
                None => {
                    self.note_drafts.insert(note.id, NoteDraft::from_note(note));
                }
            }
        }
        let selected_missing = self
            .selected_note
            .is_some_and(|id| self.store.note(id).is_none_or(|note| note.is_trashed()));
        if self.selected_note.is_none() || selected_missing {
            self.selected_note = self.store.notes_in_sidebar_order().first().map(|n| n.id);
            self.note_preview = true;
            self.history_open = false;
        }
        if self.trash_open && self.store.trashed_notes().is_empty() {
            self.trash_open = false;
        }
        if self
            .todo_edit
            .as_ref()
            .is_some_and(|(id, _)| self.store.todo(*id).is_none())
        {
            self.todo_edit = None;
        }
        if self
            .alarm_editor
            .as_ref()
            .and_then(|editor| editor.id)
            .is_some_and(|id| self.store.alarm(id).is_none())
        {
            self.alarm_editor = None;
        }
        if let Some(editor) = &self.group_editor
            && let Some(id) = editor.id
            && self.store.group(editor.kind, id).is_none()
        {
            self.group_editor = None;
        }
        if let Some(pick) = self.group_picker {
            let missing = match pick {
                GroupPick::Page(id) => self.store.note(id).is_none_or(|note| note.is_trashed()),
                GroupPick::Todo(id) => self.store.todo(id).is_none(),
                GroupPick::Alarm(id) => self.store.alarm(id).is_none(),
                GroupPick::NewTodo => false,
            };
            if missing {
                self.group_picker = None;
            }
        }
        self.touch();
    }

    // ----- clocks, theme, toasts -------------------------------------------

    pub fn now_ms(&self) -> i64 {
        self.fixture_now_ms.unwrap_or_else(current_unix_ms)
    }

    pub fn dark(&self, system_dark: bool) -> bool {
        resolve_dark(self.store.settings.theme, system_dark)
    }

    pub(crate) fn realtime(&self) -> bool {
        self.fixture_now_ms.is_none() && !rune::is_headless()
    }

    pub fn toast(&mut self, message: impl Into<String>) {
        let until = self.last_clock + TOAST_SECONDS;
        self.toast = Some((message.into(), until));
        self.toast_undo = false;
    }

    /// Shows a toast with an inline Undo button for the most recent undoable store change.
    pub fn toast_undo(&mut self, message: impl Into<String>) {
        self.toast(message);
        self.toast_undo = true;
    }

    pub fn touch(&mut self) {
        self.dirty = true;
        self.save_error = None;
    }

    // ----- undo/redo & history helpers ---------------------------------------

    pub(crate) fn begin_change(&mut self) -> Store {
        self.flush_undo_pending();
        self.store.clone()
    }

    pub(crate) fn commit_change(&mut self, label: &str, before: Store) {
        self.undo.record(label, &before, &self.store);
    }

    fn mark_text_undo(&mut self, before: Store, clock: f64) {
        match &mut self.undo_pending {
            Some(pending) => {
                pending.due_clock = clock + 0.8;
            }
            None => {
                self.undo_pending = Some(PendingUndo {
                    label: "edit".to_string(),
                    before,
                    due_clock: clock + 0.8,
                });
            }
        }
    }

    fn flush_undo_pending(&mut self) {
        if let Some(pending) = self.undo_pending.take() {
            self.undo
                .record(pending.label, &pending.before, &self.store);
        }
    }

    fn track_shared_undo(&mut self, clock: f64) {
        let key = self.selected_shared.clone();
        if key != self.shared_undo_key {
            self.shared_undo.clear();
            self.shared_redo.clear();
            self.shared_undo_pending = None;
            self.shared_last_draft = None;
            self.shared_undo_key = key.clone();
        }
        let Some(current) = self
            .shared
            .draft
            .as_ref()
            .map(|d| (d.title.text.clone(), d.body.text.clone()))
        else {
            self.shared_last_draft = None;
            self.shared_undo_pending = None;
            return;
        };
        if let Some(last) = &self.shared_last_draft {
            if last != &current {
                if self.shared_page_can_edit() {
                    if let Some((_, due)) = self.shared_undo_pending.as_mut() {
                        *due = clock + 0.8;
                    } else {
                        self.shared_undo_pending = Some((last.clone(), clock + 0.8));
                    }
                }
                self.shared_last_draft = Some(current);
            }
        } else {
            self.shared_last_draft = Some(current);
        }
        if let Some((_, due)) = &self.shared_undo_pending
            && clock >= *due
        {
            self.flush_shared_undo();
        }
    }

    fn flush_shared_undo(&mut self) {
        let Some((before, _)) = self.shared_undo_pending.take() else {
            return;
        };
        let Some(current) = self
            .shared
            .draft
            .as_ref()
            .map(|d| (d.title.text.clone(), d.body.text.clone()))
        else {
            return;
        };
        if before != current {
            self.shared_undo.push(before);
            if self.shared_undo.len() > 40 {
                self.shared_undo.remove(0);
            }
            self.shared_redo.clear();
        }
    }

    fn apply_shared_draft_text(&mut self, title: &str, body: &str) {
        if let Some(draft) = self.shared.draft.as_mut() {
            if draft.title.text != title {
                draft.title.replace_text(title.to_string());
            }
            if draft.body.text != body {
                draft.body.replace_text(body.to_string());
            }
            let end = draft.body.text.len();
            draft.body.set_selection(end, end);
        }
        self.shared_last_draft = Some((title.to_string(), body.to_string()));
    }

    /// Refreshes drafts and selection after undo/redo or a remote change replaced records.
    fn refresh_after_store_change(&mut self) {
        self.note_drafts
            .retain(|id, _| self.store.note(*id).is_some_and(|note| !note.is_trashed()));
        for note in self.store.notes.iter().filter(|n| !n.is_trashed()) {
            match self.note_drafts.get_mut(&note.id) {
                Some(draft) => {
                    if draft.title.text != note.title {
                        draft.title.replace_text(note.title.clone());
                    }
                    if draft.body.text != note.body {
                        draft.body.replace_text(note.body.clone());
                    }
                }
                None => {
                    self.note_drafts.insert(note.id, NoteDraft::from_note(note));
                }
            }
        }
        if self
            .selected_note
            .is_some_and(|id| self.store.note(id).is_none_or(|note| note.is_trashed()))
        {
            self.selected_note = self.store.notes_in_sidebar_order().first().map(|n| n.id);
            self.note_preview = true;
            self.history_open = false;
        }
        if self.trash_open && self.store.trashed_notes().is_empty() {
            self.trash_open = false;
        }
        if self
            .todo_edit
            .as_ref()
            .is_some_and(|(id, _)| self.store.todo(*id).is_none())
        {
            self.todo_edit = None;
        }
        if self
            .alarm_editor
            .as_ref()
            .and_then(|ed| ed.id)
            .is_some_and(|id| self.store.alarm(id).is_none())
        {
            self.alarm_editor = None;
        }
        if let Some(editor) = &self.group_editor
            && let Some(id) = editor.id
            && self.store.group(editor.kind, id).is_none()
        {
            self.group_editor = None;
        }
        if self.group_picker.is_some_and(|pick| match pick {
            GroupPick::Page(id) => self.store.note(id).is_none_or(|n| n.is_trashed()),
            GroupPick::Todo(id) => self.store.todo(id).is_none(),
            GroupPick::Alarm(id) => self.store.alarm(id).is_none(),
            GroupPick::NewTodo => false,
        }) {
            self.group_picker = None;
        }
    }

    pub fn undo_action(&mut self) {
        if self.selected_shared.is_some() {
            if !self.shared_page_can_edit() {
                self.toast("This page is view-only");
                return;
            }
            self.flush_shared_undo();
            let Some(before) = self.shared_undo.pop() else {
                self.toast("Nothing to undo");
                return;
            };
            if let Some(current) = self
                .shared
                .draft
                .as_ref()
                .map(|d| (d.title.text.clone(), d.body.text.clone()))
            {
                self.shared_redo.push(current);
            }
            self.apply_shared_draft_text(&before.0, &before.1);
            self.shared_undo_pending = None;
            self.toast("Undid edit");
            return;
        }
        self.flush_undo_pending();
        match self.undo.undo(&mut self.store) {
            Some(label) => {
                self.refresh_after_store_change();
                self.touch();
                self.nudge_sync();
                self.toast(format!("Undid {label}"));
            }
            None => self.toast("Nothing to undo"),
        }
    }

    pub fn redo_action(&mut self) {
        if self.selected_shared.is_some() {
            if !self.shared_page_can_edit() {
                self.toast("This page is view-only");
                return;
            }
            self.flush_shared_undo();
            let Some(after) = self.shared_redo.pop() else {
                self.toast("Nothing to redo");
                return;
            };
            if let Some(current) = self
                .shared
                .draft
                .as_ref()
                .map(|d| (d.title.text.clone(), d.body.text.clone()))
            {
                self.shared_undo.push(current);
            }
            self.apply_shared_draft_text(&after.0, &after.1);
            self.shared_undo_pending = None;
            self.toast("Redid edit");
            return;
        }
        self.flush_undo_pending();
        match self.undo.redo(&mut self.store) {
            Some(label) => {
                self.refresh_after_store_change();
                self.touch();
                self.nudge_sync();
                self.toast(format!("Redid {label}"));
            }
            None => self.toast("Nothing to redo"),
        }
    }

    /// Handles Ctrl/Cmd+Z, Ctrl/Cmd+Shift+Z and Ctrl+Y. Returns true when consumed.
    pub fn handle_history_key(&mut self, ev: &rune::KeyEvent, _tx: &mut Tx) -> bool {
        if ev.mods.alt {
            return false;
        }
        if ev.is_command('z') {
            if ev.mods.shift {
                self.redo_action();
            } else {
                self.undo_action();
            }
            return true;
        }
        if ev.is_command('y') && !ev.mods.shift {
            self.redo_action();
            return true;
        }
        false
    }

    pub(crate) fn record_history_note(
        &mut self,
        note: &Note,
        now_ms: i64,
        reason: &str,
        force: bool,
    ) {
        if note.is_trashed() {
            return;
        }
        let key = note.id.to_string();
        let title = note.title.clone();
        let body = note.body.clone();
        self.history
            .record(&key, &title, &body, now_ms, reason, force);
    }

    pub fn history_revisions(&self) -> Vec<PageRevision> {
        let Some(id) = self.selected_note else {
            return Vec::new();
        };
        self.history.revisions(&id.to_string())
    }

    pub fn restore_history_revision(&mut self, index: usize) {
        let Some(id) = self.selected_note else {
            return;
        };
        let Some(note) = self.store.note(id).cloned() else {
            return;
        };
        let Some(revision) = self.history_revisions().get(index).cloned() else {
            return;
        };
        let before = self.begin_change();
        let now = self.now_ms();
        self.record_history_note(&note, now, "restore", true);
        if let Some(current) = self.store.note_mut(id) {
            current.title = revision.title.clone();
            current.body = revision.body.clone();
            current.updated_ms = now;
        }
        if let Some(draft) = self.note_drafts.get_mut(&id) {
            draft.title.replace_text(revision.title.clone());
            draft.body.replace_text(revision.body.clone());
        }
        self.commit_change("restore version", before);
        self.touch();
        self.nudge_sync();
        self.history_open = false;
        if revision.reason == "trash" || revision.reason == "delete" {
            // Restoring a pre-delete revision also brings a trashed page back.
        }
        self.toast("Version restored");
    }

    pub fn open_history(&mut self) {
        if self.selected_note.is_some() || self.selected_shared.is_some() {
            self.history_open = true;
            self.history_selected = 0;
        }
    }

    pub fn select_history_revision(&mut self, index: usize) {
        self.history_selected = index;
    }

    pub fn close_history(&mut self) {
        self.history_open = false;
    }

    /// Writes the store immediately. Returns true on success.
    pub fn save_now(&mut self) -> bool {
        let Some(storage) = &self.storage else {
            self.dirty = false;
            return true;
        };
        match storage.save(&self.store) {
            Ok(()) => {
                self.dirty = false;
                self.save_due = None;
                self.save_error = None;
                self.last_saved_ms = Some(self.now_ms());
                self.saved_flash = Some(self.last_clock);
                true
            }
            Err(err) => {
                self.save_error = Some(err);
                self.dirty = true;
                false
            }
        }
    }

    // ----- poll: drafts, autosave, alarms, clock ticks ----------------------

    pub fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        self.last_clock = clock;
        let now = self.fixture_now_ms.unwrap_or_else(|| tx.unix_ms());
        let mut changed = false;

        if let Some(pending) = &self.undo_pending
            && clock >= pending.due_clock
        {
            self.flush_undo_pending();
        }
        if self.sync_drafts(now, clock) {
            self.touch();
        }
        if self.sync_todo_edit() {
            self.touch();
        }
        let stale_arrange = match self.sidebar_arrange {
            Some(ArrangeItem::Page(id)) => self.store.note(id).is_none(),
            Some(ArrangeItem::Group(id)) => self.store.page_group(id).is_none(),
            None => false,
        };
        if stale_arrange {
            self.sidebar_arrange = None;
            changed = true;
        }
        if self.poll_updates() {
            changed = true;
        }
        if self.poll_realtime(clock, now) {
            changed = true;
        }
        if self.poll_sync(clock, now, tx) {
            changed = true;
        }
        if self.poll_shared(clock, now, tx) {
            changed = true;
        }
        self.track_shared_undo(clock);
        if self.poll_todo_reminders(now, tx) {
            changed = true;
        }
        if self.poll_calendar_reminders(now, tx) {
            changed = true;
        }
        if self.poll_attachments() {
            changed = true;
        }
        if self.poll_social(clock, now, tx) {
            changed = true;
        }
        let tray_commands: Vec<TrayCommand> = self
            .tray_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for command in tray_commands {
            if self.handle_tray_command(command) {
                changed = true;
            }
        }
        if self.pending_quick_capture {
            self.pending_quick_capture = false;
            self.open_quick_capture(tx);
            changed = true;
        }
        for click in tray::drain_clicks() {
            if self.handle_notification_click(&click) {
                changed = true;
            }
        }

        let minute = now.div_euclid(60_000);
        if minute != self.last_minute {
            self.last_minute = minute;
            changed = true;
        }
        if let Some((_, until)) = &self.toast
            && clock > *until
        {
            self.toast = None;
            self.toast_undo = false;
            changed = true;
        }
        if let Some(since) = self.saved_flash
            && clock - since > 2.0
        {
            self.saved_flash = None;
            changed = true;
        }

        // Debounced autosave with a logical-clock wake so typing never waits for the next event.
        if self.dirty && self.storage.is_some() {
            let due = *self.save_due.get_or_insert(clock + AUTOSAVE_DELAY);
            if clock >= due {
                self.save_now();
                changed = true;
            } else if self.realtime() {
                let wait = Duration::from_secs_f64((due - clock).max(0.01));
                tx.wake_after_key(WAKE_AUTOSAVE, wait);
            }
        }

        // Real sessions re-check GitHub for releases every six hours (the first check starts in
        // setup). The keyed logical-clock wake keeps this scheduled without keeping the app awake.
        if self.realtime() {
            let due = *self
                .next_update_check
                .get_or_insert(clock + UPDATE_CHECK_INTERVAL);
            if clock >= due {
                self.next_update_check = Some(clock + UPDATE_CHECK_INTERVAL);
                self.start_update_check();
            }
            if let Some(due) = self.next_update_check {
                tx.wake_at_key(WAKE_UPDATE, due);
            }
        }

        // Ringing: keep the sound loop fed and schedule the next pump while a ring is active.
        if let Some(ring) = &self.ring {
            let alive = if let Some(shared) = &ring.shared {
                self.shared_alarm(shared.key.owner_user_id, &shared.key.alarm_id)
                    .is_some_and(|alarm| alarm.enabled)
            } else {
                self.store.alarm(ring.alarm_id).is_some()
            };
            if !alive {
                self.ring = None;
                self.engine.stop();
                tray::close_alarm_notification();
                changed = true;
            } else {
                self.engine
                    .pump(self.store.settings.volume, self.store.settings.muted);
                if self.realtime() {
                    tx.wake_after_key(WAKE_RING_PUMP, Duration::from_millis(120));
                }
                self.sync_tray();
                return changed;
            }
        }

        // Not ringing: look for due alarms according to each alarm's handled mark.
        let tz = Local;
        // The soonest active ring (scheduled or snoozed) drives the live countdown: under an
        // hour its text includes seconds, so rebuild and wake once per wall-clock second. Longer
        // waits show minutes/hours and only need a wake at each minute boundary.
        let local_soonest = alarm::soonest_ring(&self.store.alarms, now, &tz);
        let shared_soonest = self.shared_soonest_ring(now, &tz);
        let soonest = match (local_soonest, shared_soonest) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let ticking = soonest.is_some_and(|at| at.saturating_sub(now) < 3_600_000);
        let second = now.div_euclid(1000);
        if second != self.last_second {
            self.last_second = second;
            if ticking {
                tx.animated();
                changed = true;
            }
        }
        let local_due = alarm::due_alarms(
            &self.store.alarms,
            &self.handled,
            self.session_start_ms,
            now,
            &tz,
        );
        let shared_due = self.shared_due_alarms(now, &tz);
        let local_candidate = local_due.first().map(|alarm| {
            let baseline = self
                .handled
                .get(&alarm.id)
                .copied()
                .unwrap_or(self.session_start_ms);
            let at = if let Some(snooze) = alarm.snooze_until_ms {
                snooze
            } else {
                alarm::occurrence_after(alarm, baseline, &tz).unwrap_or(i64::MAX)
            };
            ((*alarm).clone(), at)
        });
        let shared_candidate = shared_due
            .first()
            .map(|(key, alarm, at)| (key.clone(), alarm.clone(), *at, alarm.to_alarm().priority));
        let pick_shared = match (&local_candidate, &shared_candidate) {
            (None, Some(_)) => true,
            (Some((local, local_at)), Some((_, _, shared_at, shared_priority))) => {
                shared_priority.cmp(&local.priority) == std::cmp::Ordering::Greater
                    || (shared_priority == &local.priority && shared_at < local_at)
            }
            _ => false,
        };
        let ringing = if pick_shared {
            shared_candidate.clone().map(|(key, alarm, _, _)| {
                let model = alarm.to_alarm();
                let shared = RingShared {
                    key,
                    owner_name: alarm.owner_label(),
                    label: alarm.display_label(),
                    time_text: format_time_hm(alarm.hour, alarm.minute),
                    repeat_label: model.repeat_label(),
                };
                let priority = model.priority;
                let label = shared.label.clone();
                let ring = Ring {
                    alarm_id: 0,
                    priority,
                    since_ms: now,
                    shared: Some(shared),
                };
                (ring, label, priority, Some(alarm.owner_label()))
            })
        } else {
            local_candidate.map(|(alarm, _)| {
                let label = if alarm.label.trim().is_empty() {
                    "Alarm".to_string()
                } else {
                    alarm.label.clone()
                };
                let priority = alarm.priority;
                let ring = Ring {
                    alarm_id: alarm.id,
                    priority,
                    since_ms: now,
                    shared: None,
                };
                (ring, label, priority, None)
            })
        };
        if let Some((ring, label, priority, shared_owner)) = ringing {
            self.ring = Some(ring);
            // An alarm should never go unseen: bring the window (and its ringing overlay) back
            // from the tray / taskbar, and send a best-effort desktop notification in real runs.
            self.open_window(None);
            if self.realtime() {
                let (hour, minute) = self.current_hour_minute(now);
                let title = format!("Sol alarm · {}", format_time_hm(hour, minute));
                let body = match shared_owner {
                    Some(owner) => format!(
                        "{label} — {} priority · shared by {owner}",
                        priority.label()
                    ),
                    None => format!("{label} — {} priority", priority.label()),
                };
                tray::show_alarm_notification(&title, &body);
            }
            self.settings_open = false;
            self.account_open = false;
            self.alarm_editor = None;
            self.todo_edit = None;
            self.engine.start_ring(
                priority,
                self.store.settings.volume,
                self.store.settings.muted,
                self.silent_audio_or_headless(),
            );
            if self.realtime() {
                tx.wake_after_key(WAKE_RING_PUMP, Duration::from_millis(120));
            }
            tx.announce(format!("Alarm ringing: {label}"), LiveRegion::Assertive);
            self.sync_tray();
            return true;
        }

        if self.realtime() {
            match soonest {
                Some(at) => {
                    tx.wake_at_unix_key(WAKE_ALARM, at.max(now + 1));
                    if ticking {
                        // A countdown with seconds is on screen: tick on the next second boundary.
                        let next_second = (now.div_euclid(1000) + 1) * 1000;
                        tx.wake_at_unix_key(WAKE_CLOCK, next_second);
                    } else {
                        let next_minute = (now.div_euclid(60_000) + 1) * 60_000;
                        tx.wake_at_unix_key(WAKE_CLOCK, next_minute);
                    }
                }
                None => {
                    tx.cancel_wake(WAKE_ALARM);
                    // No countdown on screen: waking at the next minute keeps the header clock live.
                    let next_minute = (now.div_euclid(60_000) + 1) * 60_000;
                    tx.wake_at_unix_key(WAKE_CLOCK, next_minute);
                }
            }
        }
        self.sync_tray();
        changed
    }

    fn silent_audio_or_headless(&self) -> bool {
        self.silent_audio || rune::is_headless()
    }

    /// Copies draft edits into the store. Returns true when anything changed.
    fn sync_drafts(&mut self, now: i64, clock: f64) -> bool {
        let mut changed = false;
        let any_diff = self.note_drafts.iter().any(|(id, draft)| {
            self.store
                .note(*id)
                .is_some_and(|n| n.title != draft.title.text || n.body != draft.body.text)
        });
        let undo_before = if any_diff {
            Some(self.store.clone())
        } else {
            None
        };
        let ids: Vec<u64> = self.note_drafts.keys().copied().collect();
        for id in ids {
            let Some(note) = self.store.note_mut(id) else {
                self.note_drafts.remove(&id);
                continue;
            };
            let Some(draft) = self.note_drafts.get(&id) else {
                continue;
            };
            let title_changed = draft.title.text != note.title;
            let body_changed = draft.body.text != note.body;
            if title_changed || body_changed {
                if title_changed {
                    note.title = draft.title.text.clone();
                }
                if body_changed {
                    note.body = draft.body.text.clone();
                }
                note.updated_ms = now;
                changed = true;
            }
        }
        if changed {
            if let Some(before) = undo_before.as_ref() {
                if let Some(pending) = self.undo_pending.as_mut() {
                    pending.due_clock = clock + 0.8;
                } else {
                    self.mark_text_undo(before.clone(), clock);
                }
            }
            // Capture the pre-change text as an automatic history revision (throttled per page).
            let now_ms = now;
            let snapshots: Vec<(u64, String, String)> = self
                .note_drafts
                .keys()
                .filter_map(|id| {
                    let id = *id;
                    let note = self.store.note(id)?;
                    if note.is_trashed() {
                        return None;
                    }
                    let after = self.store.note(id)?.clone();
                    let before = undo_before.as_ref()?.note(id)?.clone();
                    if before.title != after.title || before.body != after.body {
                        Some((id, before.title, before.body))
                    } else {
                        None
                    }
                })
                .collect();
            for (id, title, body) in snapshots {
                let key = id.to_string();
                self.history
                    .record(&key, &title, &body, now_ms, "auto", false);
            }
        }
        changed
    }

    fn sync_todo_edit(&mut self) -> bool {
        let Some((id, edit)) = &self.todo_edit else {
            return false;
        };
        let title = edit.text.trim();
        if title.is_empty() {
            return false;
        }
        let Some(todo) = self.store.todo_mut(*id) else {
            return false;
        };
        if todo.title != title {
            todo.title = title.to_string();
            return true;
        }
        false
    }

    // ----- navigation --------------------------------------------------------

    pub fn set_section(&mut self, section: Section) {
        if self.section != section {
            self.section = section;
            self.sidebar_arrange = None;
            self.sidebar_dragging = None;
            self.sidebar_drop = None;
            self.shared.people_open = false;
            self.format_shortcuts_open = false;
            self.note_menu_open = false;
            self.social.comments_open = false;
            self.social.notifications_open = false;
            self.todo_edit = None;
            self.todo_schedule = None;
            self.alarm_editor = None;
            self.group_editor = None;
            self.group_picker = None;
            self.calendar.editor = None;
            self.calendar.date_picker = None;
            self.calendar.day_date = None;
            self.find = None;
            if section != Section::Calendar {
                self.calendar.shared_view = None;
            }
        }
    }

    /// `Ctrl/Cmd+N`: create whatever the active section creates.
    pub fn new_in_section(&mut self, tx: &mut Tx) {
        match self.section {
            Section::Notes => self.new_note(tx),
            Section::Todos => tx.focus("todo-input", false),
            Section::Calendar => self.open_new_event(tx),
            Section::Alarms => self.open_new_alarm(),
            Section::Releases => {}
        }
    }

    // ----- notes -------------------------------------------------------------

    pub fn active_note_count(&self) -> usize {
        self.store.notes.iter().filter(|n| !n.is_trashed()).count()
    }

    pub fn visible_notes(&self) -> Vec<&Note> {
        let needle = self.note_search.text.trim().to_lowercase();
        self.store
            .notes_in_sidebar_order()
            .into_iter()
            .filter(|n| {
                if needle.is_empty() {
                    return true;
                }
                n.title.to_lowercase().contains(&needle) || n.body.to_lowercase().contains(&needle)
            })
            .collect()
    }

    pub fn note_draft(&self, id: u64) -> Option<&NoteDraft> {
        self.note_drafts.get(&id)
    }

    fn ensure_draft(&mut self, id: u64) {
        if self.note_drafts.contains_key(&id) {
            return;
        }
        if let Some(note) = self.store.note(id) {
            self.note_drafts.insert(id, NoteDraft::from_note(note));
        }
    }

    pub fn select_note(&mut self, id: u64, tx: &mut Tx) {
        if self.store.note(id).is_none() {
            return;
        }
        self.ensure_draft(id);
        self.leave_shared_page();
        self.sidebar_arrange = None;
        self.shared.people_open = false;
        self.format_shortcuts_open = false;
        self.selected_note = Some(id);
        self.section = Section::Notes;
        self.trash_open = false;
        self.history_open = false;
        self.note_menu_open = false;
        // Existing pages open in the formatted Preview; Edit is one click (or Ctrl+Shift+P) away.
        self.note_preview = true;
        self.find = None;
        self.alarm_editor = None;
        self.todo_edit = None;
        self.group_editor = None;
        self.group_picker = None;
        tx.instant();
    }

    pub fn new_note(&mut self, tx: &mut Tx) {
        let before = self.begin_change();
        let now = self.now_ms();
        let id = self.store.add_note(now, "", "");
        self.note_drafts.insert(
            id,
            NoteDraft::from_note(self.store.note(id).expect("new note")),
        );
        self.leave_shared_page();
        self.sidebar_arrange = None;
        self.selected_note = Some(id);
        self.section = Section::Notes;
        self.note_preview = false;
        self.format_shortcuts_open = false;
        self.note_search.replace_text("");
        self.todo_edit = None;
        self.alarm_editor = None;
        self.group_editor = None;
        self.group_picker = None;
        self.trash_open = false;
        self.commit_change("create page", before);
        self.touch();
        tx.focus("note-title", false);
        tx.announce("New page created", LiveRegion::Polite);
    }

    // ----- groups (pages, to-dos, alarms) ------------------------------------

    /// Creates an empty page already inside an existing page group, selects it and focuses its title.
    pub fn new_note_in_group(&mut self, group_id: u64, tx: &mut Tx) {
        let Some(group_name) = self.store.page_group(group_id).map(|g| g.name.clone()) else {
            return;
        };
        let before = self.begin_change();
        let now = self.now_ms();
        let id = self.store.add_note(now, "", "");
        self.store.move_note_to_group(id, Some(group_id));
        self.store.set_page_group_collapsed(group_id, false);
        self.note_drafts.insert(
            id,
            NoteDraft::from_note(self.store.note(id).expect("new note")),
        );
        self.leave_shared_page();
        self.sidebar_arrange = None;
        self.selected_note = Some(id);
        self.section = Section::Notes;
        self.note_preview = false;
        self.format_shortcuts_open = false;
        self.note_search.replace_text("");
        self.todo_edit = None;
        self.alarm_editor = None;
        self.group_editor = None;
        self.group_picker = None;
        self.trash_open = false;
        self.commit_change("create page", before);
        self.touch();
        tx.focus("note-title", false);
        tx.announce(
            format!("New page created in {group_name}"),
            LiveRegion::Polite,
        );
    }

    /// Moves a page up (-1) or down (+1) within its group's visible order.
    pub fn move_note(&mut self, id: u64, delta: i32) {
        let before = self.begin_change();
        if self.store.move_note_in_group(id, delta) {
            self.commit_change("move page", before);
            self.touch();
        }
    }

    /// Moves a page group up (-1) or down (+1) among page groups.
    pub fn move_group(&mut self, id: u64, delta: i32) {
        self.move_group_of(GroupKind::Pages, id, delta);
    }

    pub fn move_group_of(&mut self, kind: GroupKind, id: u64, delta: i32) {
        let before = self.begin_change();
        if self.store.move_group(kind, id, delta) {
            self.commit_change("move group", before);
            self.touch();
        }
    }

    /// Double-clicking a page row turns on its inline up/down/done reorder controls.
    pub fn begin_page_arrange(&mut self, id: u64) {
        if self.store.note(id).is_some() {
            self.sidebar_arrange = Some(ArrangeItem::Page(id));
        }
    }

    /// Double-clicking a group row turns on its inline up/down/done reorder controls.
    pub fn begin_group_arrange(&mut self, id: u64) {
        if self.store.page_group(id).is_some() {
            self.sidebar_arrange = Some(ArrangeItem::Group(id));
        }
    }

    pub fn end_arrange(&mut self) {
        self.sidebar_arrange = None;
    }

    pub fn arrange_is_page(&self, id: u64) -> bool {
        self.sidebar_arrange == Some(ArrangeItem::Page(id))
    }

    pub fn arrange_is_group(&self, id: u64) -> bool {
        self.sidebar_arrange == Some(ArrangeItem::Group(id))
    }

    /// Moves whichever sidebar row is in rearrange mode (arrow keys use this too).
    pub fn move_arranged(&mut self, delta: i32) {
        match self.sidebar_arrange {
            Some(ArrangeItem::Page(id)) => self.move_note(id, delta),
            Some(ArrangeItem::Group(id)) => self.move_group(id, delta),
            None => {}
        }
    }

    /// Starts an in-sidebar drag (called by Rune's payload drag start handler).
    pub fn begin_sidebar_drag(&mut self, drag: SidebarDrag) {
        self.sidebar_dragging = Some(drag);
        self.sidebar_drop = None;
    }

    /// Ends a sidebar drag, clearing both the source and any drop indicator.
    pub fn finish_sidebar_drag(&mut self) {
        self.sidebar_dragging = None;
        self.sidebar_drop = None;
    }

    /// Updates the highlighted drop target while a sidebar drag hovers a row.
    pub fn hover_sidebar_drop(&mut self, drag: SidebarDrag, target: SidebarDrag, after: bool) {
        let next = SidebarDrop {
            drag,
            target,
            after,
        };
        if self.sidebar_drop != Some(next) {
            self.sidebar_drop = Some(next);
        }
    }

    /// Clears the drop indicator only when it belongs to `target` (so entering the next row
    /// before the previous row's Leave event doesn't wipe out the new highlight).
    pub fn clear_sidebar_drop(&mut self, target: SidebarDrag) {
        if self.sidebar_drop.is_some_and(|drop| drop.target == target) {
            self.sidebar_drop = None;
        }
    }

    /// Commits a drag-and-drop reorder or cross-group page move.
    pub fn drop_sidebar_item(&mut self, drag: SidebarDrag, target: SidebarDrag, after: bool) {
        self.finish_sidebar_drag();
        let before = self.begin_change();
        let mut changed = false;
        match (drag, target) {
            (SidebarDrag::Page(note), SidebarDrag::Page(target_note)) => {
                if self.store.reorder_note_relative(note, target_note, after) {
                    changed = true;
                }
            }
            (SidebarDrag::Page(note), SidebarDrag::Group(group)) => {
                if self.store.move_note_to_group_end(note, Some(group)) {
                    self.store.set_page_group_collapsed(group, false);
                    changed = true;
                }
            }
            (SidebarDrag::Group(group), SidebarDrag::Group(target_group))
                if self
                    .store
                    .reorder_page_group_relative(group, target_group, after) =>
            {
                changed = true;
            }
            _ => {}
        }
        if changed {
            self.commit_change("rearrange sidebar", before);
            self.touch();
        }
    }

    /// Toggles a page group between expanded and collapsed in the sidebar (persisted).
    pub fn toggle_group(&mut self, id: u64) {
        self.toggle_group_of(GroupKind::Pages, id);
    }

    pub fn toggle_group_of(&mut self, kind: GroupKind, id: u64) {
        let Some(collapsed) = self.store.group(kind, id).map(|g| g.collapsed) else {
            return;
        };
        if self.store.set_group_collapsed(kind, id, !collapsed) {
            self.touch();
        }
    }

    /// Opens the New group dialog for pages (kept for the sidebar's New group button).
    pub fn open_new_group(&mut self, assign_note: Option<u64>, tx: &mut Tx) {
        self.open_new_group_of(GroupKind::Pages, assign_note.map(GroupPick::Page), tx);
    }

    /// Opens the New group dialog for any kind; an optional picker target is assigned on save.
    pub fn open_new_group_of(&mut self, kind: GroupKind, assign: Option<GroupPick>, tx: &mut Tx) {
        self.group_picker = None;
        self.group_editor = Some(GroupEditor {
            kind,
            id: None,
            name: TextEdit::default(),
            assign,
            error: None,
        });
        tx.focus("group-name", false);
    }

    pub fn open_rename_group(&mut self, id: u64, tx: &mut Tx) {
        self.open_rename_group_of(GroupKind::Pages, id, tx);
    }

    pub fn open_rename_group_of(&mut self, kind: GroupKind, id: u64, tx: &mut Tx) {
        let Some(name) = self.store.group(kind, id).map(|g| g.name.clone()) else {
            return;
        };
        self.group_picker = None;
        self.group_editor = Some(GroupEditor {
            kind,
            id: Some(id),
            name: TextEdit::new(name),
            assign: None,
            error: None,
        });
        tx.focus("group-name", false);
    }

    pub fn close_group_editor(&mut self) {
        self.group_editor = None;
    }

    /// Saves the group dialog. Rejects empty names with an inline error; otherwise creates or
    /// renames the group, applies any picker target, and closes.
    pub fn save_group_editor(&mut self) -> bool {
        let Some(editor) = self.group_editor.as_ref() else {
            return false;
        };
        let name = editor.name.text.trim().to_string();
        if name.is_empty() {
            if let Some(editor) = self.group_editor.as_mut() {
                editor.error = Some("Give the group a name.".into());
            }
            return false;
        }
        let editing_id = editor.id;
        let assign = editor.assign;
        let kind = editor.kind;
        let before = self.begin_change();
        match editing_id {
            Some(id) => {
                if self.store.rename_group(kind, id, &name) {
                    self.touch();
                    self.toast(format!("Group renamed to '{name}'"));
                }
            }
            None => {
                let id = self.store.add_group(kind, self.now_ms(), name.clone());
                match assign {
                    Some(GroupPick::Page(note_id)) => {
                        self.store.move_note_to_group(note_id, Some(id));
                    }
                    Some(GroupPick::Todo(todo_id)) => {
                        self.store.move_todo_to_group(todo_id, Some(id));
                    }
                    Some(GroupPick::Alarm(alarm_id)) => {
                        self.store.move_alarm_to_group(alarm_id, Some(id));
                        self.store.set_group_collapsed(kind, id, false);
                    }
                    Some(GroupPick::NewTodo) => {
                        self.todo_new_group = Some(id);
                    }
                    None => {}
                }
                self.touch();
                self.toast(format!("Group '{name}' created"));
            }
        }
        self.commit_change(
            if editing_id.is_some() {
                "rename group"
            } else {
                "create group"
            },
            before,
        );
        self.group_editor = None;
        self.group_picker = None;
        true
    }

    pub fn delete_group(&mut self, id: u64) {
        self.delete_group_of(GroupKind::Pages, id);
    }

    pub fn delete_group_of(&mut self, kind: GroupKind, id: u64) {
        let Some(name) = self.store.group(kind, id).map(|g| g.name.clone()) else {
            return;
        };
        let before = self.begin_change();
        if self.store.delete_group(kind, id) {
            if kind == GroupKind::Pages && self.sidebar_arrange == Some(ArrangeItem::Group(id)) {
                self.sidebar_arrange = None;
            }
            if self
                .group_editor
                .as_ref()
                .is_some_and(|e| e.kind == kind && e.id == Some(id))
            {
                self.group_editor = None;
            }
            match kind {
                GroupKind::Pages => {}
                GroupKind::Todos => {
                    if self.todo_new_group == Some(id) {
                        self.todo_new_group = None;
                    }
                }
                GroupKind::Alarms => {
                    if let Some(ed) = self.alarm_editor.as_mut()
                        && ed.group_id == Some(id)
                    {
                        ed.group_id = None;
                    }
                }
            }
            self.commit_change("delete group", before);
            self.touch();
            self.nudge_sync();
            self.toast_undo(format!("Group '{name}' deleted · {} kept", kind.plural()));
        }
    }

    /// Opens the "Move page to group" dialog for the selected note.
    pub fn open_group_picker(&mut self, tx: &mut Tx) {
        let Some(note_id) = self.selected_note else {
            return;
        };
        self.open_group_picker_for(GroupPick::Page(note_id), tx);
    }

    /// Opens the group picker for any target (page, to-do, alarm, or the next-new-to-do target).
    pub fn open_group_picker_for(&mut self, target: GroupPick, tx: &mut Tx) {
        self.group_editor = None;
        self.group_picker = Some(target);
        let _ = tx;
    }

    pub fn close_group_picker(&mut self) {
        self.group_picker = None;
    }

    /// Applies the open picker's choice (None = ungrouped) to its target.
    pub fn pick_group(&mut self, group: Option<u64>, tx: &mut Tx) {
        let Some(target) = self.group_picker.take() else {
            return;
        };
        let kind = target.kind();
        let group = group.filter(|id| self.store.group(kind, *id).is_some());
        let before = self.begin_change();
        let mut store_changed = false;
        match target {
            GroupPick::Page(note_id) => {
                if self.store.move_note_to_group(note_id, group) {
                    store_changed = true;
                    self.touch();
                    let message = match group.and_then(|id| self.store.page_group(id)) {
                        Some(group) => format!("Moved to '{}'", group.name),
                        None => "Moved out of group".to_string(),
                    };
                    self.toast(message);
                }
            }
            GroupPick::Todo(todo_id) => {
                if self.store.move_todo_to_group(todo_id, group) {
                    store_changed = true;
                    if let Some(gid) = group {
                        self.store.set_group_collapsed(GroupKind::Todos, gid, false);
                    }
                    self.touch();
                    let message = match group.and_then(|id| self.store.group(GroupKind::Todos, id))
                    {
                        Some(group) => format!("To-do moved to '{}'", group.name),
                        None => "To-do moved out of group".to_string(),
                    };
                    self.toast(message);
                }
            }
            GroupPick::Alarm(alarm_id) => {
                if self.store.move_alarm_to_group(alarm_id, group) {
                    store_changed = true;
                    if let Some(gid) = group {
                        self.store
                            .set_group_collapsed(GroupKind::Alarms, gid, false);
                    }
                    self.touch();
                    let message = match group.and_then(|id| self.store.group(GroupKind::Alarms, id))
                    {
                        Some(group) => format!("Alarm moved to '{}'", group.name),
                        None => "Alarm moved out of group".to_string(),
                    };
                    self.toast(message);
                }
            }
            GroupPick::NewTodo => {
                self.todo_new_group = group;
                if let Some(gid) = group
                    && self.store.set_group_collapsed(GroupKind::Todos, gid, false)
                {
                    store_changed = true;
                }
                tx.focus("todo-input", false);
                let message = match group.and_then(|id| self.store.group(GroupKind::Todos, id)) {
                    Some(group) => format!("New to-dos go to '{}'", group.name),
                    None => "New to-dos stay ungrouped".to_string(),
                };
                self.toast(message);
            }
        }
        if store_changed {
            self.commit_change("move to group", before);
        }
    }

    /// Opens the New group dialog from the picker so the picked item moves into the new group.
    pub fn new_group_from_picker(&mut self, tx: &mut Tx) {
        let Some(target) = self.group_picker.take() else {
            return;
        };
        self.open_new_group_of(target.kind(), Some(target), tx);
    }

    /// Moves a page to Trash (recoverable for 30 days), with Undo support.
    pub fn delete_note(&mut self, id: u64) {
        let Some(note) = self.store.note(id).cloned() else {
            return;
        };
        if note.is_trashed() {
            return;
        }
        let before = self.begin_change();
        let now = self.now_ms();
        let title = if note.title.trim().is_empty() {
            "Untitled".to_string()
        } else {
            note.title.clone()
        };
        self.record_history_note(&note, now, "trash", true);
        let by = self.sync.data.session.as_ref().map(|s| s.user.name.clone());
        self.store.trash_note(id, now, by.as_deref());
        self.note_drafts.remove(&id);
        if self.sidebar_arrange == Some(ArrangeItem::Page(id)) {
            self.sidebar_arrange = None;
        }
        if self.selected_note == Some(id) {
            self.selected_note = self.store.notes_in_sidebar_order().first().map(|n| n.id);
            self.note_preview = true;
            self.history_open = false;
        }
        self.commit_change("move to trash", before);
        self.touch();
        self.nudge_sync();
        self.toast(format!("Moved \"{title}\" to Trash"));
    }

    pub fn open_trash(&mut self) {
        self.section = Section::Notes;
        self.trash_open = true;
        self.history_open = false;
        self.trash_confirm = None;
        self.find = None;
        self.leave_shared_page();
        self.sidebar_arrange = None;
        self.note_search.replace_text("");
    }

    pub fn close_trash(&mut self) {
        self.trash_open = false;
    }

    pub fn restore_note(&mut self, id: u64) {
        let Some(note) = self.store.note(id).cloned() else {
            return;
        };
        if !note.is_trashed() {
            return;
        }
        let before = self.begin_change();
        let now = self.now_ms();
        if self.store.restore_note(id, now) {
            self.ensure_draft(id);
            self.commit_change("restore from trash", before);
            self.touch();
            self.nudge_sync();
            let title = if note.title.trim().is_empty() {
                "Untitled".to_string()
            } else {
                note.title.clone()
            };
            if self.trash_open && self.store.trashed_notes().is_empty() {
                self.trash_open = false;
                self.selected_note = Some(id);
            }
            self.toast(format!("Restored \"{title}\""));
        }
    }

    pub fn ask_delete_forever(&mut self, id: u64) {
        if self.store.note(id).is_some_and(|note| note.is_trashed()) {
            self.trash_confirm = Some(TrashConfirm::Note(id));
        }
    }

    pub fn ask_empty_trash(&mut self) {
        if self.store.trashed_count() > 0 {
            self.trash_confirm = Some(TrashConfirm::Empty);
        }
    }

    pub fn cancel_trash_confirm(&mut self) {
        self.trash_confirm = None;
    }

    pub fn confirm_trash_action(&mut self) {
        let Some(confirm) = self.trash_confirm.take() else {
            return;
        };
        let before = self.begin_change();
        let now = self.now_ms();
        match confirm {
            TrashConfirm::Note(id) => {
                let title = self
                    .store
                    .note(id)
                    .map(|n| {
                        if n.title.trim().is_empty() {
                            "Untitled".to_string()
                        } else {
                            n.title.clone()
                        }
                    })
                    .unwrap_or_else(|| "Untitled".to_string());
                if self.store.delete_note(id).is_some() {
                    self.note_drafts.remove(&id);
                    self.commit_change("delete forever", before);
                    self.touch();
                    self.nudge_sync();
                    if self.trash_open && self.store.trashed_notes().is_empty() {
                        self.trash_open = false;
                    }
                    self.toast(format!("Deleted \"{title}\" forever"));
                }
            }
            TrashConfirm::Empty => {
                let count = self.store.trashed_count();
                let removed_ids: Vec<u64> = self
                    .store
                    .notes
                    .iter()
                    .filter(|n| n.is_trashed())
                    .map(|n| n.id)
                    .collect();
                self.store.empty_trash();
                for id in removed_ids {
                    self.note_drafts.remove(&id);
                }
                self.commit_change("empty trash", before);
                self.touch();
                self.nudge_sync();
                self.trash_open = false;
                let _ = now;
                self.toast(format!(
                    "Deleted {count} {} forever",
                    if count == 1 { "page" } else { "pages" }
                ));
            }
        }
    }

    pub fn toggle_pin(&mut self, id: u64) {
        let before = self.begin_change();
        let Some(note) = self.store.note_mut(id) else {
            return;
        };
        note.pinned = !note.pinned;
        let pinned = note.pinned;
        self.commit_change(if pinned { "pin page" } else { "unpin page" }, before);
        self.touch();
        self.toast(if pinned {
            "Page pinned"
        } else {
            "Page unpinned"
        });
    }

    pub fn toggle_preview(&mut self) {
        self.note_preview = !self.note_preview;
    }

    /// Switches between the formatted Preview and the Edit view. Entering Edit focuses the
    /// body so typing and formatting shortcuts work right away.
    pub fn set_note_preview(&mut self, preview: bool, tx: &mut Tx) {
        if !preview && self.selected_shared.is_some() && !self.shared_page_can_edit() {
            self.note_preview = true;
            self.format_shortcuts_open = false;
            self.toast("This page is view-only");
            return;
        }
        self.note_preview = preview;
        self.format_shortcuts_open = false;
        if !preview
            && self.section == Section::Notes
            && (self.selected_note.is_some() || self.selected_shared.is_some())
        {
            tx.focus("note-body", false);
            if self.find.is_some() {
                self.select_find_current();
            }
        }
    }

    // ----- in-page find ------------------------------------------------------

    /// Body text of the page currently open in Notes (local draft or shared draft).
    pub fn active_note_body(&self) -> Option<&str> {
        if self.selected_shared.is_some() {
            return self.shared.draft.as_ref().map(|d| d.body.text.as_str());
        }
        let id = self.selected_note?;
        self.store.note(id).filter(|note| !note.is_trashed())?;
        self.note_drafts.get(&id).map(|d| d.body.text.as_str())
    }

    fn active_note_body_mut(&mut self) -> Option<&mut TextEdit> {
        if self.selected_shared.is_some() {
            return self.shared.draft.as_mut().map(|d| &mut d.body);
        }
        let id = self.selected_note?;
        if self.store.note(id).is_none_or(|note| note.is_trashed()) {
            return None;
        }
        self.note_drafts.get_mut(&id).map(|d| &mut d.body)
    }

    pub fn find_matches(&self) -> Vec<(usize, usize)> {
        let Some(find) = self.find.as_ref() else {
            return Vec::new();
        };
        let Some(body) = self.active_note_body() else {
            return Vec::new();
        };
        crate::find::find_matches(body, &find.query.text)
    }

    /// 1-based active match and total count for the find bar.
    pub fn find_summary(&self) -> (usize, usize) {
        let total = self.find_matches().len();
        let current = self
            .find
            .as_ref()
            .map(|find| {
                if total == 0 {
                    0
                } else {
                    find.current.min(total - 1) + 1
                }
            })
            .unwrap_or(0);
        (current, total)
    }

    pub fn open_find(&mut self, tx: &mut Tx) {
        if self.section != Section::Notes
            || self.trash_open
            || (self.selected_note.is_none() && self.selected_shared.is_none())
        {
            return;
        }
        if self.find.is_none() {
            self.find = Some(crate::find::NoteFind::new());
        }
        self.select_find_current();
        tx.focus("note-find-input", true);
    }

    pub fn close_find(&mut self, tx: &mut Tx) {
        self.find = None;
        if let Some(body) = self.active_note_body_mut() {
            let (_, end) = body.range();
            body.set_selection(end, end);
        }
        if self.section == Section::Notes
            && !self.trash_open
            && (self.selected_note.is_some() || self.selected_shared.is_some())
        {
            let editable = self.selected_shared.is_none() || self.shared_page_can_edit();
            let target = if self.note_preview || !editable {
                "note-title"
            } else {
                "note-body"
            };
            tx.focus(target, false);
        }
    }

    pub fn find_query_changed(&mut self) {
        if let Some(find) = self.find.as_mut() {
            find.current = 0;
        }
        self.select_find_current();
    }

    fn select_find_current(&mut self) {
        let query = match self.find.as_ref() {
            Some(find) => find.query.text.clone(),
            None => return,
        };
        let matches = match self.active_note_body() {
            Some(body) => crate::find::find_matches(body, &query),
            None => return,
        };
        let total = matches.len();
        let Some(find) = self.find.as_mut() else {
            return;
        };
        if total == 0 {
            find.current = 0;
            return;
        }
        let current = find.current.min(total - 1);
        find.current = current;
        if self.note_preview {
            return;
        }
        let (start, end) = matches[current];
        if let Some(body) = self.active_note_body_mut() {
            body.set_selection(start, end);
        }
    }

    pub fn find_next_match(&mut self, forward: bool) {
        let total = self.find_matches().len();
        let Some(find) = self.find.as_mut() else {
            return;
        };
        if total == 0 {
            find.current = 0;
            return;
        }
        let current = find.current.min(total - 1);
        find.current = if forward {
            (current + 1) % total
        } else {
            (current + total - 1) % total
        };
        self.select_find_current();
    }

    /// Applies one of the formatting bar commands to the selected note's body draft.
    pub fn apply_format(&mut self, action: FormatAction, tx: &mut Tx) {
        if self.selected_shared.is_some() {
            if !self.shared_page_can_edit() {
                self.toast("This page is view-only");
                return;
            }
            if let Some(draft) = self.shared.draft.as_mut() {
                format::apply(&mut draft.body, action);
                tx.focus("note-body", false);
                tx.announce(format!("{} applied", action.label()), LiveRegion::Polite);
            }
            return;
        }
        let Some(id) = self.selected_note else {
            return;
        };
        let Some(draft) = self.note_drafts.get_mut(&id) else {
            return;
        };
        format::apply(&mut draft.body, action);
        self.touch();
        tx.focus("note-body", false);
        tx.announce(format!("{} applied", action.label()), LiveRegion::Polite);
    }

    /// Key handler mounted on the body editor: catches the formatting shortcuts before the
    /// text field treats Ctrl+B/I/E as caret movement/editing, plus Ctrl+Shift+P for Preview.
    pub fn handle_editor_key(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        if ev.is_command('f') && !ev.mods.shift && !ev.mods.alt {
            self.open_find(tx);
            return true;
        }
        if self.handle_history_key(ev, tx) {
            return true;
        }
        if ev.is_command('p') && ev.mods.shift && !ev.mods.alt {
            self.set_note_preview(true, tx);
            return true;
        }
        let Some(action) = format::shortcut_action(ev) else {
            return false;
        };
        self.apply_format(action, tx);
        true
    }

    // ----- attachments, import/export ----------------------------------------

    fn attachments_dir(&self) -> Option<PathBuf> {
        self.storage
            .as_ref()
            .map(|st| attachments::dir(st.data_dir()))
    }

    fn store_attachment_bytes(&mut self, meta: &AttachmentMeta, bytes: &[u8]) {
        if let Some(dir) = self.attachments_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join(&meta.sha256);
            if !path.exists() {
                let _ = std::fs::write(&path, bytes);
            }
        } else {
            self.memory_attachments
                .insert(meta.id.clone(), bytes.to_vec());
        }
    }

    fn attachment_bytes(&self, meta: &AttachmentMeta) -> Option<Vec<u8>> {
        if let Some(bytes) = self.memory_attachments.get(&meta.id) {
            return Some(bytes.clone());
        }
        let dir = self.attachments_dir()?;
        std::fs::read(dir.join(&meta.sha256)).ok()
    }

    fn data_dir(&self) -> Option<PathBuf> {
        self.storage.as_ref().map(|st| st.data_dir().to_path_buf())
    }

    pub fn attach_paths(&mut self, paths: &[PathBuf]) {
        let mut inserted = 0usize;
        let mut last_error: Option<String> = None;
        for path in paths {
            let Ok(bytes) = std::fs::read(path) else {
                last_error = Some(format!("Couldn't read {}", path.display()));
                continue;
            };
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let mime = attachments::mime_from_name(&name);
            match self.insert_attachment(&name, mime, &bytes) {
                Ok(true) => inserted += 1,
                Ok(false) => {}
                Err(err) => last_error = Some(err),
            }
        }
        if let Some(err) = last_error {
            self.toast(err);
        } else if inserted > 1 {
            self.toast(format!("Inserted {inserted} attachments"));
        }
    }

    /// Handles an image or file paste into the open note body. Returns true when the clipboard
    /// carried an image or files so the text editor does not also paste a placeholder path.
    pub fn attach_clipboard_content(&mut self, content: &rune::ClipboardContent) -> bool {
        let files = content.files();
        let image = content.image();
        if files.is_empty() && image.is_none() {
            return false;
        }
        let mut inserted = 0usize;
        let mut last_error: Option<String> = None;
        for path in files {
            let Ok(bytes) = std::fs::read(path) else {
                last_error = Some(format!("Couldn't read {}", path.display()));
                continue;
            };
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string();
            let mime = attachments::mime_from_name(&name);
            match self.insert_attachment(&name, mime, &bytes) {
                Ok(true) => inserted += 1,
                Ok(false) => {}
                Err(err) => last_error = Some(err),
            }
        }
        if let Some(image) = image {
            match self.insert_attachment("Pasted image.png", "image/png", image.png()) {
                Ok(true) => inserted += 1,
                Ok(false) => {}
                Err(err) => last_error = Some(err),
            }
        }
        if let Some(err) = last_error {
            self.toast(err);
        } else if inserted > 1 {
            self.toast(format!("Inserted {inserted} attachments"));
        }
        true
    }

    pub fn attach_handles(&mut self, handles: &[rune::FileHandle]) {
        let mut inserted = 0usize;
        let mut last_error: Option<String> = None;
        for handle in handles {
            let name = handle.name().to_string();
            match handle.read_bytes() {
                Ok(bytes) => {
                    let mime = attachments::mime_from_name(&name);
                    match self.insert_attachment(&name, mime, &bytes) {
                        Ok(true) => inserted += 1,
                        Ok(false) => {}
                        Err(err) => last_error = Some(err),
                    }
                }
                Err(_) => last_error = Some(format!("Couldn't read {name}")),
            }
        }
        if let Some(err) = last_error {
            self.toast(err);
        } else if inserted > 1 {
            self.toast(format!("Inserted {inserted} attachments"));
        }
    }

    /// Inserts attachment bytes into the currently open page. Returns Ok(false) when there is no
    /// editable page (for example a read-only shared page).
    fn insert_attachment(&mut self, name: &str, mime: &str, bytes: &[u8]) -> Result<bool, String> {
        let has_local = self
            .selected_note
            .and_then(|id| self.store.note(id))
            .is_some_and(|n| !n.is_trashed());
        let has_shared = self.selected_shared.is_some();
        if !has_local && !has_shared {
            return Ok(false);
        }
        if has_shared && !self.shared_page_can_edit() {
            self.toast("This page is view-only");
            return Ok(false);
        }
        let data_dir = self.data_dir();
        let now = self.now_ms();
        let meta =
            attachments::ingest(&mut self.store, data_dir.as_deref(), name, mime, bytes, now)?;
        if data_dir.is_none() {
            self.memory_attachments
                .insert(meta.id.clone(), bytes.to_vec());
        } else {
            self.store_attachment_bytes(&meta, bytes);
        }
        let alt = attachments::alt_text(&meta);
        let snippet = format!("![{alt}](sol-attachment://{})", meta.id);
        if !self.insert_body_snippet(&snippet) {
            return Ok(false);
        }
        self.attempted_images.remove(&meta.id);
        let _ = self.poll_attachments();
        self.toast(format!("Inserted \"{}\"", meta.name));
        Ok(true)
    }

    fn insert_body_snippet(&mut self, snippet: &str) -> bool {
        if let Some(key) = self.selected_shared.clone() {
            if !self.shared_page_can_edit() {
                self.toast("This page is view-only");
                return false;
            }
            if self.shared.draft.is_none() {
                return false;
            }
            let preview = self.note_preview;
            let Some(draft) = self.shared.draft.as_mut() else {
                return false;
            };
            let text = draft.body.text.clone();
            let (start, end) = if preview {
                (text.len(), text.len())
            } else {
                draft.body.range()
            };
            let prefix = if start > 0 && !text[..start].ends_with('\n') {
                "\n"
            } else {
                ""
            };
            let insertion = format!("{prefix}{snippet}\n");
            let mut new_text = String::with_capacity(text.len() + insertion.len());
            new_text.push_str(&text[..start]);
            new_text.push_str(&insertion);
            new_text.push_str(&text[end..]);
            let caret = start + insertion.len();
            draft.body.replace_text(new_text);
            draft.body.set_selection(caret, caret);
            let _ = key;
            true
        } else if let Some(id) = self.selected_note {
            if self.store.note(id).is_none_or(|n| n.is_trashed()) {
                return false;
            }
            let preview = self.note_preview;
            let Some(draft) = self.note_drafts.get_mut(&id) else {
                return false;
            };
            let text = draft.body.text.clone();
            let (start, end) = if preview {
                (text.len(), text.len())
            } else {
                draft.body.range()
            };
            let prefix = if start > 0 && !text[..start].ends_with('\n') {
                "\n"
            } else {
                ""
            };
            let insertion = format!("{prefix}{snippet}\n");
            let mut new_text = String::with_capacity(text.len() + insertion.len());
            new_text.push_str(&text[..start]);
            new_text.push_str(&insertion);
            new_text.push_str(&text[end..]);
            let caret = start + insertion.len();
            draft.body.replace_text(new_text);
            draft.body.set_selection(caret, caret);
            self.touch();
            true
        } else {
            false
        }
    }

    fn poll_attachments(&mut self) -> bool {
        let mut changed = false;
        let received = self.attachment_rx.as_ref().map(|rx| match rx.try_recv() {
            Ok(event) => Ok(event),
            Err(TryRecvError::Empty) => Err(false),
            Err(TryRecvError::Disconnected) => Err(true),
        });
        match received {
            Some(Ok(AttachmentEvent::Uploaded {
                attachment_id,
                result,
            })) => {
                self.attachment_uploading.remove(&attachment_id);
                match result {
                    Ok(remote_id) => {
                        if let Some(meta) = self.store.attachments.get_mut(&attachment_id) {
                            meta.remote_id = Some(remote_id);
                        }
                        self.touch();
                        changed = true;
                    }
                    Err(err) => self.toast(format!("Couldn't sync attachment: {err}")),
                }
            }
            Some(Ok(AttachmentEvent::Downloaded {
                attachment_id,
                result,
            })) => {
                self.attachment_downloading.remove(&attachment_id);
                if let Ok(remote) = result {
                    let now = self.now_ms();
                    let bytes = remote.bytes;
                    let sha = attachments::sha256_hex(&bytes);
                    let meta = AttachmentMeta {
                        id: attachment_id.clone(),
                        name: remote.name.unwrap_or_else(|| {
                            format!(
                                "attachment-{}",
                                &attachment_id[..attachment_id.len().min(6)]
                            )
                        }),
                        mime: remote.mime,
                        size: bytes.len() as u64,
                        sha256: sha,
                        created_ms: now,
                        remote_id: Some(attachment_id.clone()),
                        remote_owner_user_id: None,
                        remote_page_id: None,
                    };
                    self.store_attachment_bytes(&meta, &bytes);
                    self.store.attachments.insert(attachment_id, meta);
                    self.attempted_images.clear();
                    self.touch();
                    changed = true;
                }
            }
            Some(Err(true)) => {
                self.attachment_rx = None;
                self.attachment_uploading.clear();
                self.attachment_downloading.clear();
            }
            _ => {}
        }

        // Decode local images for Preview.
        let mut pending_images: Vec<String> = Vec::new();
        let referenced = attachments::referenced_ids(&self.store);
        for id in referenced {
            if self.attachment_images.contains_key(&id) || self.attempted_images.contains(&id) {
                continue;
            }
            let Some(meta) = self.store.attachments.get(&id) else {
                continue;
            };
            if !attachments::is_image_mime(&meta.mime) {
                self.attempted_images.insert(id);
                continue;
            }
            let Some(bytes) = self.attachment_bytes(meta) else {
                continue;
            };
            if self.image_cache.is_none() {
                continue;
            }
            let bytes_arc: std::sync::Arc<[u8]> = bytes.into();
            if let Some(cache) = &self.image_cache {
                let image = cache.load(bytes_arc);
                let _ = image.wait();
                self.attachment_images.insert(id.clone(), image);
                self.attempted_images.insert(id);
                changed = true;
            } else {
                pending_images.push(id);
            }
        }
        let _ = pending_images;

        // Queue uploads for local attachments referenced by synced pages.
        let Some(session) = self.sync.data.session.clone() else {
            return changed;
        };
        let base_url = self.sync_base_url();
        let owner_id = session.user.id;
        let token = session.token.clone();
        let workspace = self.sync.data.workspace.clone();
        let mut uploads: Vec<(String, String, String, String, Vec<u8>)> = Vec::new();
        for note in self.store.notes.iter().filter(|n| !n.is_trashed()) {
            let Some(page_remote) =
                sync::mapped_remote_id(&workspace, sync::SyncKind::Note, note.id)
            else {
                continue;
            };
            let mut ids = std::collections::HashSet::new();
            attachments::collect_refs(&note.body, &mut ids);
            for id in ids {
                if self.attachment_uploading.contains(&id) {
                    continue;
                }
                let Some(meta) = self.store.attachments.get(&id) else {
                    continue;
                };
                if meta.remote_id.is_some() {
                    continue;
                }
                let Some(bytes) = self.attachment_bytes(meta) else {
                    continue;
                };
                uploads.push((
                    meta.id.clone(),
                    page_remote.clone(),
                    meta.name.clone(),
                    meta.mime.clone(),
                    bytes,
                ));
            }
        }
        if uploads.is_empty() {
            return changed;
        }
        let (sender, receiver) = mpsc::channel();
        self.attachment_rx = Some(receiver);
        let waker = self.waker.clone();
        let base_url_clone = base_url.clone();
        let token_clone = token.clone();
        for (id, page_id, name, mime, bytes) in uploads.into_iter().take(4) {
            self.attachment_uploading.insert(id.clone());
            let sender = sender.clone();
            let base = base_url_clone.clone();
            let tok = token_clone.clone();
            let waker = waker.clone();
            std::thread::spawn(move || {
                let result = sync::upload_attachment_request(
                    &base, &tok, &id, owner_id, &page_id, &name, &mime, &bytes,
                );
                let _ = sender.send(AttachmentEvent::Uploaded {
                    attachment_id: id,
                    result,
                });
                if let Some(wake) = waker {
                    wake();
                }
            });
        }
        let _ = (base_url, token, owner_id);

        // Queue downloads for images/files referenced by the open shared page.
        if let Some(key) = self.selected_shared.clone()
            && let Some(session) = self.sync.data.session.clone()
        {
            let body = self
                .shared
                .draft
                .as_ref()
                .map(|d| d.body.text.clone())
                .unwrap_or_default();
            let mut ids = std::collections::HashSet::new();
            attachments::collect_refs(&body, &mut ids);
            let mut downloads: Vec<String> = Vec::new();
            for id in ids {
                if self.store.attachments.contains_key(&id)
                    || self.attachment_downloading.contains(&id)
                {
                    continue;
                }
                downloads.push(id);
            }
            if !downloads.is_empty() {
                let (sender, receiver) = mpsc::channel();
                self.attachment_rx = Some(receiver);
                let waker = self.waker.clone();
                for id in downloads.into_iter().take(4) {
                    self.attachment_downloading.insert(id.clone());
                    let sender = sender.clone();
                    let base = self.sync_base_url();
                    let tok = session.token.clone();
                    let owner = key.owner_user_id;
                    let page = key.page_id.clone();
                    let waker = waker.clone();
                    std::thread::spawn(move || {
                        let result =
                            sync::download_attachment_request(&base, &tok, &id, owner, &page);
                        let _ = sender.send(AttachmentEvent::Downloaded {
                            attachment_id: id,
                            result,
                        });
                        if let Some(wake) = waker {
                            wake();
                        }
                    });
                }
            }
        }
        changed
    }

    pub fn open_note_menu(&mut self) {
        self.note_menu_open = true;
    }

    pub fn close_note_menu(&mut self) {
        self.note_menu_open = false;
    }

    pub fn copy_current_markdown(&mut self, tx: &mut Tx) {
        let Some(note) = self.export_note_snapshot() else {
            return;
        };
        let dir = self.data_dir();
        let (md, _assets) = transfer::export_note_bundle(&self.store, dir.as_deref(), &note);
        tx.copy(&md);
        self.note_menu_open = false;
        self.toast("Markdown copied");
    }

    fn export_note_snapshot(&self) -> Option<Note> {
        if self.selected_shared.is_some() {
            let key = self.selected_shared.as_ref()?;
            let page = self.shared_page()?;
            let (title, body) = self
                .shared
                .draft
                .as_ref()
                .map(|d| (d.title.text.clone(), d.body.text.clone()))
                .unwrap_or_else(|| (page.title.clone(), page.body.clone()));
            let _ = key;
            return Some(Note {
                id: 0,
                title,
                body,
                pinned: page.pinned,
                created_ms: page.created_ms,
                updated_ms: page.updated_ms,
                group_id: None,
                order: page.order,
                trashed_ms: None,
                trashed_by: None,
            });
        }
        let id = self.selected_note?;
        let note = self.store.note(id)?;
        (!note.is_trashed()).then(|| note.clone())
    }

    pub fn export_bytes(&self, kind: ExportKind) -> Option<(String, Vec<u8>)> {
        let now = self.now_ms();
        let dir = self.data_dir();
        match kind {
            ExportKind::AllZip => {
                let bytes = transfer::export_all_zip(&self.store, dir.as_deref(), now);
                let stamp = chrono::Local
                    .timestamp_millis_opt(now)
                    .earliest()
                    .map(|dt| dt.format("%Y%m%d-%H%M%S").to_string())
                    .unwrap_or_else(|| "export".into());
                Some((format!("sol-export-{stamp}.zip"), bytes))
            }
            ExportKind::Markdown => {
                let note = self.export_note_snapshot()?;
                let (md, _assets) =
                    transfer::export_note_bundle(&self.store, dir.as_deref(), &note);
                let slug = transfer::slug(&note.title);
                Some((format!("{slug}.md"), md.into_bytes()))
            }
            ExportKind::BundleZip => {
                let note = self.export_note_snapshot()?;
                let bytes = transfer::export_note_zip(&self.store, dir.as_deref(), &note);
                Some((format!("{}.zip", transfer::slug(&note.title)), bytes))
            }
            ExportKind::Pdf => {
                let note = self.export_note_snapshot()?;
                let bytes = pdf::render_pdf(&note.title, &note.body);
                Some((pdf::pdf_filename(&note.title), bytes))
            }
        }
    }

    pub fn export_current(&mut self, kind: ExportKind, tx: &mut Tx) {
        self.note_menu_open = false;
        let Some((filename, bytes)) = self.export_bytes(kind) else {
            self.toast("Open a page to export");
            return;
        };
        if self.realtime() {
            let ext = filename.rsplit('.').next().unwrap_or("").to_string();
            let label = match kind {
                ExportKind::Markdown => "Markdown",
                ExportKind::BundleZip => "Page bundle",
                ExportKind::Pdf => "PDF",
                ExportKind::AllZip => "Workspace export",
            };
            let opts = rune::FileDialogOptions {
                title: "Export from Sol".into(),
                file_name: Some(filename.clone()),
                filters: vec![(label.to_string(), vec![ext])],
                ..Default::default()
            };
            let bytes_for_cb = bytes.clone();
            let fallback_bytes = bytes;
            let fallback_name = filename.clone();
            tx.pick_save_file(opts, move |s: &mut State, res, _| match res {
                Ok(Some(handle)) => match handle.write_bytes(&bytes_for_cb) {
                    Ok(()) => s.toast(format!("Exported {}", handle.name())),
                    Err(err) => s.toast(format!("Couldn't save export: {err}")),
                },
                Ok(None) => {}
                Err(_) => {
                    let _ = s.write_export_fallback(&fallback_name, &fallback_bytes);
                }
            });
        } else {
            let _ = self.write_export_fallback(&filename, &bytes);
        }
    }

    pub fn write_export_fallback(
        &mut self,
        filename: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, String> {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        let dir = home
            .map(|h| h.join("Documents").join("Sol Exports"))
            .unwrap_or_else(|| std::env::temp_dir().join("Sol Exports"));
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create export folder: {e}"))?;
        let path = dir.join(filename);
        std::fs::write(&path, bytes).map_err(|e| format!("Couldn't write export: {e}"))?;
        self.toast(format!("Exported to {}", path.display()));
        Ok(path)
    }

    pub fn export_current_to_path(
        &mut self,
        kind: ExportKind,
        path: &PathBuf,
    ) -> Result<(), String> {
        let (_, bytes) = self
            .export_bytes(kind)
            .ok_or_else(|| "Open a page to export".to_string())?;
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, bytes).map_err(|e| format!("Couldn't write export: {e}"))
    }

    pub fn import_markdown_sources(
        &mut self,
        sources: Vec<transfer::ImportSource>,
    ) -> transfer::ImportResult {
        if sources.is_empty() {
            return transfer::ImportResult::default();
        }
        let before = self.begin_change();
        let before_ids: std::collections::HashSet<u64> =
            self.store.notes.iter().map(|n| n.id).collect();
        let now = self.now_ms();
        let data_dir = self.data_dir();
        let result = transfer::import_sources(&mut self.store, data_dir.as_deref(), now, sources);
        if result.imported > 0 {
            self.commit_change("import markdown", before);
            let new_ids: Vec<u64> = self
                .store
                .notes
                .iter()
                .filter(|n| !before_ids.contains(&n.id))
                .map(|n| n.id)
                .collect();
            for note in self.store.notes.iter().filter(|n| new_ids.contains(&n.id)) {
                let key = note.id.to_string();
                let title = note.title.clone();
                let body = note.body.clone();
                self.history
                    .record(&key, &title, &body, now, "import", true);
                self.note_drafts
                    .entry(note.id)
                    .or_insert_with(|| NoteDraft::from_note(note));
            }
            if let Some(id) = result.first_note_id {
                self.selected_note = Some(id);
                self.selected_shared = None;
                self.section = Section::Notes;
                self.trash_open = false;
                self.note_preview = true;
                self.history_open = false;
            }
            self.touch();
            self.nudge_sync();
            self.toast(format!(
                "Imported {} {}{}",
                result.imported,
                if result.imported == 1 {
                    "page"
                } else {
                    "pages"
                },
                if result.attachments > 0 {
                    format!(" and {} images", result.attachments)
                } else {
                    String::new()
                }
            ));
        } else {
            self.toast("Nothing to import — choose Markdown or a Sol export ZIP");
        }
        result
    }

    pub fn import_markdown_handles(&mut self, handles: &[rune::FileHandle]) {
        let mut sources = Vec::new();
        for handle in handles {
            let name = handle.name().to_string();
            let base_dir = handle
                .path()
                .and_then(|p| p.parent().map(|parent| parent.to_path_buf()));
            if let Ok(bytes) = handle.read_bytes() {
                sources.push(transfer::ImportSource {
                    name,
                    base_dir,
                    bytes,
                });
            }
        }
        self.import_markdown_sources(sources);
    }

    // ----- to-do scheduling & reminders --------------------------------------

    fn poll_todo_reminders(&mut self, now: i64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if self.store.settings.todo_reminders {
            let due: Vec<(u64, i64)> = reminders::due_reminders(&self.store.todos, now)
                .into_iter()
                .filter_map(|todo| todo.remind_ms.map(|at| (todo.id, at)))
                .collect();
            let shared_due = self.due_shared_todo_reminders(now);
            let total_due = due.len() + shared_due.len();
            if total_due > 0 {
                let mut first_local: Option<(u64, String, Priority)> = None;
                for (id, at) in &due {
                    if let Some(todo) = self.store.todo_mut(*id) {
                        todo.reminded_for_ms = Some(*at);
                    }
                    if first_local.is_none()
                        && let Some(todo) = self.store.todo(*id)
                    {
                        first_local = Some((todo.id, todo.title.clone(), todo.priority));
                    }
                }
                let mut first_shared: Option<crate::sync::SharedTodo> = None;
                for todo in &shared_due {
                    if let Some(at) = todo.remind_ms {
                        self.shared.shared_reminded.insert(todo.key(), at);
                    }
                    if first_shared.is_none() {
                        first_shared = Some(todo.clone());
                    }
                }
                changed = true;
                self.touch();
                if total_due == 1 {
                    if let Some((id, title, priority)) = first_local {
                        let title_label = if title.trim().is_empty() {
                            "To-do".to_string()
                        } else {
                            title.clone()
                        };
                        let when = self
                            .store
                            .todo(id)
                            .and_then(|todo| todo.due_ms)
                            .map(|due_ms| format_due(due_ms, now))
                            .unwrap_or_else(|| "now".to_string());
                        self.toast(format!("Reminder: {title_label}"));
                        if self.realtime() {
                            tray::show_todo_notification(
                                id,
                                &format!("To-do reminder · {title_label}"),
                                &format!("{} priority · due {when}", priority.label()),
                            );
                        }
                    } else if let Some(todo) = first_shared {
                        let title_label = if todo.title.trim().is_empty() {
                            "To-do".to_string()
                        } else {
                            todo.title.clone()
                        };
                        let when = todo
                            .due_ms
                            .map(|due_ms| format_due(due_ms, now))
                            .unwrap_or_else(|| "now".to_string());
                        let owner = todo.owner_label();
                        self.toast(format!("Reminder: {title_label}"));
                        if self.realtime() {
                            let title = format!("Shared to-do reminder · {title_label}");
                            let body = format!(
                                "{} priority · due {when} · shared by {owner}",
                                todo.priority_enum().label()
                            );
                            if todo.can_edit() {
                                tray::show_shared_todo_notification(
                                    todo.owner_user_id,
                                    &todo.todo_id,
                                    &title,
                                    &body,
                                );
                            } else {
                                tray::notify_info(&title, &body);
                            }
                        }
                    }
                } else {
                    self.toast(format!("{total_due} to-do reminders are due"));
                    if self.realtime() {
                        tray::notify_info(
                            "To-dos are due",
                            &format!("{total_due} reminders are waiting in Sol."),
                        );
                    }
                }
            }
            if self.realtime() {
                let local_next = reminders::next_reminder_ms(&self.store.todos, now);
                let shared_next = self.next_shared_reminder_ms(now);
                let next = match (local_next, shared_next) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                match next {
                    Some(at) => tx.wake_at_unix_key(WAKE_REMINDER, at),
                    None => tx.cancel_wake(WAKE_REMINDER),
                }
            }
        } else if self.realtime() {
            tx.cancel_wake(WAKE_REMINDER);
        }
        changed
    }

    pub fn toggle_todo_reminders(&mut self) {
        self.store.settings.todo_reminders = !self.store.settings.todo_reminders;
        self.touch();
        self.toast(if self.store.settings.todo_reminders {
            "To-do reminders on"
        } else {
            "To-do reminders off"
        });
    }

    pub fn complete_todo_reminder(&mut self, id: u64) {
        tray::close_todo_notification(id);
        if let Some(todo) = self.store.todo(id)
            && !todo.done
        {
            self.toggle_todo(id);
        }
    }

    pub fn snooze_todo_reminder(&mut self, id: u64) {
        let now = self.now_ms();
        if let Some(todo) = self.store.todo_mut(id)
            && !todo.done
        {
            todo.remind_ms = Some(now + reminders::SNOOZE_TODO_MS);
            todo.reminded_for_ms = None;
            self.touch();
            tray::close_todo_notification(id);
            self.toast("Reminder snoozed 10 minutes");
        }
    }

    pub fn open_todo_schedule_for(&mut self, id: Option<u64>, tx: &mut Tx) {
        let now = self.now_ms();
        let (target, due_ms, reminder_offset_min, repeat) = match id {
            Some(id) => {
                let Some(todo) = self.store.todo(id) else {
                    return;
                };
                (
                    TodoScheduleTarget::Todo(id),
                    todo.due_ms,
                    todo.reminder_offset_min,
                    todo.repeat.clone(),
                )
            }
            None => (
                TodoScheduleTarget::New,
                self.todo_new_schedule.due_ms,
                self.todo_new_schedule.reminder_offset_min,
                self.todo_new_schedule.repeat.clone(),
            ),
        };
        let local_due = due_ms.and_then(|ms| Local.timestamp_millis_opt(ms).earliest());
        let due_date = local_due.map(|dt| dt.date_naive());
        let time_buf = match local_due {
            Some(dt) => format_time_hm(dt.hour() as u8, dt.minute() as u8),
            None => String::new(),
        };
        let weekly_days = match &repeat {
            Some(TodoRepeat::Weekly { days }) => *days,
            _ => 0b0001_1111,
        };
        let (calendar_year, calendar_month) = match due_date {
            Some(date) => (date.year(), date.month()),
            None => {
                let today = today_local(now);
                (today.year(), today.month())
            }
        };
        self.group_picker = None;
        self.group_editor = None;
        self.todo_edit = None;
        self.todo_schedule = Some(TodoScheduleEditor {
            target,
            due_date,
            time_buf: TextEdit::new(time_buf),
            reminder_offset_min,
            repeat,
            weekly_days,
            calendar_year,
            calendar_month,
            error: None,
        });
        tx.instant();
    }

    pub fn close_todo_schedule(&mut self) {
        self.todo_schedule = None;
    }

    pub fn todo_schedule_step_month(&mut self, delta: i32) {
        let Some(ed) = self.todo_schedule.as_mut() else {
            return;
        };
        let (year, month) = shift_month(ed.calendar_year, ed.calendar_month, delta);
        ed.calendar_year = year;
        ed.calendar_month = month;
    }

    pub fn todo_schedule_pick_day(&mut self, day: u32) {
        let Some(ed) = self.todo_schedule.as_mut() else {
            return;
        };
        if let Some(date) = NaiveDate::from_ymd_opt(ed.calendar_year, ed.calendar_month, day) {
            ed.due_date = Some(date);
            ed.error = None;
        }
    }

    pub fn todo_schedule_quick_date(&mut self, offset_days: i64) {
        let today = today_local(self.now_ms());
        let date = today + chrono::Duration::days(offset_days);
        let Some(ed) = self.todo_schedule.as_mut() else {
            return;
        };
        ed.due_date = Some(date);
        ed.calendar_year = date.year();
        ed.calendar_month = date.month();
        ed.error = None;
    }

    pub fn todo_schedule_clear_due(&mut self) {
        if let Some(ed) = self.todo_schedule.as_mut() {
            ed.due_date = None;
            ed.time_buf.replace_text("");
            ed.error = None;
        }
    }

    pub fn todo_schedule_set_time_buf(&mut self, text: &str) {
        if let Some(ed) = self.todo_schedule.as_mut() {
            ed.time_buf.replace_text(text.to_string());
        }
    }

    pub fn todo_schedule_set_reminder(&mut self, offset: Option<i32>) {
        if let Some(ed) = self.todo_schedule.as_mut() {
            ed.reminder_offset_min = offset;
            if offset.is_some() && ed.due_date.is_some() && ed.time_buf.text.trim().is_empty() {
                ed.time_buf.replace_text("09:00".to_string());
            }
            ed.error = None;
        }
    }

    pub fn todo_schedule_set_repeat(&mut self, repeat: Option<TodoRepeat>) {
        if let Some(ed) = self.todo_schedule.as_mut() {
            ed.repeat = match repeat {
                Some(TodoRepeat::Weekly { .. }) => {
                    let days = if ed.weekly_days == 0 {
                        0b0001_1111
                    } else {
                        ed.weekly_days
                    };
                    ed.weekly_days = days;
                    Some(TodoRepeat::Weekly { days })
                }
                other => other,
            };
            ed.error = None;
        }
    }

    pub fn todo_schedule_toggle_weekday(&mut self, index: u8) {
        if let Some(ed) = self.todo_schedule.as_mut() {
            let mask = ed.weekly_days ^ (1 << (index % 7));
            ed.weekly_days = mask;
            if matches!(ed.repeat, Some(TodoRepeat::Weekly { .. })) {
                ed.repeat = Some(TodoRepeat::Weekly { days: mask });
            }
        }
    }

    pub fn todo_schedule_clear(&mut self) {
        if let Some(ed) = self.todo_schedule.as_mut() {
            ed.due_date = None;
            ed.time_buf.replace_text("");
            ed.reminder_offset_min = None;
            ed.repeat = None;
            ed.error = None;
        }
    }

    pub fn save_todo_schedule(&mut self) -> bool {
        let now = self.now_ms();
        let Some(ed) = self.todo_schedule.as_ref() else {
            return false;
        };
        let target = ed.target;
        let due_date = ed.due_date;
        let mut time_text = ed.time_buf.text.trim().to_string();
        let reminder_offset_min = ed.reminder_offset_min;
        let repeat = ed.repeat.clone();
        let mut error: Option<String> = None;
        if due_date.is_none() && (!time_text.is_empty() || reminder_offset_min.is_some()) {
            error = Some("Pick a date for the schedule.".into());
        }
        if error.is_none() && reminder_offset_min.is_some() && time_text.is_empty() {
            time_text = "09:00".to_string();
        }
        let mut due_ms = None;
        if error.is_none()
            && let Some(date) = due_date
        {
            let (hour, minute) = if time_text.is_empty() {
                (9, 0)
            } else {
                match parse_time_hm(&time_text) {
                    Some(hm) => hm,
                    None => {
                        error = Some("Enter a time like 09:30.".into());
                        (9, 0)
                    }
                }
            };
            if error.is_none() {
                let naive = date.and_hms_opt(hour as u32, minute as u32, 0);
                match naive.and_then(|n| Local.from_local_datetime(&n).earliest()) {
                    Some(dt) => due_ms = Some(dt.timestamp_millis()),
                    None => error = Some("That time doesn't exist on this date.".into()),
                }
            }
        }
        if let Some(err) = error {
            if let Some(ed) = self.todo_schedule.as_mut() {
                ed.error = Some(err);
            }
            return false;
        }
        let remind_ms = match (due_ms, reminder_offset_min) {
            (Some(due), Some(offset)) => Some(due - offset as i64 * 60_000),
            _ => None,
        };
        let value = TodoScheduleValue {
            due_ms,
            reminder_offset_min: if due_ms.is_some() {
                reminder_offset_min
            } else {
                None
            },
            remind_ms,
            repeat,
        };
        match target {
            TodoScheduleTarget::New => {
                let message = if value.due_ms.is_some() {
                    "Schedule set for the next to-do"
                } else if value.repeat.is_some() {
                    "Repeat set for the next to-do"
                } else {
                    "Schedule cleared"
                };
                self.todo_new_schedule = value;
                self.todo_schedule = None;
                self.toast(message);
            }
            TodoScheduleTarget::Todo(id) => {
                let before = self.begin_change();
                if let Some(todo) = self.store.todo_mut(id) {
                    todo.due_ms = value.due_ms;
                    todo.reminder_offset_min = value.reminder_offset_min;
                    todo.remind_ms = value.remind_ms;
                    todo.reminded_for_ms = None;
                    todo.repeat = value.repeat.clone();
                    if value.repeat.is_some() {
                        todo.occurrence_due_ms = value.due_ms;
                    } else {
                        todo.series_id = None;
                        todo.occurrence_due_ms = None;
                    }
                    // A fresh occurrence of a repeating task starts at its scheduled due date.
                    if value.repeat.is_some() && todo.series_id.is_none() {
                        todo.occurrence_due_ms = value.due_ms;
                    }
                    self.commit_change("schedule to-do", before);
                    self.touch();
                    self.toast(if value.due_ms.is_some() || value.repeat.is_some() {
                        "Schedule saved"
                    } else {
                        "Schedule cleared"
                    });
                }
                self.todo_schedule = None;
                let _ = now;
            }
        }
        true
    }

    pub fn set_todo_schedule_time_edit(&mut self, text: String) {
        if let Some(ed) = self.todo_schedule.as_mut() {
            ed.time_buf.replace_text(text);
        }
    }

    /// Live guardrail for the schedule time field: shape typed input into a valid partial
    /// 24-hour `HH:MM` while keeping the caret/history, and clear stale save errors.
    pub fn sanitize_todo_schedule_time_edit(&mut self) {
        if let Some(ed) = self.todo_schedule.as_mut() {
            let cleaned = sanitize_time_input(&ed.time_buf.text);
            if cleaned != ed.time_buf.text {
                ed.time_buf.amend_text(cleaned);
            }
            ed.error = None;
        }
    }

    /// Live guardrail for the alarm time field (same shaping as the to-do schedule field).
    pub fn sanitize_alarm_time_edit(&mut self) {
        if let Some(ed) = self.alarm_editor.as_mut() {
            let cleaned = sanitize_time_input(&ed.time_buf.text);
            if cleaned != ed.time_buf.text {
                ed.time_buf.amend_text(cleaned);
            }
            if let Some((hour, minute)) = parse_time_hm(&ed.time_buf.text)
                && let Some(time) = TimeValue::hm(hour, minute)
            {
                ed.hour = hour;
                ed.minute = minute;
                ed.time_wheel.set_value(time, HourCycle::H24, 1, false);
            }
            ed.error = None;
        }
    }

    // ----- to-dos ------------------------------------------------------------

    /// The rows shown by the active filter, in display order. Priority sort puts the highest
    /// priority first (ties keep manual order); Manual sort keeps the store's manual order.
    pub fn visible_todos(&self) -> Vec<&Todo> {
        let mut todos: Vec<&Todo> = self
            .store
            .todos
            .iter()
            .filter(|t| self.todo_filter.matches(t.done))
            .collect();
        if self.store.settings.todo_sort == TodoSort::Priority {
            // Stable sort: equal priorities keep their manual order.
            todos.sort_by_key(|todo| std::cmp::Reverse(todo.priority));
        }
        todos
    }

    /// Targets an existing to-do group for the next to-do added and focuses the add input.
    pub fn new_todo_in_group(&mut self, group_id: u64, tx: &mut Tx) {
        let Some(group_name) = self
            .store
            .group(GroupKind::Todos, group_id)
            .map(|g| g.name.clone())
        else {
            return;
        };
        self.todo_new_group = Some(group_id);
        self.todo_filter = TodoFilter::Active;
        if self
            .store
            .set_group_collapsed(GroupKind::Todos, group_id, false)
        {
            self.touch();
        }
        tx.focus("todo-input", false);
        tx.announce(format!("New to-dos go in {group_name}"), LiveRegion::Polite);
    }

    pub fn visible_todos_in_group(&self, group: Option<u64>) -> Vec<&Todo> {
        self.visible_todos()
            .into_iter()
            .filter(|t| t.group_id == group)
            .collect()
    }

    pub fn add_todo(&mut self, tx: &mut Tx) {
        let title = self.todo_new.text.trim().to_string();
        if title.is_empty() {
            return;
        }
        let before = self.begin_change();
        let now = self.now_ms();
        let target = self
            .todo_new_group
            .filter(|gid| self.store.group(GroupKind::Todos, *gid).is_some());
        if self.todo_new_group.is_some() && target.is_none() {
            self.todo_new_group = None;
        }
        let id = self
            .store
            .add_todo_with_priority(title, self.todo_new_priority, now);
        if target.is_some() {
            self.store.move_todo_to_group(id, target);
            if let Some(gid) = target {
                self.store.set_group_collapsed(GroupKind::Todos, gid, false);
            }
        }
        let schedule = self.todo_new_schedule.clone();
        if let Some(todo) = self.store.todo_mut(id) {
            todo.due_ms = schedule.due_ms;
            todo.reminder_offset_min = schedule.reminder_offset_min;
            todo.remind_ms = schedule.remind_ms;
            todo.repeat = schedule.repeat.clone();
            if schedule.repeat.is_some() {
                todo.occurrence_due_ms = schedule.due_ms;
            }
        }
        self.todo_new_schedule = TodoScheduleValue::default();
        self.todo_new.replace_text("");
        if self.todo_filter == TodoFilter::Completed {
            self.todo_filter = TodoFilter::Active;
        }
        self.commit_change("add to-do", before);
        self.touch();
        tx.focus("todo-input", false);
    }

    /// Ticking an active to-do moves it to Completed (it leaves the Active list); un-ticking a
    /// completed to-do sends it back to Active.
    pub fn toggle_todo(&mut self, id: u64) {
        let before = self.begin_change();
        let now = self.now_ms();
        let was_done = self.store.todo(id).is_some_and(|t| t.done);
        let spawned = self.store.set_todo_done(id, !was_done, now);
        self.commit_change(
            if was_done {
                "reopen to-do"
            } else {
                "complete to-do"
            },
            before,
        );
        self.touch();
        if let Some(next_id) = spawned {
            let _ = next_id;
            self.toast("Completed · next repeat scheduled");
        }
    }

    /// Cycles the priority used for the next added to-do: Medium → High → Critical → Low → …
    pub fn cycle_new_todo_priority(&mut self) {
        self.todo_new_priority = self.todo_new_priority.next();
    }

    /// Cycles an existing to-do's priority; Priority sort reorders the list immediately.
    pub fn cycle_todo_priority(&mut self, id: u64) {
        let before = self.begin_change();
        if let Some(priority) = self.store.cycle_todo_priority(id) {
            self.commit_change("change priority", before);
            self.touch();
            self.toast(format!("Priority: {}", priority.label()));
        }
    }

    pub fn set_todo_sort(&mut self, sort: TodoSort) {
        if self.store.settings.todo_sort != sort {
            self.store.settings.todo_sort = sort;
            self.touch();
        }
    }

    /// Moves a to-do up (-1) or down (+1) among the visible rows of its own group (Manual sort).
    pub fn move_todo(&mut self, id: u64, delta: i32) {
        let Some(group) = self.store.todo(id).map(|t| t.group_id) else {
            return;
        };
        let before = self.begin_change();
        let ids: Vec<u64> = self
            .visible_todos_in_group(group)
            .iter()
            .map(|t| t.id)
            .collect();
        let Some(pos) = ids.iter().position(|&x| x == id) else {
            return;
        };
        let target = pos as isize + delta as isize;
        if target < 0 || target >= ids.len() as isize {
            return;
        }
        let neighbor = ids[target as usize];
        let (Some(a), Some(b)) = (
            self.store.todos.iter().position(|t| t.id == id),
            self.store.todos.iter().position(|t| t.id == neighbor),
        ) else {
            return;
        };
        self.store.todos.swap(a, b);
        self.commit_change("move to-do", before);
        self.touch();
    }

    pub fn delete_todo(&mut self, id: u64) {
        let before = self.begin_change();
        if self.store.delete_todo(id).is_some() {
            self.commit_change("delete to-do", before);
            if self
                .todo_edit
                .as_ref()
                .is_some_and(|(editing, _)| *editing == id)
            {
                self.todo_edit = None;
            }
            self.touch();
            self.toast_undo("To-do deleted");
        }
    }

    pub fn begin_todo_edit(&mut self, id: u64, tx: &mut Tx) {
        let Some(todo) = self.store.todo(id) else {
            return;
        };
        self.todo_edit = Some((id, TextEdit::new(todo.title.clone())));
        tx.focus(format!("todo-edit-{id}"), true);
    }

    pub fn commit_todo_edit(&mut self) {
        let Some((id, edit)) = self.todo_edit.take() else {
            return;
        };
        let before = self.begin_change();
        let title = edit.text.trim().to_string();
        let mut changed = false;
        if title.is_empty() {
            if self.store.delete_todo(id).is_some() {
                changed = true;
            }
        } else if let Some(todo) = self.store.todo_mut(id)
            && todo.title != title
        {
            todo.title = title;
            changed = true;
        }
        if changed {
            self.commit_change("edit to-do", before);
            self.touch();
        }
    }

    pub fn clear_completed(&mut self) {
        let before = self.begin_change();
        let removed = self.store.clear_completed();
        if removed > 0 {
            self.commit_change("clear completed", before);
            if let Some((id, _)) = &self.todo_edit
                && self.store.todo(*id).is_none()
            {
                self.todo_edit = None;
            }
            self.touch();
            self.toast_undo(format!(
                "Cleared {removed} completed {}",
                if removed == 1 { "to-do" } else { "to-dos" }
            ));
        }
    }

    // ----- alarms ------------------------------------------------------------

    pub fn open_new_alarm(&mut self) {
        self.open_new_alarm_in_group(None);
    }

    /// Opens the New alarm editor with an optional alarm group preselected.
    pub fn open_new_alarm_in_group(&mut self, group_id: Option<u64>) {
        let now = self.now_ms();
        let (hour, minute) = default_new_alarm_time(now);
        let date = default_once_date(now, hour, minute);
        let group_id = group_id.filter(|gid| self.store.group(GroupKind::Alarms, *gid).is_some());
        if let Some(gid) = group_id {
            self.store
                .set_group_collapsed(GroupKind::Alarms, gid, false);
        }
        self.alarm_editor = Some(AlarmEditor {
            id: None,
            hour,
            minute,
            time_buf: TextEdit::new(format_time_hm(hour, minute)),
            time_wheel: TimeWheelState::new(
                TimeValue::hm(hour, minute).unwrap_or(TimeValue::MIDNIGHT),
            ),
            label: TextEdit::default(),
            priority: Priority::Medium,
            repeat: Repeat::NONE,
            monthly_day: None,
            date,
            calendar_open: false,
            calendar_year: date.year(),
            calendar_month: date.month(),
            group_id,
            shared: None,
            error: None,
        });
        self.settings_open = false;
        self.todo_edit = None;
        self.section = Section::Alarms;
    }

    pub fn open_edit_alarm(&mut self, id: u64) {
        let Some(alarm) = self.store.alarm(id).cloned() else {
            return;
        };
        let now = self.now_ms();
        let date = alarm
            .once_date
            .unwrap_or_else(|| default_once_date(now, alarm.hour, alarm.minute));
        self.alarm_editor = Some(AlarmEditor {
            id: Some(id),
            hour: alarm.hour,
            minute: alarm.minute,
            time_buf: TextEdit::new(format_time_hm(alarm.hour, alarm.minute)),
            time_wheel: TimeWheelState::new(
                TimeValue::hm(alarm.hour, alarm.minute).unwrap_or(TimeValue::MIDNIGHT),
            ),
            label: TextEdit::new(alarm.label.clone()),
            priority: alarm.priority,
            repeat: alarm.repeat,
            monthly_day: alarm.monthly_day,
            date,
            calendar_open: false,
            calendar_year: date.year(),
            calendar_month: date.month(),
            group_id: alarm.group_id,
            shared: None,
            error: None,
        });
        self.settings_open = false;
        self.todo_edit = None;
        self.section = Section::Alarms;
    }

    /// Opens the New alarm editor for a shared alarm group owned by another account.
    pub fn open_new_alarm_in_shared_group(
        &mut self,
        owner_user_id: i64,
        owner_name: String,
        group_id: String,
        group_name: String,
    ) {
        let now = self.now_ms();
        let (hour, minute) = default_new_alarm_time(now);
        let date = default_once_date(now, hour, minute);
        self.alarm_editor = Some(AlarmEditor {
            id: None,
            hour,
            minute,
            time_buf: TextEdit::new(format_time_hm(hour, minute)),
            time_wheel: TimeWheelState::new(
                TimeValue::hm(hour, minute).unwrap_or(TimeValue::MIDNIGHT),
            ),
            label: TextEdit::default(),
            priority: Priority::Medium,
            repeat: Repeat::NONE,
            monthly_day: None,
            date,
            calendar_open: false,
            calendar_year: date.year(),
            calendar_month: date.month(),
            group_id: None,
            shared: Some(AlarmEditorShared {
                owner_user_id,
                owner_name,
                alarm_id: None,
                group_id,
                group_name,
            }),
            error: None,
        });
        self.settings_open = false;
        self.todo_edit = None;
        self.section = Section::Alarms;
    }

    /// Opens the alarm editor for a shared alarm owned by another account.
    pub fn open_edit_shared_alarm(&mut self, owner_user_id: i64, alarm_id: &str) {
        let Some(shared) = self.shared_alarm(owner_user_id, alarm_id).cloned() else {
            return;
        };
        let alarm = shared.to_alarm();
        let now = self.now_ms();
        let date = alarm
            .once_date
            .unwrap_or_else(|| default_once_date(now, alarm.hour, alarm.minute));
        let group_id = shared.group_id.clone().unwrap_or_default();
        let group_name = self
            .shared
            .workspace
            .with_me
            .alarm_groups
            .iter()
            .find(|group| {
                group.owner_user_id == owner_user_id
                    && group.group_id == shared.group_id.clone().unwrap_or_default()
            })
            .map(|group| group.name.clone())
            .unwrap_or_else(|| "Shared group".to_string());
        self.alarm_editor = Some(AlarmEditor {
            id: Some(0),
            hour: alarm.hour,
            minute: alarm.minute,
            time_buf: TextEdit::new(format_time_hm(alarm.hour, alarm.minute)),
            time_wheel: TimeWheelState::new(
                TimeValue::hm(alarm.hour, alarm.minute).unwrap_or(TimeValue::MIDNIGHT),
            ),
            label: TextEdit::new(alarm.label.clone()),
            priority: alarm.priority,
            repeat: alarm.repeat,
            monthly_day: alarm.monthly_day,
            date,
            calendar_open: false,
            calendar_year: date.year(),
            calendar_month: date.month(),
            group_id: None,
            shared: Some(AlarmEditorShared {
                owner_user_id,
                owner_name: shared.owner_label(),
                alarm_id: Some(alarm_id.to_string()),
                group_id,
                group_name,
            }),
            error: None,
        });
        self.settings_open = false;
        self.todo_edit = None;
        self.section = Section::Alarms;
    }

    pub fn close_alarm_editor(&mut self) {
        self.alarm_editor = None;
    }

    /// Moves the editor's time by `delta` minutes (wrapping around midnight).
    pub fn alarm_edit_step(&mut self, delta: i32) {
        let Some(ed) = &mut self.alarm_editor else {
            return;
        };
        let (h, m) = parse_time_hm(&ed.time_buf.text).unwrap_or((ed.hour, ed.minute));
        let total = (h as i32 * 60 + m as i32 + delta).rem_euclid(24 * 60);
        ed.hour = (total / 60) as u8;
        ed.minute = (total % 60) as u8;
        ed.time_buf.replace_text(format_time_hm(ed.hour, ed.minute));
        if let Some(time) = TimeValue::hm(ed.hour, ed.minute) {
            ed.time_wheel.set_value(time, HourCycle::H24, 1, false);
        }
        ed.error = None;
    }

    /// Applies a change from the alarm editor's hour/minute dials back to the typed field.
    pub fn alarm_time_wheel_changed(&mut self, time: TimeValue) {
        if let Some(ed) = self.alarm_editor.as_mut() {
            ed.hour = time.hour();
            ed.minute = time.minute();
            let text = format_time_hm(ed.hour, ed.minute);
            if ed.time_buf.text != text {
                ed.time_buf.replace_text(text);
            }
            ed.error = None;
        }
    }

    /// Re-aligns the alarm dials with the typed field (used by scenes/tests that set text directly).
    pub fn sync_alarm_time_wheel(&mut self) {
        if let Some(ed) = self.alarm_editor.as_mut()
            && let Some((hour, minute)) = parse_time_hm(&ed.time_buf.text)
        {
            ed.hour = hour;
            ed.minute = minute;
            if let Some(time) = TimeValue::hm(hour, minute) {
                ed.time_wheel.set_value(time, HourCycle::H24, 1, false);
            }
        }
    }

    pub fn alarm_edit_set_priority(&mut self, priority: Priority) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.priority = priority;
        }
    }

    pub fn alarm_edit_toggle_day(&mut self, day: Weekday) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.monthly_day = None;
            ed.repeat = ed.repeat.toggle(day);
            ed.error = None;
        }
    }

    pub fn alarm_edit_set_repeat(&mut self, repeat: Repeat) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.monthly_day = None;
            ed.repeat = repeat;
            ed.error = None;
        }
    }

    /// Switches the alarm editor into monthly-repeat mode, defaulting to the start date's day.
    pub fn alarm_edit_set_monthly(&mut self) {
        if let Some(ed) = &mut self.alarm_editor {
            if ed.monthly_day.is_none() {
                ed.monthly_day = Some(ed.date.day().clamp(1, 31) as u8);
            }
            ed.repeat = Repeat::NONE;
            ed.error = None;
        }
    }

    /// Switches to weekly-repeat mode, starting with the start date's weekday if no mask is set.
    pub fn alarm_edit_set_weekly(&mut self) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.monthly_day = None;
            if ed.repeat.once() {
                let bit = 1u8 << ed.date.weekday().num_days_from_monday();
                ed.repeat = Repeat(bit);
            }
            ed.error = None;
        }
    }

    pub fn alarm_edit_set_monthly_day(&mut self, day: u8) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.monthly_day = Some(day.clamp(1, 31));
            ed.repeat = Repeat::NONE;
            ed.error = None;
        }
    }

    /// Moves the monthly day-of-month by `delta`, wrapping 1–31.
    pub fn alarm_edit_step_monthly_day(&mut self, delta: i32) {
        if let Some(ed) = &mut self.alarm_editor {
            let current = ed.monthly_day.unwrap_or_else(|| ed.date.day() as u8) as i32;
            let next = (current - 1 + delta).rem_euclid(31) + 1;
            ed.monthly_day = Some(next as u8);
            ed.repeat = Repeat::NONE;
            ed.error = None;
        }
    }

    /// Sets the alarm editor's group (None = ungrouped); ignores unknown group ids.
    pub fn alarm_edit_set_group(&mut self, group: Option<u64>) {
        let group = group.filter(|gid| self.store.group(GroupKind::Alarms, *gid).is_some());
        if let Some(ed) = &mut self.alarm_editor {
            ed.group_id = group;
        }
    }

    /// Opens or closes the calendar popup for the editor's date.
    pub fn alarm_edit_toggle_calendar(&mut self) {
        let today = today_local(self.now_ms());
        let Some(ed) = &mut self.alarm_editor else {
            return;
        };
        if ed.calendar_open {
            ed.calendar_open = false;
            return;
        }
        // Show the chosen date's month, or the current month when the chosen date is in the past.
        let anchor = if ed.date < today { today } else { ed.date };
        ed.calendar_year = anchor.year();
        ed.calendar_month = anchor.month();
        ed.calendar_open = true;
    }

    pub fn close_alarm_calendar(&mut self) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.calendar_open = false;
        }
    }

    /// Moves the calendar popup by `delta` months (negative = earlier).
    pub fn alarm_edit_calendar_step(&mut self, delta: i32) {
        let Some(ed) = &mut self.alarm_editor else {
            return;
        };
        let (year, month) = shift_month(ed.calendar_year, ed.calendar_month, delta);
        ed.calendar_year = year;
        ed.calendar_month = month;
    }

    /// Picks a date from the calendar: stores it on the editor and closes the popup. In monthly
    /// mode the monthly day follows the chosen date's day-of-month.
    pub fn alarm_edit_pick_date(&mut self, date: NaiveDate) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.date = date;
            if ed.monthly_day.is_some() {
                ed.monthly_day = Some(date.day().clamp(1, 31) as u8);
            }
            ed.calendar_year = date.year();
            ed.calendar_month = date.month();
            ed.calendar_open = false;
            ed.error = None;
        }
    }

    pub fn preview_alarm_sound(&mut self) {
        let Some(ed) = &self.alarm_editor else {
            return;
        };
        let (priority, name) = (ed.priority, ed.priority.sound_hint());
        self.engine.preview(
            priority,
            self.store.settings.volume,
            self.store.settings.muted,
            self.silent_audio_or_headless(),
        );
        self.toast(format!("Playing {name}"));
    }

    /// Validates and commits the alarm editor. Returns false (keeping the editor open with an
    /// error) when the time is not a valid 24-hour `HH:MM`, or when a one-shot alarm's chosen
    /// date and time are not in the future.
    pub fn save_alarm_editor(&mut self) -> bool {
        let now = self.now_ms();
        let tz = Local;
        let Some(ed) = &mut self.alarm_editor else {
            return false;
        };
        let Some((hour, minute)) = parse_time_hm(&ed.time_buf.text) else {
            ed.error = Some("Enter a time between 00:00 and 23:59.".into());
            return false;
        };
        let monthly_day = ed.monthly_day.map(|day| day.clamp(1, 31));
        let repeat = if monthly_day.is_some() {
            Repeat::NONE
        } else {
            ed.repeat
        };
        // The calendar date is always meaningful: a one-shot alarm rings on exactly that date/time
        // (which must be in the future); a repeating alarm starts its weekly/monthly schedule on
        // that date.
        if monthly_day.is_none() && repeat.once() {
            let candidate = ed
                .date
                .and_hms_opt(hour as u32, minute as u32, 0)
                .and_then(|naive| alarm::resolve_local(&tz, naive));
            if !matches!(candidate, Some(ms) if ms > now) {
                ed.error = Some("Pick a date and time in the future.".into());
                return false;
            }
        }
        let once_date = Some(ed.date);
        let label = ed.label.text.trim().to_string();
        let label = if label.is_empty() {
            "Alarm".to_string()
        } else {
            label
        };
        let priority = ed.priority;
        if let Some(shared) = ed.shared.clone() {
            let existing = shared
                .alarm_id
                .as_ref()
                .and_then(|alarm_id| self.shared_alarm(shared.owner_user_id, alarm_id).cloned());
            let created_ms = existing
                .as_ref()
                .map(|alarm| alarm.created_ms)
                .unwrap_or(now);
            let enabled = existing.as_ref().map(|alarm| alarm.enabled).unwrap_or(true);
            let order = existing.as_ref().map(|alarm| alarm.order).unwrap_or(0);
            let data = serde_json::json!({
                "label": label,
                "hour": hour,
                "minute": minute,
                "priority": crate::sync::priority_wire(priority),
                "repeat": repeat.0,
                "once_date": once_date.map(|date| date.format("%Y-%m-%d").to_string()),
                "monthly_day": monthly_day,
                "enabled": enabled,
                "snooze_until_ms": serde_json::Value::Null,
                "created_ms": created_ms,
                "group_id": shared.group_id,
                "order": order,
            });
            if let Some(alarm_id) = shared.alarm_id.clone() {
                let key = crate::sync::SharedAlarmKey {
                    owner_user_id: shared.owner_user_id,
                    alarm_id,
                };
                self.shared.shared_handled.insert(key, now);
            }
            self.submit_shared_alarm_save(
                shared.owner_user_id,
                shared.alarm_id.clone(),
                &shared.group_id,
                data,
            );
            self.alarm_editor = None;
            return true;
        }
        let group_id = ed
            .group_id
            .filter(|gid| self.store.group(GroupKind::Alarms, *gid).is_some());
        let id = ed.id;
        let before = self.begin_change();
        match id {
            Some(id) => {
                if let Some(alarm) = self.store.alarm_mut(id) {
                    alarm.label = label;
                    alarm.hour = hour;
                    alarm.minute = minute;
                    alarm.priority = priority;
                    alarm.repeat = repeat;
                    alarm.monthly_day = monthly_day;
                    alarm.once_date = once_date;
                    alarm.snooze_until_ms = None;
                    alarm.group_id = group_id;
                    self.handled.insert(id, now);
                }
                self.commit_change("edit alarm", before);
                self.alarm_editor = None;
                self.touch();
                self.toast("Alarm saved");
            }
            None => {
                let new_id = self.store.add_alarm(
                    now,
                    Alarm {
                        id: 0,
                        label: label.clone(),
                        hour,
                        minute,
                        priority,
                        repeat,
                        monthly_day,
                        once_date,
                        enabled: true,
                        snooze_until_ms: None,
                        created_ms: now,
                        group_id,
                    },
                );
                if let Some(gid) = group_id {
                    self.store
                        .set_group_collapsed(GroupKind::Alarms, gid, false);
                }
                self.handled.insert(new_id, now);
                self.commit_change("add alarm", before);
                self.alarm_editor = None;
                self.touch();
                let when = match alarm::next_ring_ms(
                    self.store.alarm(new_id).expect("new alarm"),
                    now,
                    &tz,
                ) {
                    Some(next) => format_due(next, now),
                    None => "later".into(),
                };
                self.toast(format!("Alarm set for {when}"));
            }
        }
        true
    }

    pub fn toggle_alarm(&mut self, id: u64, on: bool) {
        let before = self.begin_change();
        let now = self.now_ms();
        self.store.set_alarm_enabled(id, on);
        self.handled.insert(id, now);
        self.commit_change(if on { "enable alarm" } else { "disable alarm" }, before);
        self.touch();
    }

    pub fn delete_alarm(&mut self, id: u64) {
        let before = self.begin_change();
        if self.store.delete_alarm(id).is_some() {
            self.commit_change("delete alarm", before);
            self.handled.remove(&id);
            if self
                .alarm_editor
                .as_ref()
                .is_some_and(|ed| ed.id == Some(id))
            {
                self.alarm_editor = None;
            }
            self.touch();
            self.toast_undo("Alarm deleted");
        }
    }

    // ----- ringing -----------------------------------------------------------

    pub fn ring_snooze(&mut self) {
        let Some(ring) = self.ring.take() else {
            return;
        };
        tray::close_alarm_notification();
        let now = self.now_ms();
        if let Some(shared) = ring.shared {
            if let Some(alarm) = self
                .shared
                .workspace
                .with_me
                .alarms
                .iter_mut()
                .find(|alarm| {
                    alarm.owner_user_id == shared.key.owner_user_id
                        && alarm.alarm_id == shared.key.alarm_id
                })
            {
                alarm.snooze_until_ms = Some(now + crate::model::SNOOZE_MS);
            }
            self.shared.shared_handled.insert(shared.key.clone(), now);
            self.sync_shared_alarm_action(&shared.key, "snooze");
            self.engine.stop();
            self.touch();
            self.toast("Snoozed for 5 minutes");
            return;
        }
        if let Some(alarm) = self.store.alarm_mut(ring.alarm_id) {
            alarm::snooze(alarm, now);
        }
        self.handled.insert(ring.alarm_id, now);
        self.engine.stop();
        self.touch();
        self.toast("Snoozed for 5 minutes");
    }

    pub fn ring_dismiss(&mut self) {
        let Some(ring) = self.ring.take() else {
            return;
        };
        tray::close_alarm_notification();
        let now = self.now_ms();
        if let Some(shared) = ring.shared {
            let mut one_shot = false;
            if let Some(alarm) = self
                .shared
                .workspace
                .with_me
                .alarms
                .iter_mut()
                .find(|alarm| {
                    alarm.owner_user_id == shared.key.owner_user_id
                        && alarm.alarm_id == shared.key.alarm_id
                })
            {
                let is_once = alarm.monthly_day.is_none() && (alarm.repeat & 0x7f) == 0;
                alarm.snooze_until_ms = None;
                if is_once {
                    alarm.enabled = false;
                    one_shot = true;
                }
            }
            self.shared.shared_handled.insert(shared.key.clone(), now);
            self.sync_shared_alarm_action(&shared.key, "dismiss");
            self.engine.stop();
            self.touch();
            self.toast(if one_shot {
                "Alarm dismissed"
            } else {
                "Alarm dismissed · next ring scheduled"
            });
            return;
        }
        let mut one_shot = false;
        if let Some(alarm) = self.store.alarm_mut(ring.alarm_id) {
            alarm::dismiss(alarm);
            one_shot = !alarm.enabled;
        }
        self.handled.insert(ring.alarm_id, now);
        self.engine.stop();
        self.touch();
        self.toast(if one_shot {
            "Alarm dismissed"
        } else {
            "Alarm dismissed · next ring scheduled"
        });
    }

    // ----- settings ----------------------------------------------------------

    pub fn open_settings(&mut self) {
        self.settings_open = true;
        self.shared.people_open = false;
        self.format_shortcuts_open = false;
        self.account_open = false;
        self.alarm_editor = None;
        self.todo_edit = None;
        self.sync.mcp_new_key = None;
        if self.store.settings.mcp_enabled && self.sync.data.signed_in() {
            self.load_mcp_tokens();
        }
    }

    pub fn close_settings(&mut self) {
        self.settings_open = false;
        self.sync.mcp_new_key = None;
    }

    /// Opens the Account window; signed-in accounts load their device list in the background.
    pub fn open_account(&mut self) {
        self.account_open = true;
        self.shared.people_open = false;
        self.format_shortcuts_open = false;
        self.settings_open = false;
        self.sync.mcp_new_key = None;
        self.alarm_editor = None;
        self.todo_edit = None;
        self.group_editor = None;
        self.group_picker = None;
        if self.avatar_image.is_none()
            && self.sync.avatar_rx.is_none()
            && self.sync.avatar_requested_url.is_some()
        {
            self.sync.avatar_requested_url = None;
        }
        if self.sync.data.signed_in() {
            self.load_sessions();
        }
    }

    pub fn close_account(&mut self) {
        self.account_open = false;
    }

    pub fn set_theme(&mut self, theme: ThemePref) {
        if self.store.settings.theme != theme {
            self.store.settings.theme = theme;
            self.touch();
        }
    }

    pub fn cycle_theme(&mut self) {
        let next = self.store.settings.theme.next();
        self.set_theme(next);
        self.toast(format!("Theme: {}", next.label()));
    }

    /// Sets the theme and animates the palette colours with the calm colour spring.
    pub fn set_theme_tx(&mut self, theme: ThemePref, tx: &mut Tx) {
        if self.store.settings.theme != theme {
            self.set_theme(theme);
            tx.color_motion(rune::tok::motion::CALM);
        }
    }

    pub fn cycle_theme_tx(&mut self, tx: &mut Tx) {
        let next = self.store.settings.theme.next();
        self.set_theme_tx(next, tx);
        self.toast(format!("Theme: {}", next.label()));
    }

    pub fn volume_step(&mut self, delta: i32) {
        let v = (self.store.settings.volume as i32 + delta).clamp(0, 100) as u8;
        if v != self.store.settings.volume {
            self.store.settings.volume = v;
            self.touch();
        }
    }

    pub fn toggle_mute(&mut self) {
        self.store.settings.muted = !self.store.settings.muted;
        self.touch();
    }

    // ----- quick capture -----------------------------------------------------

    pub fn open_quick_capture(&mut self, tx: &mut Tx) {
        self.quick_capture = Some(crate::quick_capture::QuickCapture::new());
        self.pending_quick_capture = false;
        self.command_palette = None;
        self.note_menu_open = false;
        self.shared.people_open = false;
        self.social.notifications_open = false;
        self.format_shortcuts_open = false;
        tx.focus("quick-capture-input", true);
    }

    pub fn close_quick_capture(&mut self) {
        self.quick_capture = None;
    }

    pub fn set_quick_capture_mode(&mut self, mode: crate::quick_capture::QuickCaptureMode) {
        if let Some(capture) = self.quick_capture.as_mut() {
            capture.mode = mode;
            capture.error = None;
        }
    }

    pub fn quick_capture_changed(&mut self) {
        if let Some(capture) = self.quick_capture.as_mut() {
            capture.error = None;
        }
    }

    pub fn save_quick_capture(&mut self, _tx: &mut Tx) -> bool {
        use crate::quick_capture::{QuickCaptureMode, parse_natural};
        let Some(capture) = self.quick_capture.as_ref() else {
            return false;
        };
        let mode = capture.mode;
        let raw = capture.text.text.trim().to_string();
        if raw.is_empty() {
            if let Some(capture) = self.quick_capture.as_mut() {
                capture.error = Some(match mode {
                    QuickCaptureMode::Note => "Write something to capture.".into(),
                    QuickCaptureMode::Todo => "Give this to-do a title.".into(),
                    QuickCaptureMode::Event => "Give this event a title.".into(),
                });
            }
            return false;
        }
        let now = self.now_ms();
        let today = today_local(now);
        let parsed = parse_natural(&raw, today);
        if mode != QuickCaptureMode::Note && parsed.title.trim().is_empty() {
            if let Some(capture) = self.quick_capture.as_mut() {
                capture.error = Some(match mode {
                    QuickCaptureMode::Todo => "Give this to-do a title.".into(),
                    QuickCaptureMode::Event => "Give this event a title.".into(),
                    QuickCaptureMode::Note => "Write something to capture.".into(),
                });
            }
            return false;
        }
        let before = self.begin_change();
        let message = match mode {
            QuickCaptureMode::Note => {
                let id = self.store.add_note(now, raw, "");
                if let Some(note) = self.store.note(id).cloned() {
                    self.note_drafts.insert(id, NoteDraft::from_note(&note));
                }
                self.commit_change("quick page", before);
                "Page added"
            }
            QuickCaptureMode::Todo => {
                let id = self
                    .store
                    .add_todo_with_priority(parsed.title, Priority::Medium, now);
                let due_ms = (parsed.date.is_some() || parsed.time.is_some()).then(|| {
                    let date = parsed.date.unwrap_or(today);
                    let (hour, minute) = parsed.time.unwrap_or((9, 0));
                    local_datetime_ms(date, hour, minute)
                });
                if let Some(due) = due_ms
                    && let Some(todo) = self.store.todo_mut(id)
                {
                    todo.due_ms = Some(due);
                    todo.reminded_for_ms = None;
                }
                self.commit_change("quick to-do", before);
                "To-do added"
            }
            QuickCaptureMode::Event => {
                let all_day = parsed.date.is_some() && parsed.time.is_none();
                let (start_ms, end_ms) = if all_day {
                    let date = parsed.date.unwrap_or(today);
                    (
                        local_midnight_ms(date),
                        local_midnight_ms(date + chrono::Duration::days(1)),
                    )
                } else {
                    let date = parsed.date.unwrap_or(today);
                    let (hour, minute) = parsed.time.unwrap_or((9, 0));
                    let start = local_datetime_ms(date, hour, minute);
                    (start, start + 3_600_000)
                };
                self.store.add_event(CalendarEvent {
                    id: 0,
                    title: parsed.title,
                    notes: String::new(),
                    location: String::new(),
                    start_ms,
                    end_ms,
                    all_day,
                    repeat: CalendarRepeat::None,
                    reminder_offset_min: Some(10),
                    color: CalendarColor::Blue,
                    created_ms: now,
                    updated_ms: now,
                    reminded_for_ms: None,
                    excluded_ms: Vec::new(),
                });
                self.commit_change("quick event", before);
                "Event added"
            }
        };
        self.quick_capture = None;
        self.touch();
        self.nudge_sync();
        self.toast(message);
        true
    }

    // ----- command palette ---------------------------------------------------

    pub fn open_command_palette(&mut self, tx: &mut Tx) {
        self.command_palette = Some(crate::palette::CommandPalette::new());
        self.note_menu_open = false;
        self.shared.people_open = false;
        self.social.notifications_open = false;
        tx.focus("command-palette-input", true);
    }

    pub fn close_command_palette(&mut self) {
        self.command_palette = None;
    }

    pub fn command_palette_reset_selection(&mut self) {
        if let Some(palette) = self.command_palette.as_mut() {
            palette.selected = 0;
        }
    }

    pub fn move_command_palette_selection(&mut self, delta: i32) {
        let len = crate::palette::entries(self).len();
        let Some(palette) = self.command_palette.as_mut() else {
            return;
        };
        if len == 0 {
            palette.selected = 0;
            return;
        }
        let current = palette.selected.min(len - 1) as i32;
        palette.selected = (current + delta).rem_euclid(len as i32) as usize;
    }

    pub fn handle_command_palette_key(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        match ev.key {
            rune::Key::Escape => {
                self.close_command_palette();
                true
            }
            rune::Key::Up => {
                self.move_command_palette_selection(-1);
                true
            }
            rune::Key::Down => {
                self.move_command_palette_selection(1);
                true
            }
            rune::Key::Enter => {
                self.run_command_palette_selected(tx);
                true
            }
            _ => false,
        }
    }

    pub fn run_command_palette_selected(&mut self, tx: &mut Tx) {
        let selected = self
            .command_palette
            .as_ref()
            .map(|palette| palette.selected)
            .unwrap_or(0);
        self.run_command_palette_entry(selected, tx);
    }

    pub fn run_command_palette_entry(&mut self, index: usize, tx: &mut Tx) {
        let action = crate::palette::entries(self)
            .get(index)
            .map(|entry| entry.action.clone());
        let Some(action) = action else {
            return;
        };
        self.command_palette = None;
        self.run_palette_action(action, tx);
    }

    fn run_palette_action(&mut self, action: crate::palette::PaletteAction, tx: &mut Tx) {
        use crate::palette::PaletteAction;
        match action {
            PaletteAction::NewNote => self.new_note(tx),
            PaletteAction::NewTodo => {
                self.set_section(Section::Todos);
                self.todo_filter = TodoFilter::Active;
                tx.focus("todo-input", false);
            }
            PaletteAction::NewEvent => {
                self.set_section(Section::Calendar);
                self.open_new_event(tx);
            }
            PaletteAction::NewAlarm => {
                self.set_section(Section::Alarms);
                self.open_new_alarm();
            }
            PaletteAction::QuickCapture => self.open_quick_capture(tx),
            PaletteAction::GoNotes => self.set_section(Section::Notes),
            PaletteAction::GoTodos => self.set_section(Section::Todos),
            PaletteAction::GoCalendar => self.set_section(Section::Calendar),
            PaletteAction::GoAlarms => self.set_section(Section::Alarms),
            PaletteAction::GoReleases => self.set_section(Section::Releases),
            PaletteAction::OpenSettings => self.open_settings(),
            PaletteAction::OpenAccount => self.open_account(),
            PaletteAction::ToggleTheme => self.cycle_theme_tx(tx),
            PaletteAction::OpenNote(id) => self.select_note(id, tx),
            PaletteAction::OpenTodo(id) => {
                let done = self.store.todo(id).is_some_and(|todo| todo.done);
                self.set_section(Section::Todos);
                self.todo_filter = if done {
                    TodoFilter::Completed
                } else {
                    TodoFilter::Active
                };
                self.begin_todo_edit(id, tx);
            }
            PaletteAction::OpenEvent(id) => {
                self.set_section(Section::Calendar);
                if let Some(event) = self.store.event(id).cloned() {
                    let date = crate::model::local_date_of(event.start_ms);
                    self.calendar.year = chrono::Datelike::year(&date);
                    self.calendar.month = chrono::Datelike::month(&date);
                    self.calendar.selected_date = date;
                }
                self.open_edit_event(id, tx);
            }
            PaletteAction::OpenAlarm(id) => {
                self.set_section(Section::Alarms);
                self.open_edit_alarm(id);
            }
        }
    }

    // ----- keyboard shortcuts ------------------------------------------------

    pub fn handle_shortcut(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        if ev.is_command('k') && !ev.mods.alt {
            if self.command_palette.is_some() {
                self.close_command_palette();
                return true;
            }
            if self.quick_capture.is_none()
                && self.ring.is_none()
                && !self.settings_open
                && self.calendar.scope_prompt.is_none()
                && !self
                    .alarm_editor
                    .as_ref()
                    .is_some_and(|ed| ed.calendar_open)
                && self.group_editor.is_none()
                && self.group_picker.is_none()
                && self.shared.dialog.is_none()
                && self.calendar.editor.is_none()
                && self.calendar.day_date.is_none()
            {
                self.open_command_palette(tx);
                return true;
            }
        }
        if ev.is_command('s') {
            if self.save_now() {
                self.toast("Saved");
            }
            return true;
        }
        if ev.is_command('f')
            && !ev.mods.shift
            && !ev.mods.alt
            && self.section == Section::Notes
            && !self.trash_open
            && (self.selected_note.is_some() || self.selected_shared.is_some())
            && self.ring.is_none()
            && !self.settings_open
            && self.command_palette.is_none()
            && self.quick_capture.is_none()
            && self.alarm_editor.is_none()
            && self.group_editor.is_none()
            && self.group_picker.is_none()
            && self.shared.dialog.is_none()
            && !self.shared.people_open
            && self.calendar.editor.is_none()
        {
            self.open_find(tx);
            return true;
        }
        if ev.is_command(' ') && ev.mods.shift {
            if self.quick_capture.is_some() {
                self.close_quick_capture();
                return true;
            }
            if self.ring.is_none()
                && self.command_palette.is_none()
                && self.calendar.scope_prompt.is_none()
            {
                self.open_quick_capture(tx);
                return true;
            }
        }
        if self.handle_history_key(ev, tx) {
            return true;
        }
        // Navigation and creation shortcuts stay behind modals and a ringing alarm.
        if self.ring.is_some()
            || self.settings_open
            || self.calendar.scope_prompt.is_some()
            || self.alarm_editor.is_some()
            || self.group_editor.is_some()
            || self.group_picker.is_some()
            || self.shared.dialog.is_some()
            || self.shared.people_open
        {
            return false;
        }
        if self.find.is_some() && ev.mods.is_empty() && ev.key == rune::Key::Escape {
            self.close_find(tx);
            return true;
        }
        // Double-click rearrange mode: arrows move the chosen sidebar row, Escape leaves.
        if self.sidebar_arrange.is_some() && ev.mods.is_empty() {
            if ev.key == rune::Key::Escape {
                self.sidebar_arrange = None;
                return true;
            }
            if ev.key == rune::Key::Up {
                self.move_arranged(-1);
                return true;
            }
            if ev.key == rune::Key::Down {
                self.move_arranged(1);
                return true;
            }
        }
        // Preview ↔ Edit from anywhere in Notes (the body editor also handles this key itself so
        // the focused text field does not swallow it).
        if ev.is_command('p')
            && ev.mods.shift
            && !ev.mods.alt
            && self.section == Section::Notes
            && (self.selected_note.is_some() || self.selected_shared.is_some())
        {
            let next = !self.note_preview;
            self.set_note_preview(next, tx);
            return true;
        }
        if ev.is_command('1') {
            self.set_section(Section::Notes);
            return true;
        }
        if ev.is_command('2') {
            self.set_section(Section::Todos);
            return true;
        }
        if ev.is_command('3') {
            self.set_section(Section::Calendar);
            return true;
        }
        if ev.is_command('4') {
            self.set_section(Section::Alarms);
            return true;
        }
        if ev.is_command('5') {
            self.set_section(Section::Releases);
            return true;
        }
        if ev.is_command('n') {
            self.new_in_section(tx);
            return true;
        }
        false
    }

    /// Alarms in display order for the Alarms page.
    pub fn alarms_in_order(&self, now_ms: i64) -> Vec<&Alarm> {
        alarm::alarms_in_display_order(&self.store.alarms, now_ms, &Local)
    }

    pub fn next_ring(&self, alarm: &Alarm, now_ms: i64) -> Option<i64> {
        alarm::next_ring_ms(alarm, now_ms, &Local)
    }

    pub fn soonest_alarm(&self, now_ms: i64) -> Option<(i64, &Alarm)> {
        self.store
            .alarms
            .iter()
            .filter_map(|a| alarm::next_ring_ms(a, now_ms, &Local).map(|at| (at, a)))
            .min_by_key(|(at, a)| (*at, a.id))
    }

    pub fn current_hour_minute(&self, now_ms: i64) -> (u8, u8) {
        match Local.timestamp_millis_opt(now_ms).single() {
            Some(dt) => (dt.hour() as u8, dt.minute() as u8),
            None => (0, 0),
        }
    }

    pub fn weekday_index(&self, now_ms: i64) -> u32 {
        Local
            .timestamp_millis_opt(now_ms)
            .single()
            .map(|d| d.weekday().num_days_from_monday())
            .unwrap_or(0)
    }
}

/// Parses a 24-hour `HH:MM` time (leading zero optional on the hour; minutes need two digits).
pub fn parse_time_hm(input: &str) -> Option<(u8, u8)> {
    let t = input.trim();
    let (h, m) = t.split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 {
        return None;
    }
    if !h.bytes().all(|b| b.is_ascii_digit()) || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hour: u8 = h.parse().ok()?;
    let minute: u8 = m.parse().ok()?;
    (hour < 24 && minute < 60).then_some((hour, minute))
}

fn valid_minute_prefix(digits: &str) -> Option<&str> {
    let bytes = digits.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    if bytes[0] > b'5' {
        return None;
    }
    Some(&digits[..digits.len().min(2)])
}

/// Shapes typed time-field text into a safe partial 24-hour time:
/// - keeps only ASCII digits and a colon (letters/symbols/spaces are ignored),
/// - auto-inserts the colon for digit-only typing (`90000` → `9:00`, `11564` → `11:56`),
/// - caps the result at `HH:MM` (or `H:MM`) and never lets hour exceed 23 or minute exceed 59,
/// - preserves an explicit colon and leading-zero-optional hours (`7:30`, `09:30`).
///
/// Programmatic values (for example tests or old data) are validated separately by
/// [`parse_time_hm`] on save; this helper is meant for live `on_input_change` shaping.
pub fn sanitize_time_input(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|ch| ch.is_ascii_digit() || *ch == ':')
        .collect();
    if cleaned.is_empty() {
        return String::new();
    }
    if let Some((hour_part, minute_part)) = cleaned.split_once(':') {
        let hour_digits: String = hour_part
            .chars()
            .filter(char::is_ascii_digit)
            .take(2)
            .collect();
        if hour_digits.is_empty() {
            return String::new();
        }
        let bytes = hour_digits.as_bytes();
        let hour = if bytes.len() == 1 {
            hour_digits
        } else {
            let two = (bytes[0] - b'0') * 10 + (bytes[1] - b'0');
            if two <= 23 {
                hour_digits
            } else {
                // Ignore an out-of-range second hour digit, e.g. `25:00` becomes `2:00`.
                (bytes[0] as char).to_string()
            }
        };
        let minute_digits: String = minute_part
            .chars()
            .filter(char::is_ascii_digit)
            .take(2)
            .collect();
        match valid_minute_prefix(&minute_digits) {
            Some(minute) => format!("{hour}:{minute}"),
            None => format!("{hour}:"),
        }
    } else {
        let digits: String = cleaned
            .chars()
            .filter(char::is_ascii_digit)
            .take(4)
            .collect();
        if digits.is_empty() {
            return String::new();
        }
        let bytes = digits.as_bytes();
        let (hour, rest) = if bytes[0] >= b'3' {
            // Single-digit hours 3–9 are accepted directly (e.g. `900` → `9:00`).
            (digits[..1].to_string(), &digits[1..])
        } else if bytes.len() >= 2 {
            let two = (bytes[0] - b'0') * 10 + (bytes[1] - b'0');
            if two <= 23 {
                (digits[..2].to_string(), &digits[2..])
            } else if bytes[0] == b'2' && bytes[1] <= b'5' {
                // `24`–`25` read naturally as 2:4 / 2:5 while typing `250` -> `2:50`.
                ("2".to_string(), &digits[1..])
            } else {
                // An impossible second hour digit (e.g. `26`) is ignored.
                ("2".to_string(), "")
            }
        } else {
            return digits;
        };
        let minute_digits: String = rest.chars().take(2).collect();
        match valid_minute_prefix(&minute_digits) {
            Some(minute) => format!("{hour}:{minute}"),
            None => hour,
        }
    }
}

/// Local calendar day of `now_ms`.
pub fn today_local(now_ms: i64) -> NaiveDate {
    Local
        .timestamp_millis_opt(now_ms)
        .single()
        .map(|dt| dt.date_naive())
        .unwrap_or_else(|| Local::now().date_naive())
}

/// Default calendar date for a new one-shot alarm at `hour:minute`: today when that moment is
/// still ahead, otherwise tomorrow.
pub fn default_once_date(now_ms: i64, hour: u8, minute: u8) -> NaiveDate {
    match Local.timestamp_millis_opt(now_ms).single() {
        Some(dt) => {
            let today = dt.date_naive();
            let ahead = today
                .and_hms_opt(hour as u32, minute as u32, 0)
                .is_some_and(|candidate| candidate > dt.naive_local());
            if ahead {
                today
            } else {
                today.succ_opt().unwrap_or(today)
            }
        }
        None => NaiveDate::from_ymd_opt(1970, 1, 1).unwrap_or_default(),
    }
}

/// Shifts a `(year, month)` pair by `delta` months, wrapping across years.
pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month.clamp(1, 12) as i32 - 1) + delta;
    (total.div_euclid(12), total.rem_euclid(12) as u32 + 1)
}

/// Default time for a new alarm: the next five-minute mark at least five minutes ahead, local.
pub fn default_new_alarm_time(now_ms: i64) -> (u8, u8) {
    let target = now_ms + 5 * 60_000;
    let mins = target.div_euclid(60_000);
    let rounded = (mins + 4).div_euclid(5) * 5;
    match Local.timestamp_millis_opt(rounded * 60_000).single() {
        Some(dt) => (dt.hour() as u8, dt.minute() as u8),
        None => (8, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_time_accepts_valid_24h_times_only() {
        assert_eq!(parse_time_hm("07:30"), Some((7, 30)));
        assert_eq!(parse_time_hm("7:05"), Some((7, 5)));
        assert_eq!(parse_time_hm("7:5"), None);
        assert_eq!(parse_time_hm("9:30"), Some((9, 30)));
        assert_eq!(parse_time_hm(" 23:59 "), Some((23, 59)));
        assert_eq!(parse_time_hm("00:00"), Some((0, 0)));
        assert_eq!(parse_time_hm("24:00"), None);
        assert_eq!(parse_time_hm("12:60"), None);
        assert_eq!(parse_time_hm("123:00"), None);
        assert_eq!(parse_time_hm("-1:00"), None);
        assert_eq!(parse_time_hm("ab:cd"), None);
        assert_eq!(parse_time_hm("0730"), None);
        assert_eq!(parse_time_hm(""), None);
    }

    #[test]
    fn time_input_guard_shapes_and_caps_typed_values() {
        assert_eq!(sanitize_time_input(""), "");
        assert_eq!(sanitize_time_input("abc"), "");
        assert_eq!(sanitize_time_input("9"), "9");
        assert_eq!(sanitize_time_input("09"), "09");
        assert_eq!(sanitize_time_input("093"), "09:3");
        assert_eq!(sanitize_time_input("0930"), "09:30");
        assert_eq!(sanitize_time_input("930"), "9:30");
        assert_eq!(sanitize_time_input("90000"), "9:00");
        assert_eq!(sanitize_time_input("11564"), "11:56");
        assert_eq!(sanitize_time_input("7:30"), "7:30");
        assert_eq!(sanitize_time_input("09:30"), "09:30");
        assert_eq!(sanitize_time_input(" 9:30 AM"), "9:30");
        assert_eq!(sanitize_time_input("12a:3b4"), "12:34");
        assert_eq!(sanitize_time_input("12:345"), "12:34");
        assert_eq!(sanitize_time_input("09:75"), "09:");
        assert_eq!(sanitize_time_input("12:60"), "12:");
        assert_eq!(sanitize_time_input("25:00"), "2:00");
        assert_eq!(sanitize_time_input("250"), "2:50");
        assert_eq!(sanitize_time_input("24:00"), "2:00");
        assert_eq!(sanitize_time_input("269"), "2");
        assert_eq!(sanitize_time_input(":"), "");
        for sample in [
            "9", "09", "093", "0930", "930", "90000", "11564", "7:30", "09:30", " 9:30 AM",
            "12a:3b4", "12:345", "09:75", "12:60", "25:00", "250", "24:00", "269", ":",
        ] {
            let shaped = sanitize_time_input(sample);
            assert!(
                shaped.len() <= 5,
                "shaped {sample:?} -> {shaped:?} too long"
            );
            if !shaped.is_empty() {
                assert!(
                    shaped.chars().all(|c| c.is_ascii_digit() || c == ':'),
                    "unexpected chars in {shaped:?}"
                );
                assert!(shaped.chars().filter(|c| *c == ':').count() <= 1);
            }
        }
    }

    #[test]
    fn default_new_alarm_time_rounds_up_to_five_minutes() {
        let base = demo_now_ms();
        let (h, m) = default_new_alarm_time(base);
        assert_eq!((h, m), (8, 35), "08:30:30 + 5 min rounds to 08:35");
        // Any time produces a valid clock time.
        for offset in [0, 1, 60_000, 3_600_000, 23 * 3_600_000 + 59 * 60_000] {
            let (h, m) = default_new_alarm_time(base + offset);
            assert!(h < 24 && m < 60 && m % 5 == 0);
        }
    }

    #[test]
    fn demo_state_is_deterministic_and_starts_on_the_welcome_note() {
        let s = State::demo();
        assert_eq!(s.fixture_now_ms, Some(demo_now_ms()));
        assert!(s.storage.is_none() && s.silent_audio);
        assert_eq!(s.section, Section::Notes);
        assert_eq!(s.selected_note, Some(1));
        assert!(s.note_draft(1).is_some());
        assert_eq!(s.visible_notes().len(), s.store.notes.len());
        assert!(s.ring.is_none() && s.alarm_editor.is_none());
    }

    #[test]
    fn new_note_writes_drafts_into_the_store() {
        let mut s = State::demo();
        let before = s.store.notes.len();
        // Simulate what the editor's TextEdit buffers contain after typing.
        let id = s.store.add_note(s.now_ms(), "", "");
        s.note_drafts
            .insert(id, NoteDraft::from_note(s.store.note(id).unwrap()));
        s.note_drafts
            .get_mut(&id)
            .unwrap()
            .title
            .replace_text("Groceries");
        s.note_drafts
            .get_mut(&id)
            .unwrap()
            .body
            .replace_text("- milk\n- eggs");
        assert!(s.sync_drafts(s.now_ms(), 0.0));
        let note = s.store.note(id).unwrap();
        assert_eq!(note.title, "Groceries");
        assert_eq!(note.body, "- milk\n- eggs");
        assert_eq!(s.store.notes.len(), before + 1);
        assert!(
            !s.sync_drafts(s.now_ms(), 0.0),
            "second sync changes nothing"
        );
    }

    #[test]
    fn deleting_the_selected_note_selects_the_next_one() {
        let mut s = State::demo();
        let selected = s.selected_note.unwrap();
        let expected = s
            .store
            .notes_in_sidebar_order()
            .into_iter()
            .find(|n| n.id != selected)
            .map(|n| n.id);
        s.delete_note(selected);
        assert!(s.store.note(selected).unwrap().is_trashed());
        assert!(!s.note_drafts.contains_key(&selected));
        assert_eq!(s.selected_note, expected);
        assert!(s.dirty && s.storage.is_none());
        // Deleting everything leaves no selection.
        let ids: Vec<u64> = s.store.notes.iter().map(|n| n.id).collect();
        for id in ids {
            s.delete_note(id);
        }
        assert_eq!(s.selected_note, None);
    }

    #[test]
    fn pinning_moves_a_note_to_the_top_of_the_sidebar() {
        let mut s = State::demo();
        let target = s.store.notes[2].id; // Reading list, unpinned
        s.toggle_pin(target);
        assert!(s.store.note(target).unwrap().pinned);
        let pinned_ids: Vec<u64> = s
            .visible_notes()
            .iter()
            .filter(|n| n.pinned)
            .map(|n| n.id)
            .collect();
        assert!(pinned_ids.contains(&target));
        assert!(s.visible_notes()[0].pinned);
    }

    #[test]
    fn note_search_matches_title_and_body_case_insensitively() {
        let mut s = State::demo();
        s.note_search.replace_text("KYOTO");
        let hits = s.visible_notes();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Kyoto trip");
        s.note_search.replace_text("Edsger");
        let hits = s.visible_notes();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Reading list");
        s.note_search.replace_text("zzz-no-match");
        assert!(s.visible_notes().is_empty());
    }

    #[test]
    fn todo_add_complete_vanish_and_clear() {
        let mut s = State::demo();
        assert_eq!(s.todo_filter, TodoFilter::Active);
        let start_active = s.store.active_todo_count();
        let active_ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        // Priority sort by default: Critical, High, Medium, Medium, Low.
        assert_eq!(active_ids, vec![6, 7, 10, 12, 9]);
        assert!(
            s.visible_todos().iter().all(|t| !t.done),
            "completed items are hidden from Active"
        );

        let id = s
            .store
            .add_todo_with_priority("Water the plants", Priority::High, s.now_ms());
        assert_eq!(s.store.todo(id).unwrap().title, "Water the plants");
        assert_eq!(s.store.todo(id).unwrap().priority, Priority::High);
        assert_eq!(s.store.active_todo_count(), start_active + 1);
        let active_ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert_eq!(
            active_ids,
            vec![6, 7, id, 10, 12, 9],
            "High tasks follow Critical, in store order"
        );

        // Completing removes it from Active and moves it into Completed.
        assert!(s.store.toggle_todo(id, s.now_ms()));
        let active_ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert!(
            !active_ids.contains(&id),
            "completed to-do vanishes from Active"
        );
        s.todo_filter = TodoFilter::Completed;
        let completed_ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert_eq!(
            completed_ids,
            vec![id, 8, 11],
            "High completion sorts first in Completed"
        );
        assert!(s.visible_todos().iter().all(|t| t.done));

        // Inline editing updates the title through the draft sync.
        s.todo_edit = Some((id, TextEdit::new("Water all the plants")));
        assert!(s.sync_todo_edit());
        assert_eq!(s.store.todo(id).unwrap().title, "Water all the plants");
        s.commit_todo_edit();
        assert!(s.todo_edit.is_none());

        // Clearing completed removes every done item.
        let done_before = s.store.completed_todo_count();
        assert!(done_before >= 3);
        s.clear_completed();
        assert_eq!(s.store.completed_todo_count(), 0);
        assert!(s.store.todo(id).is_none());
    }

    #[test]
    fn todo_priority_cycle_sort_modes_and_manual_reorder() {
        let mut s = State::demo();
        assert_eq!(s.store.settings.todo_sort, TodoSort::Priority);
        // Cycle the add-row priority: Medium → High → Critical → Low → Medium.
        assert_eq!(s.todo_new_priority, Priority::Medium);
        s.cycle_new_todo_priority();
        assert_eq!(s.todo_new_priority, Priority::High);
        s.cycle_new_todo_priority();
        assert_eq!(s.todo_new_priority, Priority::Critical);
        s.cycle_new_todo_priority();
        assert_eq!(s.todo_new_priority, Priority::Low);
        s.cycle_new_todo_priority();
        assert_eq!(s.todo_new_priority, Priority::Medium);

        // Cycling an existing to-do's priority re-sorts the Priority view immediately.
        s.cycle_todo_priority(9); // Buy coffee beans: Low → Medium
        assert_eq!(s.store.todo(9).unwrap().priority, Priority::Medium);
        let ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![6, 7, 9, 10, 12], "ties keep manual order");
        s.cycle_todo_priority(12); // Try the Preview toggle: Medium → High
        let ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![6, 7, 12, 9, 10]);

        // Manual sort follows the store order; move_todo swaps neighbours among visible rows.
        s.set_todo_sort(TodoSort::Manual);
        let ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![6, 7, 9, 10, 12]);
        s.move_todo(6, 1);
        let ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![7, 6, 9, 10, 12]);
        s.move_todo(7, -1); // already at the top: no-op
        let ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![7, 6, 9, 10, 12]);
        s.move_todo(12, -1); // swaps with the visible item above (10), skipping completed rows
        let ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![7, 6, 9, 12, 10]);
        let store_order: Vec<u64> = s.store.todos.iter().map(|t| t.id).collect();
        assert_eq!(store_order, vec![7, 6, 8, 9, 12, 11, 10]);

        // Back to Priority sort: independent of manual order.
        s.set_todo_sort(TodoSort::Priority);
        let ids: Vec<u64> = s.visible_todos().iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![6, 7, 12, 9, 10]);
        assert!(s.dirty);
    }

    #[test]
    fn alarm_editor_steps_wrap_midnight_and_save_validates() {
        let mut s = State::demo();
        s.open_new_alarm();
        let ed = s.alarm_editor.as_ref().unwrap();
        assert_eq!((ed.hour, ed.minute), (8, 35));
        assert_eq!(ed.time_buf.text, "08:35");
        assert_eq!(ed.priority, Priority::Medium);
        assert!(ed.repeat.once());

        s.alarm_edit_step(30);
        assert_eq!(s.alarm_editor.as_ref().unwrap().time_buf.text, "09:05");
        s.alarm_edit_step(-24 * 60 - 30);
        assert_eq!(s.alarm_editor.as_ref().unwrap().time_buf.text, "08:35");

        // Invalid typed time keeps the editor open with an error.
        s.alarm_editor
            .as_mut()
            .unwrap()
            .time_buf
            .replace_text("25:99");
        assert!(!s.save_alarm_editor());
        let ed = s.alarm_editor.as_ref().unwrap();
        assert!(ed.error.is_some());
        assert_eq!(ed.time_buf.text, "25:99");

        // Fixing it and saving creates an enabled alarm with the chosen fields.
        s.alarm_editor
            .as_mut()
            .unwrap()
            .time_buf
            .replace_text("06:45");
        s.alarm_editor
            .as_mut()
            .unwrap()
            .label
            .replace_text("  Sunrise run ");
        s.alarm_edit_set_priority(Priority::High);
        s.alarm_edit_toggle_day(Weekday::Mon);
        s.alarm_edit_toggle_day(Weekday::Wed);
        let before = s.store.alarms.len();
        assert!(s.save_alarm_editor());
        assert!(s.alarm_editor.is_none());
        assert_eq!(s.store.alarms.len(), before + 1);
        let new = s.store.alarms.last().unwrap();
        assert_eq!(new.label, "Sunrise run");
        assert_eq!((new.hour, new.minute), (6, 45));
        assert_eq!(new.priority, Priority::High);
        assert!(!new.repeat.once() && new.repeat.has(Weekday::Mon) && new.repeat.has(Weekday::Wed));
        assert!(new.enabled);
        assert!(s.handled.contains_key(&new.id));
    }

    #[test]
    fn one_shot_alarm_uses_calendar_date_and_rejects_past() {
        let mut s = State::demo();
        let today = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let tomorrow = NaiveDate::from_ymd_opt(2026, 12, 26).unwrap();
        assert_eq!(today_local(s.now_ms()), today);
        assert_eq!(default_once_date(s.now_ms(), 8, 35), today);
        assert_eq!(default_once_date(s.now_ms(), 8, 0), tomorrow);
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2027, 1, -1), (2026, 12));
        assert_eq!(shift_month(2026, 12, 14), (2028, 2));

        s.open_new_alarm();
        let ed = s.alarm_editor.as_ref().unwrap();
        assert_eq!(
            ed.date, today,
            "08:35 is still ahead of 08:30, so today is the default"
        );
        assert!(!ed.calendar_open);
        assert_eq!((ed.calendar_year, ed.calendar_month), (2026, 12));

        // A time earlier today makes the one-shot date/time lie in the past: rejected.
        s.alarm_editor
            .as_mut()
            .unwrap()
            .time_buf
            .replace_text("07:00");
        assert!(!s.save_alarm_editor());
        assert!(
            s.alarm_editor
                .as_ref()
                .unwrap()
                .error
                .as_deref()
                .unwrap_or("")
                .contains("future")
        );
        assert_eq!(s.store.alarms.len(), 5, "nothing was saved");

        // Calendar navigation and picking a future date.
        s.alarm_edit_toggle_calendar();
        assert!(s.alarm_editor.as_ref().unwrap().calendar_open);
        s.alarm_edit_calendar_step(1);
        {
            let ed = s.alarm_editor.as_ref().unwrap();
            assert_eq!((ed.calendar_year, ed.calendar_month), (2027, 1));
        }
        s.alarm_edit_calendar_step(-1);
        let picked = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        s.alarm_edit_pick_date(picked);
        {
            let ed = s.alarm_editor.as_ref().unwrap();
            assert_eq!(ed.date, picked);
            assert!(!ed.calendar_open);
            assert!(ed.error.is_none());
            assert_eq!((ed.calendar_year, ed.calendar_month), (2026, 12));
        }
        s.alarm_editor
            .as_mut()
            .unwrap()
            .time_buf
            .replace_text("09:30");
        s.alarm_editor
            .as_mut()
            .unwrap()
            .label
            .replace_text("Dentist");
        let before = s.store.alarms.len();
        assert!(s.save_alarm_editor());
        assert_eq!(s.store.alarms.len(), before + 1);
        let new = s.store.alarms.last().unwrap().clone();
        assert_eq!(new.once_date, Some(picked));
        assert!(new.repeat.once());
        assert_eq!(new.label, "Dentist");
        assert!(new.enabled, "saved alarms are enabled");

        // Its next ring is the chosen date at 09:30, not today or tomorrow.
        let now = s.now_ms();
        let next = s.next_ring(&new, now).expect("next ring");
        let dt = Local.timestamp_millis_opt(next).single().unwrap();
        assert_eq!(dt.date_naive(), picked);
        assert_eq!((dt.hour(), dt.minute()), (9, 30));

        // Editing pre-fills the chosen calendar date. Switching to a weekly repeat keeps the date
        // as the schedule's start date (Tue Dec 29 is the first matching weekday after Dec 28).
        s.open_edit_alarm(new.id);
        assert_eq!(s.alarm_editor.as_ref().unwrap().date, picked);
        s.alarm_edit_toggle_day(Weekday::Tue);
        assert!(s.save_alarm_editor());
        let edited = s.store.alarm(new.id).unwrap();
        assert_eq!(
            edited.once_date,
            Some(picked),
            "date becomes the repeating start date"
        );
        assert!(edited.repeat.has(Weekday::Tue));
        let next = s.next_ring(edited, now).expect("weekly next ring");
        let dt = Local.timestamp_millis_opt(next).single().unwrap();
        assert_eq!(
            dt.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 29).unwrap()
        );
        assert_eq!((dt.hour(), dt.minute()), (9, 30));
        s.open_edit_alarm(new.id);
        assert_eq!(s.alarm_editor.as_ref().unwrap().date, picked);
        // Moving the start date into the future delays the weekly schedule accordingly.
        let later = NaiveDate::from_ymd_opt(2027, 1, 5).unwrap();
        s.alarm_edit_pick_date(later);
        assert!(s.save_alarm_editor());
        let edited = s.store.alarm(new.id).unwrap();
        assert_eq!(edited.once_date, Some(later));
        let next = s
            .next_ring(edited, now)
            .expect("weekly next ring after new start");
        let dt = Local.timestamp_millis_opt(next).single().unwrap();
        assert_eq!(
            dt.date_naive(),
            later,
            "Tuesday Jan 5 2027 is the first ring"
        );
    }

    #[test]
    fn alarm_editor_monthly_repeat_saves_and_round_trips() {
        let mut s = State::demo();
        s.open_new_alarm();
        s.alarm_edit_set_monthly();
        assert_eq!(s.alarm_editor.as_ref().unwrap().monthly_day, Some(25));
        assert!(s.alarm_editor.as_ref().unwrap().repeat.once());
        s.alarm_edit_step_monthly_day(6);
        assert_eq!(s.alarm_editor.as_ref().unwrap().monthly_day, Some(31));
        s.alarm_edit_step_monthly_day(1);
        assert_eq!(s.alarm_editor.as_ref().unwrap().monthly_day, Some(1));
        s.alarm_edit_step_monthly_day(-1);
        assert_eq!(s.alarm_editor.as_ref().unwrap().monthly_day, Some(31));
        s.alarm_edit_set_monthly_day(31);
        {
            let ed = s.alarm_editor.as_mut().unwrap();
            ed.time_buf.replace_text("09:00");
            ed.label.replace_text("Pay rent");
        }
        assert!(s.save_alarm_editor());
        let saved = s.store.alarms.last().unwrap().clone();
        assert_eq!(saved.monthly_day, Some(31));
        assert!(saved.repeat.once());
        assert!(saved.is_monthly() && !saved.is_once());
        assert_eq!(saved.repeat_label(), "Monthly on the 31st");
        assert_eq!(
            saved.once_date,
            Some(NaiveDate::from_ymd_opt(2026, 12, 25).unwrap())
        );
        let next = s.next_ring(&saved, s.now_ms()).expect("monthly next ring");
        let dt = Local.timestamp_millis_opt(next).single().unwrap();
        assert_eq!(
            dt.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        );
        assert_eq!((dt.hour(), dt.minute()), (9, 0));

        // Editing round-trips monthly_day; switching back to weekly clears it.
        s.open_edit_alarm(saved.id);
        assert_eq!(s.alarm_editor.as_ref().unwrap().monthly_day, Some(31));
        s.alarm_edit_toggle_day(Weekday::Tue);
        assert_eq!(s.alarm_editor.as_ref().unwrap().monthly_day, None);
        assert!(s.save_alarm_editor());
        let weekly = s.store.alarm(saved.id).unwrap();
        assert_eq!(weekly.monthly_day, None);
        assert!(weekly.repeat.has(Weekday::Tue));

        // Monthly alarms allow a past start date (only one-shot alarms require the future) and
        // picking a date while Monthly is active follows that date's day-of-month.
        s.open_edit_alarm(saved.id);
        s.alarm_edit_set_monthly_day(15);
        s.alarm_edit_pick_date(NaiveDate::from_ymd_opt(2025, 1, 1).unwrap());
        assert_eq!(s.alarm_editor.as_ref().unwrap().monthly_day, Some(1));
        assert!(s.save_alarm_editor());
        assert_eq!(s.store.alarm(saved.id).unwrap().monthly_day, Some(1));
    }

    #[test]
    fn alarm_editor_blank_label_defaults_and_editing_clears_snooze() {
        let mut s = State::demo();
        let target = s.store.alarms.iter().find(|a| a.enabled).unwrap().id;
        s.store.alarm_mut(target).unwrap().snooze_until_ms = Some(12_345);
        s.open_edit_alarm(target);
        let ed = s.alarm_editor.as_ref().unwrap();
        assert_eq!(ed.id, Some(target));
        assert_eq!(ed.label.text, s.store.alarm(target).unwrap().label);
        s.alarm_editor.as_mut().unwrap().label.replace_text("   ");
        assert!(s.save_alarm_editor());
        let alarm = s.store.alarm(target).unwrap();
        assert_eq!(alarm.label, "Alarm");
        assert_eq!(alarm.snooze_until_ms, None);
        // Editing a non-existent alarm does nothing.
        s.open_edit_alarm(999_999);
        assert!(s.alarm_editor.is_none());
    }

    #[test]
    fn theme_and_volume_settings_mutate_and_clamp() {
        let mut s = State::demo();
        assert_eq!(s.store.settings.theme, ThemePref::Dark);
        s.cycle_theme();
        assert_eq!(s.store.settings.theme, ThemePref::Light);
        s.cycle_theme();
        assert_eq!(s.store.settings.theme, ThemePref::System);
        assert!(s.dark(true));
        assert!(!s.dark(false));
        s.set_theme(ThemePref::Light);
        assert!(!s.dark(true));
        s.volume_step(25);
        assert_eq!(s.store.settings.volume, 95);
        s.volume_step(25);
        assert_eq!(s.store.settings.volume, 100);
        s.volume_step(-500);
        assert_eq!(s.store.settings.volume, 0);
        s.toggle_mute();
        assert!(s.store.settings.muted);
    }

    #[test]
    fn startup_preference_defaults_on_and_demo_toggles_stay_in_memory() {
        let mut s = State::demo();
        assert!(
            s.store.settings.open_at_startup,
            "startup launch is on by default"
        );
        assert!(s.autostart_error.is_none());
        // Demo/headless fixtures never touch the OS startup entries.
        s.reconcile_autostart();
        assert!(s.autostart_error.is_none());
        s.toggle_open_at_startup();
        assert!(!s.store.settings.open_at_startup);
        assert!(s.autostart_error.is_none());
        assert!(s.dirty);
        s.toggle_open_at_startup();
        assert!(s.store.settings.open_at_startup);
    }

    #[test]
    fn saving_in_demo_mode_marks_clean_without_touching_disk() {
        let mut s = State::demo();
        s.touch();
        assert!(s.save_now());
        assert!(!s.dirty);
        assert!(s.save_error.is_none());
        assert!(s.storage.is_none());
    }
}
