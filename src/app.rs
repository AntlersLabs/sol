//! Application state and behaviour for Sol: drafts, navigation, alarms, settings and persistence.
//! Views read this state; handlers mutate it through the methods here.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike, Weekday};
use rune::{AppHandle, CloseResponse, Image, ImageCache, LiveRegion, TextEdit, Tx, WakeKey, Waker};

use crate::alarm;
use crate::format::{self, FormatAction};
use crate::model::*;
use crate::sound::SoundEngine;
use crate::storage::Storage;
use crate::theme::resolve_dark;
use crate::tray::{self, TrayCommand};
use crate::updater::{self, UpdateInfo};

const WAKE_ALARM: WakeKey = WakeKey::new(1);
const WAKE_CLOCK: WakeKey = WakeKey::new(2);
const WAKE_RING_PUMP: WakeKey = WakeKey::new(3);
const WAKE_AUTOSAVE: WakeKey = WakeKey::new(4);
const WAKE_UPDATE: WakeKey = WakeKey::new(5);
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
    Alarms,
    /// Bundled release notes and author credits.
    Releases,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Notes,
        Section::Todos,
        Section::Alarms,
        Section::Releases,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Notes => "Notes",
            Section::Todos => "To-dos",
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
pub struct AlarmEditor {
    pub id: Option<u64>,
    pub hour: u8,
    pub minute: u8,
    pub time_buf: TextEdit,
    pub label: TextEdit,
    pub priority: Priority,
    pub repeat: Repeat,
    /// Chosen calendar date: the exact date for one-shot alarms, or the start date from which a
    /// repeating alarm's weekly schedule applies.
    pub date: NaiveDate,
    /// Whether the calendar popup is open.
    pub calendar_open: bool,
    /// Month currently shown in the calendar popup.
    pub calendar_year: i32,
    pub calendar_month: u32,
    /// Alarm group chosen in the editor (None = ungrouped).
    pub group_id: Option<u64>,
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
pub struct Ring {
    pub alarm_id: u64,
    pub priority: Priority,
    pub since_ms: i64,
}

pub struct State {
    pub store: Store,
    pub section: Section,

    // Notes
    pub selected_note: Option<u64>,
    pub note_drafts: HashMap<u64, NoteDraft>,
    pub note_search: TextEdit,
    pub note_preview: bool,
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

    // Alarms
    pub alarm_editor: Option<AlarmEditor>,
    pub ring: Option<Ring>,
    pub engine: SoundEngine,
    pub handled: HashMap<u64, i64>,
    pub session_start_ms: i64,

    // Branding & updates
    /// Embedded SOL logo, decoded once in `setup_images` (None before setup / in bare unit tests).
    pub logo: Option<Image>,
    pub image_cache: Option<ImageCache>,
    /// In-app updater state (checks GitHub Releases, downloads and installs updates).
    pub update: UpdateUi,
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
        let drafts = store
            .notes
            .iter()
            .map(|n| (n.id, NoteDraft::from_note(n)))
            .collect();
        let selected_note = store.notes_in_sidebar_order().first().map(|n| n.id);
        let section = match std::env::var("SOL_SECTION").ok().as_deref() {
            Some("todos") => Section::Todos,
            Some("alarms") => Section::Alarms,
            Some("releases") => Section::Releases,
            _ => Section::Notes,
        };
        State {
            store,
            section,
            selected_note,
            note_drafts: drafts,
            note_search: TextEdit::default(),
            note_preview: true,
            group_editor: None,
            group_picker: None,
            todo_new: TextEdit::default(),
            todo_new_priority: Priority::Medium,
            todo_new_group: None,
            todo_edit: None,
            todo_filter: TodoFilter::Active,
            alarm_editor: None,
            ring: None,
            engine: SoundEngine::new(),
            handled: HashMap::new(),
            session_start_ms: now,
            logo: None,
            image_cache: None,
            update: UpdateUi::default(),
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
                let label = self
                    .store
                    .alarm(ring.alarm_id)
                    .map(|a| a.label.trim().to_string())
                    .unwrap_or_default();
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
        let dir = self
            .update
            .download_dir
            .clone()
            .unwrap_or_else(updater::updates_dir);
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
                        self.update.downloaded = Some(path);
                        self.update.phase = UpdatePhase::Ready;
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

    // ----- clocks, theme, toasts -------------------------------------------

    pub fn now_ms(&self) -> i64 {
        self.fixture_now_ms.unwrap_or_else(current_unix_ms)
    }

    pub fn dark(&self, system_dark: bool) -> bool {
        resolve_dark(self.store.settings.theme, system_dark)
    }

    fn realtime(&self) -> bool {
        self.fixture_now_ms.is_none() && !rune::is_headless()
    }

    pub fn toast(&mut self, message: impl Into<String>) {
        let until = self.last_clock + TOAST_SECONDS;
        self.toast = Some((message.into(), until));
    }

    pub fn touch(&mut self) {
        self.dirty = true;
        self.save_error = None;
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

        if self.sync_drafts(now) {
            self.touch();
        }
        if self.sync_todo_edit() {
            self.touch();
        }
        if self.poll_updates() {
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
            let alive = self.store.alarm(ring.alarm_id).is_some();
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
        let soonest = alarm::soonest_ring(&self.store.alarms, now, &tz);
        let ticking = soonest.is_some_and(|at| at.saturating_sub(now) < 3_600_000);
        let second = now.div_euclid(1000);
        if second != self.last_second {
            self.last_second = second;
            if ticking {
                tx.animated();
                changed = true;
            }
        }
        let due = alarm::due_alarms(
            &self.store.alarms,
            &self.handled,
            self.session_start_ms,
            now,
            &tz,
        );
        if let Some(next) = due.first() {
            let ring = Ring {
                alarm_id: next.id,
                priority: next.priority,
                since_ms: now,
            };
            let label = if next.label.trim().is_empty() {
                "Alarm".to_string()
            } else {
                next.label.clone()
            };
            let priority = next.priority;
            self.ring = Some(ring);
            // An alarm should never go unseen: bring the window (and its ringing overlay) back
            // from the tray / taskbar, and send a best-effort desktop notification in real runs.
            self.open_window(None);
            if self.realtime() {
                let (hour, minute) = self.current_hour_minute(now);
                let title = format!("Sol alarm · {}", format_time_hm(hour, minute));
                let body = format!("{label} — {} priority", priority.label());
                tray::show_alarm_notification(&title, &body);
            }
            self.settings_open = false;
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
    fn sync_drafts(&mut self, now: i64) -> bool {
        let mut changed = false;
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
            self.todo_edit = None;
            self.alarm_editor = None;
            self.group_editor = None;
            self.group_picker = None;
        }
    }

    /// `Ctrl/Cmd+N`: create whatever the active section creates.
    pub fn new_in_section(&mut self, tx: &mut Tx) {
        match self.section {
            Section::Notes => self.new_note(tx),
            Section::Todos => tx.focus("todo-input", false),
            Section::Alarms => self.open_new_alarm(),
            Section::Releases => {}
        }
    }

    // ----- notes -------------------------------------------------------------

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
        self.selected_note = Some(id);
        self.section = Section::Notes;
        // Existing pages open in the formatted Preview; Edit is one click (or Ctrl+Shift+P) away.
        self.note_preview = true;
        self.alarm_editor = None;
        self.todo_edit = None;
        self.group_editor = None;
        self.group_picker = None;
        tx.instant();
    }

    pub fn new_note(&mut self, tx: &mut Tx) {
        let now = self.now_ms();
        let id = self.store.add_note(now, "", "");
        self.note_drafts.insert(
            id,
            NoteDraft::from_note(self.store.note(id).expect("new note")),
        );
        self.selected_note = Some(id);
        self.section = Section::Notes;
        self.note_preview = false;
        self.note_search.replace_text("");
        self.todo_edit = None;
        self.alarm_editor = None;
        self.group_editor = None;
        self.group_picker = None;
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
        let now = self.now_ms();
        let id = self.store.add_note(now, "", "");
        self.store.move_note_to_group(id, Some(group_id));
        self.store.set_page_group_collapsed(group_id, false);
        self.note_drafts.insert(
            id,
            NoteDraft::from_note(self.store.note(id).expect("new note")),
        );
        self.selected_note = Some(id);
        self.section = Section::Notes;
        self.note_preview = false;
        self.note_search.replace_text("");
        self.todo_edit = None;
        self.alarm_editor = None;
        self.group_editor = None;
        self.group_picker = None;
        self.touch();
        tx.focus("note-title", false);
        tx.announce(
            format!("New page created in {group_name}"),
            LiveRegion::Polite,
        );
    }

    /// Moves a page up (-1) or down (+1) within its group's visible order.
    pub fn move_note(&mut self, id: u64, delta: i32) {
        if self.store.move_note_in_group(id, delta) {
            self.touch();
        }
    }

    /// Moves a page group up (-1) or down (+1) among page groups.
    pub fn move_group(&mut self, id: u64, delta: i32) {
        self.move_group_of(GroupKind::Pages, id, delta);
    }

    pub fn move_group_of(&mut self, kind: GroupKind, id: u64, delta: i32) {
        if self.store.move_group(kind, id, delta) {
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
        if self.store.delete_group(kind, id) {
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
            self.touch();
            self.toast(format!("Group '{name}' deleted · {} kept", kind.plural()));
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
        match target {
            GroupPick::Page(note_id) => {
                if self.store.move_note_to_group(note_id, group) {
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
                if let Some(gid) = group {
                    self.store.set_group_collapsed(GroupKind::Todos, gid, false);
                }
                tx.focus("todo-input", false);
                let message = match group.and_then(|id| self.store.group(GroupKind::Todos, id)) {
                    Some(group) => format!("New to-dos go to '{}'", group.name),
                    None => "New to-dos stay ungrouped".to_string(),
                };
                self.toast(message);
            }
        }
    }

    /// Opens the New group dialog from the picker so the picked item moves into the new group.
    pub fn new_group_from_picker(&mut self, tx: &mut Tx) {
        let Some(target) = self.group_picker.take() else {
            return;
        };
        self.open_new_group_of(target.kind(), Some(target), tx);
    }

    pub fn delete_note(&mut self, id: u64) {
        let Some(removed) = self.store.delete_note(id) else {
            return;
        };
        self.note_drafts.remove(&id);
        if self.selected_note == Some(id) {
            self.selected_note = self.store.notes_in_sidebar_order().first().map(|n| n.id);
        }
        self.touch();
        let title = if removed.title.trim().is_empty() {
            "Untitled".to_string()
        } else {
            removed.title
        };
        self.toast(format!("Deleted \"{title}\""));
    }

    pub fn toggle_pin(&mut self, id: u64) {
        let Some(note) = self.store.note_mut(id) else {
            return;
        };
        note.pinned = !note.pinned;
        let pinned = note.pinned;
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
        self.note_preview = preview;
        if !preview && self.section == Section::Notes && self.selected_note.is_some() {
            tx.focus("note-body", false);
        }
    }

    /// Applies one of the formatting bar commands to the selected note's body draft.
    pub fn apply_format(&mut self, action: FormatAction, tx: &mut Tx) {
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
        self.todo_new.replace_text("");
        if self.todo_filter == TodoFilter::Completed {
            self.todo_filter = TodoFilter::Active;
        }
        self.touch();
        tx.focus("todo-input", false);
    }

    /// Ticking an active to-do moves it to Completed (it leaves the Active list); un-ticking a
    /// completed to-do sends it back to Active.
    pub fn toggle_todo(&mut self, id: u64) {
        let now = self.now_ms();
        self.store.toggle_todo(id, now);
        self.touch();
    }

    /// Cycles the priority used for the next added to-do: Medium → High → Critical → Low → …
    pub fn cycle_new_todo_priority(&mut self) {
        self.todo_new_priority = self.todo_new_priority.next();
    }

    /// Cycles an existing to-do's priority; Priority sort reorders the list immediately.
    pub fn cycle_todo_priority(&mut self, id: u64) {
        if let Some(priority) = self.store.cycle_todo_priority(id) {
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
        self.touch();
    }

    pub fn delete_todo(&mut self, id: u64) {
        if self.store.delete_todo(id).is_some() {
            if self
                .todo_edit
                .as_ref()
                .is_some_and(|(editing, _)| *editing == id)
            {
                self.todo_edit = None;
            }
            self.touch();
            self.toast("To-do deleted");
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
        let title = edit.text.trim().to_string();
        if title.is_empty() {
            if self.store.delete_todo(id).is_some() {
                self.touch();
            }
        } else if let Some(todo) = self.store.todo_mut(id)
            && todo.title != title
        {
            todo.title = title;
            self.touch();
        }
    }

    pub fn clear_completed(&mut self) {
        let removed = self.store.clear_completed();
        if removed > 0 {
            if let Some((id, _)) = &self.todo_edit
                && self.store.todo(*id).is_none()
            {
                self.todo_edit = None;
            }
            self.touch();
            self.toast(format!(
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
            label: TextEdit::default(),
            priority: Priority::Medium,
            repeat: Repeat::NONE,
            date,
            calendar_open: false,
            calendar_year: date.year(),
            calendar_month: date.month(),
            group_id,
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
            label: TextEdit::new(alarm.label.clone()),
            priority: alarm.priority,
            repeat: alarm.repeat,
            date,
            calendar_open: false,
            calendar_year: date.year(),
            calendar_month: date.month(),
            group_id: alarm.group_id,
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
        ed.error = None;
    }

    pub fn alarm_edit_set_priority(&mut self, priority: Priority) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.priority = priority;
        }
    }

    pub fn alarm_edit_toggle_day(&mut self, day: Weekday) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.repeat = ed.repeat.toggle(day);
        }
    }

    pub fn alarm_edit_set_repeat(&mut self, repeat: Repeat) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.repeat = repeat;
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

    /// Picks a date from the calendar: stores it on the editor and closes the popup.
    pub fn alarm_edit_pick_date(&mut self, date: NaiveDate) {
        if let Some(ed) = &mut self.alarm_editor {
            ed.date = date;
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
        let repeat = ed.repeat;
        // The calendar date is always meaningful: a one-shot alarm rings on exactly that date/time
        // (which must be in the future); a repeating alarm starts its weekly schedule on that date.
        if repeat.once() {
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
        let group_id = ed
            .group_id
            .filter(|gid| self.store.group(GroupKind::Alarms, *gid).is_some());
        let id = ed.id;
        match id {
            Some(id) => {
                if let Some(alarm) = self.store.alarm_mut(id) {
                    alarm.label = label;
                    alarm.hour = hour;
                    alarm.minute = minute;
                    alarm.priority = priority;
                    alarm.repeat = repeat;
                    alarm.once_date = once_date;
                    alarm.snooze_until_ms = None;
                    alarm.group_id = group_id;
                    self.handled.insert(id, now);
                }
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
        let now = self.now_ms();
        self.store.set_alarm_enabled(id, on);
        self.handled.insert(id, now);
        self.touch();
    }

    pub fn delete_alarm(&mut self, id: u64) {
        if self.store.delete_alarm(id).is_some() {
            self.handled.remove(&id);
            if self
                .alarm_editor
                .as_ref()
                .is_some_and(|ed| ed.id == Some(id))
            {
                self.alarm_editor = None;
            }
            self.touch();
            self.toast("Alarm deleted");
        }
    }

    // ----- ringing -----------------------------------------------------------

    pub fn ring_snooze(&mut self) {
        let Some(ring) = self.ring.take() else {
            return;
        };
        tray::close_alarm_notification();
        let now = self.now_ms();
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
        self.alarm_editor = None;
        self.todo_edit = None;
    }

    pub fn close_settings(&mut self) {
        self.settings_open = false;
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

    // ----- keyboard shortcuts ------------------------------------------------

    pub fn handle_shortcut(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        if ev.is_command('s') {
            if self.save_now() {
                self.toast("Saved");
            }
            return true;
        }
        // Navigation and creation shortcuts stay behind modals and a ringing alarm.
        if self.ring.is_some()
            || self.settings_open
            || self.alarm_editor.is_some()
            || self.group_editor.is_some()
            || self.group_picker.is_some()
        {
            return false;
        }
        // Preview ↔ Edit from anywhere in Notes (the body editor also handles this key itself so
        // the focused text field does not swallow it).
        if ev.is_command('p')
            && ev.mods.shift
            && !ev.mods.alt
            && self.section == Section::Notes
            && self.selected_note.is_some()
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
            self.set_section(Section::Alarms);
            return true;
        }
        if ev.is_command('4') {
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

/// Parses a 24-hour `HH:MM` time (leading zero optional on both fields).
pub fn parse_time_hm(input: &str) -> Option<(u8, u8)> {
    let t = input.trim();
    let (h, m) = t.split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.is_empty() || m.len() > 2 {
        return None;
    }
    if !h.bytes().all(|b| b.is_ascii_digit()) || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hour: u8 = h.parse().ok()?;
    let minute: u8 = m.parse().ok()?;
    (hour < 24 && minute < 60).then_some((hour, minute))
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
        assert!(s.sync_drafts(s.now_ms()));
        let note = s.store.note(id).unwrap();
        assert_eq!(note.title, "Groceries");
        assert_eq!(note.body, "- milk\n- eggs");
        assert_eq!(s.store.notes.len(), before + 1);
        assert!(!s.sync_drafts(s.now_ms()), "second sync changes nothing");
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
        assert!(s.store.note(selected).is_none());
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
