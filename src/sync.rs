//! Local-first account and sync engine for Sol.
//!
//! Sol keeps writing its local store immediately; an interval worker talks to the
//! Laravel/Rust sync backend, pushing changed entities as UUID-addressed records and pulling
//! changes after a cursor. Conflicts resolve per record with last-write-wins (timestamp, device).

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
#[cfg(unix)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

use crate::model::{
    Alarm, CalendarColor, CalendarEvent, CalendarRepeat, Group, Note, Priority, Settings, Store,
    ThemePref, Todo, TodoSort,
};
use crate::updater::CURRENT_VERSION;

pub const SYNC_INTERVAL_SECONDS: f64 = 30.0;
pub const MAX_SYNC_CHANGES: usize = 100;
/// Release builds bake the production backend origin in via `SOL_DEFAULT_BACKEND_URL`; local/dev
/// builds without it fall back to the local backend.
const BUILD_BACKEND_URL: Option<&str> = option_env!("SOL_DEFAULT_BACKEND_URL");
pub const DEFAULT_BACKEND_URL: &str = match BUILD_BACKEND_URL {
    Some(url) => url,
    None => "http://127.0.0.1:8000",
};
pub const OAUTH_REDIRECT_URI: &str = "sol://auth/callback";
const SETTINGS_KEY: &str = "settings:settings";

/// Backend base URL: explicit override (tests), runtime `SOL_BACKEND_URL`, the production origin
/// baked into release builds, the stored account server, then the local default.
pub fn backend_url(override_url: Option<&str>, stored: &str) -> String {
    if let Some(url) = override_url.map(str::trim).filter(|url| !url.is_empty()) {
        return url.trim_end_matches('/').to_string();
    }
    if let Ok(url) = std::env::var("SOL_BACKEND_URL") {
        let url = url.trim();
        if !url.is_empty() {
            return url.trim_end_matches('/').to_string();
        }
    }
    if let Some(url) = BUILD_BACKEND_URL
        .map(str::trim)
        .filter(|url| !url.is_empty())
    {
        return url.trim_end_matches('/').to_string();
    }
    let stored = stored.trim();
    if !stored.is_empty() {
        return stored.trim_end_matches('/').to_string();
    }
    DEFAULT_BACKEND_URL.trim_end_matches('/').to_string()
}

pub fn device_label() -> String {
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|name| name.trim().chars().take(48).collect::<String>())
        .filter(|name| !name.is_empty());
    match host {
        Some(host) => format!("Sol on {host}"),
        None => "Sol desktop".to_string(),
    }
}

// ----- persisted sync/account state ---------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SyncState {
    pub server_url: String,
    pub device_id: String,
    pub session: Option<Session>,
    pub workspace: WorkspaceSync,
    pub last_sync_ms: Option<i64>,
}

impl SyncState {
    pub fn normalize(&mut self) {
        if self.device_id.trim().is_empty() {
            self.device_id = Uuid::new_v4().to_string();
        }
        self.server_url = self.server_url.trim().trim_end_matches('/').to_string();
    }

    pub fn signed_in(&self) -> bool {
        self.session.is_some()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Session {
    pub token: String,
    pub expires_at: String,
    pub user: AccountProfile,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AccountProfile {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkspaceSync {
    /// Account key (`server#user_id`) this sync metadata belongs to.
    pub owner: Option<String>,
    pub cursor: i64,
    pub initialized: bool,
    /// `kind:remote_uuid` -> local Sol id (also retained for tombstones).
    pub mappings: BTreeMap<String, u64>,
    /// Last known server record per entity key, including tombstones.
    pub base: BTreeMap<String, BaseRecord>,
    /// server_time_ms - client_time_ms from the last successful sync.
    pub clock_offset_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BaseRecord {
    pub rev: i64,
    pub updated_at: i64,
    pub deleted: bool,
    #[serde(default)]
    pub data: Option<Value>,
}

pub fn workspace_owner(server_url: &str, user_id: i64) -> String {
    format!("{}#{user_id}", server_url.trim_end_matches('/'))
}

/// File-backed sync state (`<data dir>/sync.json`) with atomic writes and owner-only permissions.
#[derive(Clone, Debug)]
pub struct SyncStore {
    data_dir: PathBuf,
    file: PathBuf,
    backup: PathBuf,
    temp: PathBuf,
}

impl SyncStore {
    pub fn in_dir(data_dir: impl Into<PathBuf>) -> Self {
        let data_dir = data_dir.into();
        Self {
            file: data_dir.join("sync.json"),
            backup: data_dir.join("sync.json.bak"),
            temp: data_dir.join("sync.json.tmp"),
            data_dir,
        }
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    pub fn load(&self) -> SyncState {
        let bytes = match fs::read(&self.file) {
            Ok(bytes) => bytes,
            Err(_) => {
                let mut state = SyncState::default();
                state.normalize();
                return state;
            }
        };
        match serde_json::from_slice::<SyncState>(&bytes) {
            Ok(mut state) => {
                state.normalize();
                state
            }
            Err(_) => {
                let _ = fs::copy(&self.file, &self.backup);
                let mut state = SyncState::default();
                state.normalize();
                state
            }
        }
    }

    pub fn save(&self, state: &SyncState) -> Result<(), String> {
        fs::create_dir_all(&self.data_dir)
            .map_err(|e| format!("Couldn't create {}: {e}", self.data_dir.display()))?;
        let json = serde_json::to_vec_pretty(state)
            .map_err(|e| format!("Couldn't serialize sync data: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&self.temp)
                .map_err(|e| format!("Couldn't write {}: {e}", self.temp.display()))?;
            file.write_all(&json)
                .map_err(|e| format!("Couldn't write {}: {e}", self.temp.display()))?;
        }
        #[cfg(not(unix))]
        {
            fs::write(&self.temp, &json)
                .map_err(|e| format!("Couldn't write {}: {e}", self.temp.display()))?;
        }
        fs::rename(&self.temp, &self.file)
            .map_err(|e| format!("Couldn't replace {}: {e}", self.file.display()))?;
        Ok(())
    }
}

// ----- protocol types ----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncKind {
    Note,
    Todo,
    Alarm,
    CalendarEvent,
    PageGroup,
    TodoGroup,
    AlarmGroup,
    Settings,
}

impl SyncKind {
    pub const ALL: [SyncKind; 8] = [
        SyncKind::Note,
        SyncKind::Todo,
        SyncKind::Alarm,
        SyncKind::CalendarEvent,
        SyncKind::PageGroup,
        SyncKind::TodoGroup,
        SyncKind::AlarmGroup,
        SyncKind::Settings,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            SyncKind::Note => "note",
            SyncKind::Todo => "todo",
            SyncKind::Alarm => "alarm",
            SyncKind::CalendarEvent => "calendar_event",
            SyncKind::PageGroup => "page_group",
            SyncKind::TodoGroup => "todo_group",
            SyncKind::AlarmGroup => "alarm_group",
            SyncKind::Settings => "settings",
        }
    }

    fn order_rank(self) -> u8 {
        match self {
            SyncKind::PageGroup => 0,
            SyncKind::TodoGroup => 1,
            SyncKind::AlarmGroup => 2,
            SyncKind::Note => 3,
            SyncKind::Todo => 4,
            SyncKind::Alarm => 5,
            SyncKind::CalendarEvent => 6,
            SyncKind::Settings => 7,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum WirePriority {
    Low,
    Medium,
    High,
    Critical,
}

impl From<Priority> for WirePriority {
    fn from(priority: Priority) -> Self {
        match priority {
            Priority::Low => WirePriority::Low,
            Priority::Medium => WirePriority::Medium,
            Priority::High => WirePriority::High,
            Priority::Critical => WirePriority::Critical,
        }
    }
}

impl From<WirePriority> for Priority {
    fn from(priority: WirePriority) -> Self {
        match priority {
            WirePriority::Low => Priority::Low,
            WirePriority::Medium => Priority::Medium,
            WirePriority::High => Priority::High,
            WirePriority::Critical => Priority::Critical,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct NotePayload {
    title: String,
    body: String,
    pinned: bool,
    created_ms: i64,
    updated_ms: i64,
    group_id: Option<String>,
    order: i64,
    #[serde(default)]
    trashed_ms: Option<i64>,
    #[serde(default)]
    trashed_by: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct TodoPayload {
    title: String,
    done: bool,
    priority: WirePriority,
    created_ms: i64,
    completed_ms: Option<i64>,
    group_id: Option<String>,
    order: i64,
    #[serde(default)]
    due_ms: Option<i64>,
    #[serde(default)]
    remind_ms: Option<i64>,
    #[serde(default)]
    reminder_offset_min: Option<i32>,
    #[serde(default)]
    reminded_for_ms: Option<i64>,
    #[serde(default)]
    repeat: Option<crate::model::TodoRepeat>,
    #[serde(default)]
    series_id: Option<String>,
    #[serde(default)]
    occurrence_due_ms: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct AlarmPayload {
    label: String,
    hour: u8,
    minute: u8,
    priority: WirePriority,
    repeat: u8,
    once_date: Option<String>,
    #[serde(default)]
    monthly_day: Option<u8>,
    enabled: bool,
    snooze_until_ms: Option<i64>,
    created_ms: i64,
    group_id: Option<String>,
    order: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct CalendarEventPayload {
    title: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    location: String,
    start_ms: i64,
    end_ms: i64,
    #[serde(default)]
    all_day: bool,
    #[serde(default)]
    repeat: CalendarRepeat,
    #[serde(default)]
    reminder_offset_min: Option<i32>,
    #[serde(default)]
    color: CalendarColor,
    created_ms: i64,
    updated_ms: i64,
    #[serde(default)]
    reminded_for_ms: Option<i64>,
    #[serde(default)]
    excluded_ms: Vec<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct GroupPayload {
    name: String,
    collapsed: bool,
    created_ms: i64,
    order: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct SettingsPayload {
    theme: ThemePref,
    volume: u8,
    muted: bool,
    open_at_startup: bool,
    close_to_tray: bool,
    todo_sort: TodoSort,
}

#[derive(Clone, Debug, Serialize)]
struct SyncChangeWire {
    kind: SyncKind,
    id: String,
    base_rev: i64,
    updated_at: i64,
    deleted: bool,
    data: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct SyncChange {
    pub kind: SyncKind,
    pub id: String,
    pub base_rev: i64,
    pub updated_at: i64,
    pub deleted: bool,
    pub data: Option<Value>,
}

impl SyncChange {
    fn to_wire(&self) -> SyncChangeWire {
        SyncChangeWire {
            kind: self.kind,
            id: self.id.clone(),
            base_rev: self.base_rev,
            updated_at: self.updated_at,
            deleted: self.deleted,
            data: self.data.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SyncPlan {
    pub changes: Vec<SyncChange>,
    pub total_changes: usize,
    pub client_time_ms: i64,
    pub pull_only: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AcceptedWire {
    pub kind: SyncKind,
    pub id: String,
    pub rev: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireChange {
    pub kind: SyncKind,
    pub id: String,
    pub rev: i64,
    pub updated_at: i64,
    pub deleted: bool,
    #[serde(default)]
    pub data: Option<Value>,
    #[serde(default)]
    pub deleted_at: Option<i64>,
    #[serde(default)]
    pub device_id: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SyncWireResponse {
    pub cursor: i64,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub accepted: Vec<AcceptedWire>,
    #[serde(default)]
    pub conflicts: Vec<WireChange>,
    #[serde(default)]
    pub changes: Vec<WireChange>,
    pub server_time_ms: i64,
}

#[derive(Debug, Default)]
pub struct ApplyOutcome {
    pub store_changed: bool,
    pub pristine_replaced: bool,
    pub accepted: usize,
    pub conflicts: usize,
    pub pulled: usize,
}

#[derive(Clone, Debug)]
pub struct AuthExchange {
    pub token: String,
    pub expires_at: String,
    pub user: AccountProfile,
}

#[derive(Clone, Debug)]
pub struct SyncFetch {
    pub pages: Vec<SyncWireResponse>,
    pub refreshed: Option<AuthExchange>,
}

#[derive(Clone, Debug)]
pub enum SyncFetchError {
    Unauthorized(String),
    Other(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AccountSession {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub current: bool,
    #[serde(default)]
    pub last_used_at: Option<Value>,
    #[serde(default)]
    pub expires_at: Option<Value>,
    #[serde(default)]
    pub created_at: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct McpToken {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub last_used_at: Option<Value>,
    #[serde(default)]
    pub expires_at: Option<Value>,
    #[serde(default)]
    pub created_at: Option<Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CreatedMcpToken {
    pub token: String,
    #[serde(flatten)]
    pub info: McpToken,
}

/// Maps internal/technical failures to short, non-technical copy for the UI.
pub fn friendly_error_message(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("session expired") || lower.contains("session ended") {
        "Your session ended. Sign in again to keep syncing.".into()
    } else if lower.contains("couldn't reach")
        || lower.contains("could not reach")
        || lower.contains("connection")
        || lower.contains("timed out")
        || lower.contains("transport")
        || lower.contains("refused")
    {
        "Can't reach sync right now. Check your internet connection and try again.".into()
    } else if lower.contains("database unavailable")
        || lower.contains("http 5")
        || lower.contains("worker stopped")
        || lower.contains("sync server returned")
        || lower.contains("not configured")
        || lower.contains("not enabled")
    {
        "Sync is having trouble right now. Please try again in a moment.".into()
    } else if lower.contains("sign-in")
        || lower.contains("sign in")
        || lower.contains("ocean")
        || lower.contains("oauth")
        || lower.contains("state")
        || lower.contains("denied")
        || lower.contains("cancel")
        || lower.contains("redirect")
    {
        "Sign-in wasn't completed. Please try again.".into()
    } else {
        "Something went wrong. Please try again.".into()
    }
}

#[derive(Clone, Debug)]
pub struct SyncFailure {
    pub error: SyncFetchError,
    /// A rotated token obtained before the failure, so the client can keep it.
    pub refreshed: Option<AuthExchange>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthCallback {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

pub fn parse_auth_callback(url: &str) -> Option<AuthCallback> {
    let parsed = Url::parse(url).ok()?;
    if parsed.scheme() != "sol" {
        return None;
    }
    let host = parsed.host_str();
    let path = parsed.path();
    let is_callback = (host == Some("auth") && path == "/callback")
        || (host.is_none() && path == "/auth/callback");
    if !is_callback {
        return None;
    }
    let mut callback = AuthCallback {
        code: None,
        state: None,
        error: None,
        error_description: None,
    };
    for (key, value) in parsed.query_pairs() {
        match key.as_ref() {
            "code" => callback.code = Some(value.into_owned()),
            "state" => callback.state = Some(value.into_owned()),
            "error" => callback.error = Some(value.into_owned()),
            "error_description" => callback.error_description = Some(value.into_owned()),
            _ => {}
        }
    }
    Some(callback)
}

// ----- PKCE helpers ------------------------------------------------------------------------

fn base64url_nopad(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((bytes.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | bytes[i + 2] as u32;
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 6) & 63) as usize] as char);
        out.push(ALPHABET[(n & 63) as usize] as char);
        i += 3;
    }
    match bytes.len() - i {
        1 => {
            let n = (bytes[i] as u32) << 16;
            out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
            out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        }
        2 => {
            let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
            out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
            out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
            out.push(ALPHABET[((n >> 6) & 63) as usize] as char);
        }
        _ => {}
    }
    out
}

pub fn generate_pkce() -> (String, String) {
    let mut verifier = String::new();
    for _ in 0..3 {
        verifier.push_str(&Uuid::new_v4().simple().to_string());
    }
    let challenge = base64url_nopad(&Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

pub fn generate_state() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn pkce_challenge(verifier: &str) -> String {
    base64url_nopad(&Sha256::digest(verifier.as_bytes()))
}

// ----- mapping + snapshot ------------------------------------------------------------------

fn mapping_key(kind: SyncKind, remote_id: &str) -> String {
    format!("{}:{remote_id}", kind.as_str())
}

fn split_key(key: &str) -> Option<(SyncKind, &str)> {
    let (kind, id) = key.split_once(':')?;
    let kind = match kind {
        "note" => SyncKind::Note,
        "todo" => SyncKind::Todo,
        "alarm" => SyncKind::Alarm,
        "calendar_event" => SyncKind::CalendarEvent,
        "page_group" => SyncKind::PageGroup,
        "todo_group" => SyncKind::TodoGroup,
        "alarm_group" => SyncKind::AlarmGroup,
        "settings" => SyncKind::Settings,
        _ => return None,
    };
    Some((kind, id))
}

fn find_remote(ws: &WorkspaceSync, kind: SyncKind, local_id: u64) -> Option<&str> {
    let prefix = format!("{}:", kind.as_str());
    ws.mappings
        .iter()
        .find(|(key, value)| key.starts_with(&prefix) && **value == local_id)
        .map(|(key, _)| &key[prefix.len()..])
}

fn ensure_mapping(ws: &mut WorkspaceSync, kind: SyncKind, local_id: u64) -> String {
    if let Some(remote) = find_remote(ws, kind, local_id) {
        return remote.to_string();
    }
    let remote = Uuid::new_v4().to_string();
    ws.mappings.insert(mapping_key(kind, &remote), local_id);
    remote
}

fn mapping_local(ws: &WorkspaceSync, kind: SyncKind, remote_id: &str) -> Option<u64> {
    ws.mappings.get(&mapping_key(kind, remote_id)).copied()
}

fn resolve_group(
    store: &Store,
    ws: &WorkspaceSync,
    group_kind: SyncKind,
    remote_group: Option<&str>,
) -> Option<u64> {
    let remote = remote_group?;
    let local = mapping_local(ws, group_kind, remote)?;
    let exists = match group_kind {
        SyncKind::PageGroup => store.page_group(local).is_some(),
        SyncKind::TodoGroup => store.todo_groups.iter().any(|group| group.id == local),
        SyncKind::AlarmGroup => store.alarm_groups.iter().any(|group| group.id == local),
        _ => false,
    };
    exists.then_some(local)
}

fn group_remote(ws: &WorkspaceSync, kind: SyncKind, local_id: u64) -> Option<String> {
    find_remote(ws, kind, local_id).map(str::to_string)
}

fn ensure_all_mappings(store: &Store, ws: &mut WorkspaceSync) {
    for group in &store.groups {
        ensure_mapping(ws, SyncKind::PageGroup, group.id);
    }
    for group in &store.todo_groups {
        ensure_mapping(ws, SyncKind::TodoGroup, group.id);
    }
    for group in &store.alarm_groups {
        ensure_mapping(ws, SyncKind::AlarmGroup, group.id);
    }
    for note in &store.notes {
        ensure_mapping(ws, SyncKind::Note, note.id);
    }
    for todo in &store.todos {
        ensure_mapping(ws, SyncKind::Todo, todo.id);
    }
    for alarm in &store.alarms {
        ensure_mapping(ws, SyncKind::Alarm, alarm.id);
    }
    for event in &store.events {
        ensure_mapping(ws, SyncKind::CalendarEvent, event.id);
    }
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn snapshot_records(store: &Store, ws: &WorkspaceSync) -> BTreeMap<String, Value> {
    let mut records = BTreeMap::new();

    for (index, group) in store.groups.iter().enumerate() {
        if let Some(remote) = group_remote(ws, SyncKind::PageGroup, group.id) {
            records.insert(
                mapping_key(SyncKind::PageGroup, &remote),
                to_value(&GroupPayload {
                    name: group.name.clone(),
                    collapsed: group.collapsed,
                    created_ms: group.created_ms,
                    order: index as i64,
                }),
            );
        }
    }
    for (index, group) in store.todo_groups.iter().enumerate() {
        if let Some(remote) = group_remote(ws, SyncKind::TodoGroup, group.id) {
            records.insert(
                mapping_key(SyncKind::TodoGroup, &remote),
                to_value(&GroupPayload {
                    name: group.name.clone(),
                    collapsed: group.collapsed,
                    created_ms: group.created_ms,
                    order: index as i64,
                }),
            );
        }
    }
    for (index, group) in store.alarm_groups.iter().enumerate() {
        if let Some(remote) = group_remote(ws, SyncKind::AlarmGroup, group.id) {
            records.insert(
                mapping_key(SyncKind::AlarmGroup, &remote),
                to_value(&GroupPayload {
                    name: group.name.clone(),
                    collapsed: group.collapsed,
                    created_ms: group.created_ms,
                    order: index as i64,
                }),
            );
        }
    }

    for note in &store.notes {
        if let Some(remote) = find_remote(ws, SyncKind::Note, note.id) {
            records.insert(
                mapping_key(SyncKind::Note, remote),
                to_value(&NotePayload {
                    title: note.title.clone(),
                    body: note.body.clone(),
                    pinned: note.pinned,
                    created_ms: note.created_ms,
                    updated_ms: note.updated_ms,
                    group_id: note
                        .group_id
                        .and_then(|id| group_remote(ws, SyncKind::PageGroup, id)),
                    order: note.order,
                    trashed_ms: note.trashed_ms,
                    trashed_by: note.trashed_by.clone(),
                }),
            );
        }
    }
    for (index, todo) in store.todos.iter().enumerate() {
        if let Some(remote) = find_remote(ws, SyncKind::Todo, todo.id) {
            records.insert(
                mapping_key(SyncKind::Todo, remote),
                to_value(&TodoPayload {
                    title: todo.title.clone(),
                    done: todo.done,
                    priority: todo.priority.into(),
                    created_ms: todo.created_ms,
                    completed_ms: todo.completed_ms,
                    group_id: todo
                        .group_id
                        .and_then(|id| group_remote(ws, SyncKind::TodoGroup, id)),
                    order: index as i64,
                    due_ms: todo.due_ms,
                    remind_ms: todo.remind_ms,
                    reminder_offset_min: todo.reminder_offset_min,
                    reminded_for_ms: todo.reminded_for_ms,
                    repeat: todo.repeat.clone(),
                    series_id: todo.series_id.clone(),
                    occurrence_due_ms: todo.occurrence_due_ms,
                }),
            );
        }
    }
    for (index, alarm) in store.alarms.iter().enumerate() {
        if let Some(remote) = find_remote(ws, SyncKind::Alarm, alarm.id) {
            records.insert(
                mapping_key(SyncKind::Alarm, remote),
                to_value(&AlarmPayload {
                    label: alarm.label.clone(),
                    hour: alarm.hour,
                    minute: alarm.minute,
                    priority: alarm.priority.into(),
                    repeat: alarm.repeat.0,
                    once_date: alarm
                        .once_date
                        .map(|date| date.format("%Y-%m-%d").to_string()),
                    monthly_day: alarm.monthly_day,
                    enabled: alarm.enabled,
                    snooze_until_ms: alarm.snooze_until_ms,
                    created_ms: alarm.created_ms,
                    group_id: alarm
                        .group_id
                        .and_then(|id| group_remote(ws, SyncKind::AlarmGroup, id)),
                    order: index as i64,
                }),
            );
        }
    }

    for event in &store.events {
        if let Some(remote) = find_remote(ws, SyncKind::CalendarEvent, event.id) {
            records.insert(
                mapping_key(SyncKind::CalendarEvent, remote),
                to_value(&CalendarEventPayload {
                    title: event.title.clone(),
                    notes: event.notes.clone(),
                    location: event.location.clone(),
                    start_ms: event.start_ms,
                    end_ms: event.end_ms,
                    all_day: event.all_day,
                    repeat: event.repeat,
                    reminder_offset_min: event.reminder_offset_min,
                    color: event.color,
                    created_ms: event.created_ms,
                    updated_ms: event.updated_ms,
                    reminded_for_ms: event.reminded_for_ms,
                    excluded_ms: event.excluded_ms.clone(),
                }),
            );
        }
    }

    records.insert(
        SETTINGS_KEY.to_string(),
        to_value(&SettingsPayload {
            theme: store.settings.theme,
            volume: store.settings.volume,
            muted: store.settings.muted,
            open_at_startup: store.settings.open_at_startup,
            close_to_tray: store.settings.close_to_tray,
            todo_sort: store.settings.todo_sort,
        }),
    );

    records
}

/// Computes the next batch of local changes. On the very first sync this is a pull-only plan so
/// an existing account is merged before anything local is uploaded.
pub fn prepare_sync(store: &Store, ws: &mut WorkspaceSync, local_now_ms: i64) -> SyncPlan {
    let client_time_ms = local_now_ms.saturating_add(ws.clock_offset_ms).max(1);
    if !ws.initialized {
        return SyncPlan {
            changes: Vec::new(),
            total_changes: 0,
            client_time_ms,
            pull_only: true,
        };
    }

    ensure_all_mappings(store, ws);
    let records = snapshot_records(store, ws);
    let mut changes = Vec::new();

    for (key, data) in &records {
        let Some((kind, remote_id)) = split_key(key) else {
            continue;
        };
        let base = ws.base.get(key);
        let is_new = base.is_none_or(|record| record.deleted);
        let changed = is_new || base.and_then(|record| record.data.as_ref()) != Some(data);
        if !changed {
            continue;
        }
        let updated_at = base
            .map(|record| record.updated_at.saturating_add(1))
            .unwrap_or(1)
            .max(client_time_ms);
        changes.push(SyncChange {
            kind,
            id: remote_id.to_string(),
            base_rev: if is_new {
                0
            } else {
                base.map(|b| b.rev).unwrap_or(0)
            },
            updated_at,
            deleted: false,
            data: Some(data.clone()),
        });
    }

    for (key, base) in &ws.base {
        if base.deleted {
            continue;
        }
        if records.contains_key(key) {
            continue;
        }
        let Some((kind, remote_id)) = split_key(key) else {
            continue;
        };
        if kind == SyncKind::Settings {
            continue;
        }
        changes.push(SyncChange {
            kind,
            id: remote_id.to_string(),
            base_rev: base.rev,
            updated_at: base.updated_at.saturating_add(1).max(client_time_ms),
            deleted: true,
            data: None,
        });
    }

    changes.sort_by(|a, b| {
        a.kind
            .order_rank()
            .cmp(&b.kind.order_rank())
            .then(a.deleted.cmp(&b.deleted))
            .then(a.id.cmp(&b.id))
    });
    let total_changes = changes.len();
    changes.truncate(MAX_SYNC_CHANGES);
    SyncPlan {
        changes,
        total_changes,
        client_time_ms,
        pull_only: false,
    }
}

// ----- applying server state ---------------------------------------------------------------

fn is_pristine_fresh(store: &Store) -> bool {
    store.todos.is_empty()
        && store.alarms.is_empty()
        && store.groups.is_empty()
        && store.todo_groups.is_empty()
        && store.alarm_groups.is_empty()
        && store.notes.len() == 1
        && store.notes[0].id == 1
        && store.notes[0].title == "Welcome to Sol"
        && store.notes[0]
            .body
            .starts_with("Sol keeps your notes, to-dos and alarms in one calm place.")
}

fn set_base(ws: &mut WorkspaceSync, key: &str, record: BaseRecord) {
    if ws
        .base
        .get(key)
        .is_some_and(|existing| existing.rev > record.rev)
    {
        return;
    }
    ws.base.insert(key.to_string(), record);
}

fn base_order_for_local(ws: &WorkspaceSync, kind: SyncKind, local_id: u64) -> Option<i64> {
    let remote = find_remote(ws, kind, local_id)?;
    let base = ws.base.get(&mapping_key(kind, remote))?;
    if base.deleted {
        return None;
    }
    base.data.as_ref()?.get("order")?.as_i64()
}

/// Inserts an entity according to the latest remote `order` values in the baseline, so bulk pulls
/// reconstruct the same list regardless of the order changes arrive in. Locally created entities
/// without a baseline keep their relative placement.
fn insert_remote_ordered<T>(
    items: &mut Vec<T>,
    item: T,
    kind: SyncKind,
    ws: &WorkspaceSync,
    id_of: impl Fn(&T) -> u64,
) {
    let id = id_of(&item);
    let desired = base_order_for_local(ws, kind, id).unwrap_or(i64::MAX);
    let mut position = items.len();
    for (index, existing) in items.iter().enumerate() {
        let existing_id = id_of(existing);
        if existing_id == id {
            continue;
        }
        if let Some(order) = base_order_for_local(ws, kind, existing_id)
            && order > desired
        {
            position = index;
            break;
        }
    }
    items.insert(position, item);
}

fn group_vec_mut(store: &mut Store, kind: SyncKind) -> Option<&mut Vec<Group>> {
    match kind {
        SyncKind::PageGroup => Some(&mut store.groups),
        SyncKind::TodoGroup => Some(&mut store.todo_groups),
        SyncKind::AlarmGroup => Some(&mut store.alarm_groups),
        _ => None,
    }
}

fn ungroup_items(store: &mut Store, kind: SyncKind, group_local_id: u64) {
    match kind {
        SyncKind::PageGroup => {
            for note in &mut store.notes {
                if note.group_id == Some(group_local_id) {
                    note.group_id = None;
                }
            }
        }
        SyncKind::TodoGroup => {
            for todo in &mut store.todos {
                if todo.group_id == Some(group_local_id) {
                    todo.group_id = None;
                }
            }
        }
        SyncKind::AlarmGroup => {
            for alarm in &mut store.alarms {
                if alarm.group_id == Some(group_local_id) {
                    alarm.group_id = None;
                }
            }
        }
        _ => {}
    }
}

fn apply_settings(store: &mut Store, data: &Value) -> bool {
    let Ok(payload) = serde_json::from_value::<SettingsPayload>(data.clone()) else {
        return false;
    };
    let before = store.settings.clone();
    store.settings = Settings {
        theme: payload.theme,
        volume: payload.volume,
        muted: payload.muted,
        open_at_startup: payload.open_at_startup,
        close_to_tray: payload.close_to_tray,
        todo_sort: payload.todo_sort,
        todo_reminders: before.todo_reminders,
        desktop_social_notifications: before.desktop_social_notifications,
        auto_update: before.auto_update,
        mcp_enabled: before.mcp_enabled,
    };
    store.settings != before
}

/// Applies one remote record to the local store, creating its local id mapping when new.
/// Returns true when the store changed.
fn apply_store_record(store: &mut Store, ws: &mut WorkspaceSync, change: &WireChange) -> bool {
    let key = mapping_key(change.kind, &change.id);
    if change.kind == SyncKind::Settings {
        if change.deleted {
            return false;
        }
        return change
            .data
            .as_ref()
            .is_some_and(|data| apply_settings(store, data));
    }

    if change.deleted {
        let Some(local_id) = mapping_local(ws, change.kind, &change.id) else {
            return false;
        };
        let before = store.clone();
        match change.kind {
            SyncKind::Note => store.notes.retain(|note| note.id != local_id),
            SyncKind::Todo => store.todos.retain(|todo| todo.id != local_id),
            SyncKind::Alarm => store.alarms.retain(|alarm| alarm.id != local_id),
            SyncKind::CalendarEvent => store.events.retain(|event| event.id != local_id),
            SyncKind::PageGroup | SyncKind::TodoGroup | SyncKind::AlarmGroup => {
                if let Some(groups) = group_vec_mut(store, change.kind) {
                    groups.retain(|group| group.id != local_id);
                }
                ungroup_items(store, change.kind, local_id);
            }
            SyncKind::Settings => {}
        }
        return store != &before;
    }

    let Some(data) = change.data.as_ref() else {
        return false;
    };

    let local_id = match mapping_local(ws, change.kind, &change.id) {
        Some(id) => id,
        None => {
            let id = store.alloc_id();
            ws.mappings.insert(key.clone(), id);
            id
        }
    };

    match change.kind {
        SyncKind::Note => {
            let Ok(payload) = serde_json::from_value::<NotePayload>(data.clone()) else {
                return false;
            };
            let group_id =
                resolve_group(store, ws, SyncKind::PageGroup, payload.group_id.as_deref());
            if let Some(note) = store.note_mut(local_id) {
                note.title = payload.title;
                note.body = payload.body;
                note.pinned = payload.pinned;
                note.created_ms = payload.created_ms;
                note.updated_ms = payload.updated_ms;
                note.group_id = group_id;
                note.order = payload.order;
                note.trashed_ms = payload.trashed_ms;
                note.trashed_by = payload.trashed_by.clone();
            } else {
                store.notes.push(Note {
                    id: local_id,
                    title: payload.title,
                    body: payload.body,
                    pinned: payload.pinned,
                    created_ms: payload.created_ms,
                    updated_ms: payload.updated_ms,
                    group_id,
                    order: payload.order,
                    trashed_ms: payload.trashed_ms,
                    trashed_by: payload.trashed_by,
                });
            }
            true
        }
        SyncKind::Todo => {
            let Ok(payload) = serde_json::from_value::<TodoPayload>(data.clone()) else {
                return false;
            };
            let group_id =
                resolve_group(store, ws, SyncKind::TodoGroup, payload.group_id.as_deref());
            let _ = payload.order;
            if let Some(index) = store.todos.iter().position(|todo| todo.id == local_id) {
                {
                    let todo = &mut store.todos[index];
                    todo.title = payload.title.clone();
                    todo.done = payload.done;
                    todo.priority = payload.priority.into();
                    todo.created_ms = payload.created_ms;
                    todo.completed_ms = payload.completed_ms;
                    todo.group_id = group_id;
                    todo.due_ms = payload.due_ms;
                    todo.remind_ms = payload.remind_ms;
                    todo.reminder_offset_min = payload.reminder_offset_min;
                    todo.reminded_for_ms = payload.reminded_for_ms;
                    todo.repeat = payload.repeat.clone();
                    todo.series_id = payload.series_id.clone();
                    todo.occurrence_due_ms = payload.occurrence_due_ms;
                }
                let todo = store.todos.remove(index);
                insert_remote_ordered(&mut store.todos, todo, SyncKind::Todo, ws, |todo| todo.id);
            } else {
                // Two devices completing the same repeating task can both spawn its next
                // occurrence. Keep the earliest local record with the same series + due and map
                // the duplicate remote id to it instead of adding a second task.
                let duplicate = payload.series_id.as_deref().and_then(|series| {
                    payload.occurrence_due_ms.and_then(|due| {
                        store.todos.iter().find(|t| {
                            t.series_id.as_deref() == Some(series)
                                && t.occurrence_due_ms == Some(due)
                                && t.done == payload.done
                        })
                    })
                });
                if let Some(existing) = duplicate {
                    let existing_id = existing.id;
                    ws.mappings.insert(key.clone(), existing_id);
                    return true;
                }
                let todo = Todo {
                    id: local_id,
                    title: payload.title,
                    done: payload.done,
                    priority: payload.priority.into(),
                    created_ms: payload.created_ms,
                    completed_ms: payload.completed_ms,
                    group_id,
                    due_ms: payload.due_ms,
                    remind_ms: payload.remind_ms,
                    reminder_offset_min: payload.reminder_offset_min,
                    reminded_for_ms: payload.reminded_for_ms,
                    repeat: payload.repeat,
                    series_id: payload.series_id,
                    occurrence_due_ms: payload.occurrence_due_ms,
                };
                insert_remote_ordered(&mut store.todos, todo, SyncKind::Todo, ws, |todo| todo.id);
            }
            true
        }
        SyncKind::Alarm => {
            let Ok(payload) = serde_json::from_value::<AlarmPayload>(data.clone()) else {
                return false;
            };
            let group_id =
                resolve_group(store, ws, SyncKind::AlarmGroup, payload.group_id.as_deref());
            let once_date = payload
                .once_date
                .as_deref()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok());
            let _ = payload.order;
            let monthly_day = payload.monthly_day.map(|day| day.clamp(1, 31));
            let repeat = if monthly_day.is_some() {
                crate::model::Repeat::NONE
            } else {
                crate::model::Repeat(payload.repeat & crate::model::Repeat::ALL_DAYS)
            };
            if let Some(index) = store.alarms.iter().position(|alarm| alarm.id == local_id) {
                {
                    let alarm = &mut store.alarms[index];
                    alarm.label = payload.label;
                    alarm.hour = payload.hour.min(23);
                    alarm.minute = payload.minute.min(59);
                    alarm.priority = payload.priority.into();
                    alarm.repeat = repeat;
                    alarm.once_date = once_date;
                    alarm.monthly_day = monthly_day;
                    alarm.enabled = payload.enabled;
                    alarm.snooze_until_ms = payload.snooze_until_ms;
                    alarm.created_ms = payload.created_ms;
                    alarm.group_id = group_id;
                }
                let alarm = store.alarms.remove(index);
                insert_remote_ordered(&mut store.alarms, alarm, SyncKind::Alarm, ws, |alarm| {
                    alarm.id
                });
            } else {
                let alarm = Alarm {
                    id: local_id,
                    label: payload.label,
                    hour: payload.hour.min(23),
                    minute: payload.minute.min(59),
                    priority: payload.priority.into(),
                    repeat,
                    once_date,
                    monthly_day,
                    enabled: payload.enabled,
                    snooze_until_ms: payload.snooze_until_ms,
                    created_ms: payload.created_ms,
                    group_id,
                };
                insert_remote_ordered(&mut store.alarms, alarm, SyncKind::Alarm, ws, |alarm| {
                    alarm.id
                });
            }
            true
        }
        SyncKind::CalendarEvent => {
            let Ok(payload) = serde_json::from_value::<CalendarEventPayload>(data.clone()) else {
                return false;
            };
            let start_ms = payload.start_ms;
            let end_ms = payload.end_ms.max(start_ms + 1);
            if let Some(event) = store.event_mut(local_id) {
                event.title = payload.title;
                event.notes = payload.notes;
                event.location = payload.location;
                event.start_ms = start_ms;
                event.end_ms = end_ms;
                event.all_day = payload.all_day;
                event.repeat = payload.repeat;
                event.reminder_offset_min = payload.reminder_offset_min;
                event.color = payload.color;
                event.created_ms = payload.created_ms;
                event.updated_ms = payload.updated_ms;
                event.reminded_for_ms = payload.reminded_for_ms;
                event.excluded_ms = payload.excluded_ms;
            } else {
                store.events.push(CalendarEvent {
                    id: local_id,
                    title: payload.title,
                    notes: payload.notes,
                    location: payload.location,
                    start_ms,
                    end_ms,
                    all_day: payload.all_day,
                    repeat: payload.repeat,
                    reminder_offset_min: payload.reminder_offset_min,
                    color: payload.color,
                    created_ms: payload.created_ms,
                    updated_ms: payload.updated_ms,
                    reminded_for_ms: payload.reminded_for_ms,
                    excluded_ms: payload.excluded_ms,
                });
            }
            true
        }
        SyncKind::PageGroup | SyncKind::TodoGroup | SyncKind::AlarmGroup => {
            let Ok(payload) = serde_json::from_value::<GroupPayload>(data.clone()) else {
                return false;
            };
            let Some(groups) = group_vec_mut(store, change.kind) else {
                return false;
            };
            let _ = payload.order;
            let name = if payload.name.trim().is_empty() {
                "Group".to_string()
            } else {
                payload.name
            };
            if let Some(index) = groups.iter().position(|group| group.id == local_id) {
                {
                    let group = &mut groups[index];
                    group.name = name;
                    group.collapsed = payload.collapsed;
                    group.created_ms = payload.created_ms;
                }
                let group = groups.remove(index);
                insert_remote_ordered(groups, group, change.kind, ws, |group| group.id);
            } else {
                let group = Group {
                    id: local_id,
                    name,
                    collapsed: payload.collapsed,
                    created_ms: payload.created_ms,
                };
                insert_remote_ordered(groups, group, change.kind, ws, |group| group.id);
            }
            true
        }
        SyncKind::Settings => false,
    }
}

/// Applies accepted revisions, conflicts, and pulled changes from all pages of one sync.
pub fn apply_sync_pages(
    store: &mut Store,
    ws: &mut WorkspaceSync,
    device_id: &str,
    plan: &SyncPlan,
    pages: &[SyncWireResponse],
    local_now_ms: i64,
) -> ApplyOutcome {
    let mut outcome = ApplyOutcome::default();

    let remote_has_live = pages
        .iter()
        .flat_map(|page| page.changes.iter())
        .any(|change| {
            !change.deleted && change.kind != SyncKind::Settings && change.device_id != device_id
        });
    if !ws.initialized && remote_has_live && is_pristine_fresh(store) {
        *store = Store::empty();
        ws.mappings.clear();
        ws.base.clear();
        ws.cursor = 0;
        outcome.pristine_replaced = true;
        outcome.store_changed = true;
    }

    ws.initialized = true;

    for page in pages {
        for change in &plan.changes {
            if let Some(accepted) = page
                .accepted
                .iter()
                .find(|accepted| accepted.kind == change.kind && accepted.id == change.id)
            {
                let key = mapping_key(change.kind, &change.id);
                set_base(
                    ws,
                    &key,
                    BaseRecord {
                        rev: accepted.rev,
                        updated_at: change.updated_at,
                        deleted: change.deleted,
                        data: if change.deleted {
                            None
                        } else {
                            change.data.clone()
                        },
                    },
                );
            }
        }
        outcome.accepted += page.accepted.len();

        for conflict in &page.conflicts {
            let key = mapping_key(conflict.kind, &conflict.id);
            set_base(
                ws,
                &key,
                BaseRecord {
                    rev: conflict.rev,
                    updated_at: conflict.updated_at,
                    deleted: conflict.deleted,
                    data: if conflict.deleted {
                        None
                    } else {
                        conflict.data.clone()
                    },
                },
            );
            if apply_store_record(store, ws, conflict) {
                outcome.store_changed = true;
            }
            outcome.conflicts += 1;
        }

        for change in &page.changes {
            let key = mapping_key(change.kind, &change.id);
            let own_device = change.device_id == device_id;
            set_base(
                ws,
                &key,
                BaseRecord {
                    rev: change.rev,
                    updated_at: change.updated_at,
                    deleted: change.deleted,
                    data: if change.deleted {
                        None
                    } else {
                        change.data.clone()
                    },
                },
            );
            if own_device {
                // Local state already reflects this device's own write (and may be newer).
                continue;
            }
            if apply_store_record(store, ws, change) {
                outcome.store_changed = true;
            }
            outcome.pulled += 1;
        }

        ws.cursor = ws.cursor.max(page.cursor);
        ws.clock_offset_ms = page.server_time_ms.saturating_sub(plan.client_time_ms);
    }

    ws.clock_offset_ms = ws
        .clock_offset_ms
        .clamp(-24 * 60 * 60 * 1000, 24 * 60 * 60 * 1000);
    let _ = local_now_ms;
    outcome
}

// ----- HTTP client -------------------------------------------------------------------------

fn user_agent() -> String {
    format!("Sol/{CURRENT_VERSION} (sync)")
}

fn http_agent(timeout: Duration) -> ureq::Agent {
    let builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(timeout);
    #[cfg(target_os = "windows")]
    let builder = match ureq::native_tls::TlsConnector::new() {
        Ok(connector) => builder.tls_connector(std::sync::Arc::new(connector)),
        Err(_) => builder,
    };
    builder.build()
}

fn http_json(
    method: &str,
    url: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> Result<(u16, Value), String> {
    let agent = http_agent(Duration::from_secs(30));
    let mut request = agent
        .request(method, url)
        .set("Accept", "application/json")
        .set("User-Agent", &user_agent());
    if let Some(token) = token {
        request = request.set("Authorization", &format!("Bearer {token}"));
    }
    let result = match body {
        Some(body) => request
            .set("Content-Type", "application/json")
            .send_string(&body.to_string()),
        None => request.call(),
    };
    let (status, text) = match result {
        Ok(response) => {
            let status = response.status();
            let text = response
                .into_string()
                .map_err(|e| format!("Couldn't read the sync server response: {e}"))?;
            (status, text)
        }
        Err(ureq::Error::Status(status, response)) => {
            let text = response.into_string().unwrap_or_default();
            (status, text)
        }
        Err(ureq::Error::Transport(transport)) => {
            return Err(format!("Couldn't reach the sync server: {transport}"));
        }
    };
    let value = if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&text).unwrap_or(Value::String(text))
    };
    Ok((status, value))
}

fn error_message(value: &Value) -> Option<String> {
    value
        .get("error_description")
        .or_else(|| value.get("message"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|message| !message.is_empty())
        .map(str::to_string)
        .or_else(|| {
            let errors = value.get("errors")?.as_object()?;
            errors
                .values()
                .filter_map(Value::as_array)
                .flatten()
                .find_map(Value::as_str)
                .map(str::to_string)
        })
}

fn parse_auth_exchange(value: &Value) -> Result<AuthExchange, String> {
    let token = value
        .get("token")
        .and_then(Value::as_str)
        .ok_or_else(|| "The sync server returned no token.".to_string())?;
    let expires_at = value
        .get("expires_at")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let user = value
        .get("user")
        .cloned()
        .ok_or_else(|| "The sync server returned no account profile.".to_string())?;
    let user: AccountProfile = serde_json::from_value(user)
        .map_err(|e| format!("Unexpected account profile from the sync server: {e}"))?;
    Ok(AuthExchange {
        token: token.to_string(),
        expires_at,
        user,
    })
}

pub fn start_auth_request(
    base_url: &str,
    state: &str,
    code_challenge: &str,
    device_name: &str,
) -> Result<String, String> {
    let url = format!("{}/api/auth/ocean/start", base_url.trim_end_matches('/'));
    let (status, value) = http_json(
        "POST",
        &url,
        None,
        Some(&json!({
            "state": state,
            "code_challenge": code_challenge,
            "code_challenge_method": "S256",
            "redirect_uri": OAUTH_REDIRECT_URI,
            "device_name": device_name,
        })),
    )?;
    if status == 200 || status == 201 {
        value
            .get("authorize_url")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "The sync server returned no Ocean sign-in URL.".to_string())
    } else {
        Err(error_message(&value).unwrap_or_else(|| {
            format!("The sync server couldn't start Ocean sign-in (HTTP {status}).")
        }))
    }
}

pub fn exchange_auth_code_request(
    base_url: &str,
    code: &str,
    verifier: &str,
    device_id: &str,
) -> Result<AuthExchange, String> {
    let url = format!("{}/api/auth/token", base_url.trim_end_matches('/'));
    let (status, value) = http_json(
        "POST",
        &url,
        None,
        Some(&json!({
            "code": code,
            "code_verifier": verifier,
            "redirect_uri": OAUTH_REDIRECT_URI,
            "device_id": device_id,
        })),
    )?;
    if status == 200 || status == 201 {
        parse_auth_exchange(&value)
    } else {
        Err(error_message(&value)
            .unwrap_or_else(|| format!("The sync server couldn't finish sign-in (HTTP {status}).")))
    }
}

pub fn refresh_token_request(base_url: &str, token: &str) -> Result<AuthExchange, SyncFetchError> {
    let url = format!("{}/api/auth/refresh", base_url.trim_end_matches('/'));
    let (status, value) = http_json("POST", &url, Some(token), None).map_err(|_| {
        SyncFetchError::Other("Couldn't reach the sync server to refresh the session.".into())
    })?;
    if status == 401 {
        return Err(SyncFetchError::Unauthorized(
            "Your session expired. Sign in again to keep syncing.".into(),
        ));
    }
    if status == 200 {
        parse_auth_exchange(&value).map_err(SyncFetchError::Other)
    } else {
        Err(SyncFetchError::Other(error_message(&value).unwrap_or_else(
            || format!("The sync server couldn't refresh the session (HTTP {status})."),
        )))
    }
}

fn sync_http(base_url: &str, token: &str, body: &Value) -> Result<(u16, Value), String> {
    let url = format!("{}/api/sync", base_url.trim_end_matches('/'));
    http_json("POST", &url, Some(token), Some(body))
}

fn parse_sync_response(value: Value) -> Result<SyncWireResponse, String> {
    serde_json::from_value(value).map_err(|e| format!("Unexpected sync response: {e}"))
}

/// Sends planned changes, refreshes an expired token once, and drains paginated pull results.
/// Blocking; call from a worker thread.
#[allow(clippy::result_large_err)]
pub fn fetch_sync(
    base_url: &str,
    token: &str,
    device_id: &str,
    cursor: i64,
    client_time_ms: i64,
    changes: &[SyncChange],
) -> Result<SyncFetch, SyncFailure> {
    let mut active_token = token.to_string();
    let mut refreshed: Option<AuthExchange> = None;
    let mut refresh_attempted = false;
    let mut pages = Vec::new();
    let mut next_cursor = cursor;
    let mut pending_changes: Option<&[SyncChange]> = Some(changes);

    loop {
        if pages.len() >= 100 {
            return Err(SyncFailure {
                error: SyncFetchError::Other("The sync server returned too many pages.".into()),
                refreshed,
            });
        }
        let body = json!({
            "device_id": device_id,
            "cursor": next_cursor,
            "client_time_ms": client_time_ms,
            "changes": pending_changes
                .map(|changes| changes.iter().map(SyncChange::to_wire).collect::<Vec<_>>())
                .unwrap_or_default(),
        });
        let (mut status, mut value) =
            sync_http(base_url, &active_token, &body).map_err(|message| SyncFailure {
                error: SyncFetchError::Other(message),
                refreshed: refreshed.clone(),
            })?;

        if status == 401 && !refresh_attempted {
            refresh_attempted = true;
            let session = match refresh_token_request(base_url, &active_token) {
                Ok(session) => session,
                Err(error) => {
                    return Err(SyncFailure { error, refreshed });
                }
            };
            active_token = session.token.clone();
            refreshed = Some(session);
            let (retry_status, retry_value) =
                sync_http(base_url, &active_token, &body).map_err(|message| SyncFailure {
                    error: SyncFetchError::Other(message),
                    refreshed: refreshed.clone(),
                })?;
            status = retry_status;
            value = retry_value;
        }

        if status == 401 {
            return Err(SyncFailure {
                error: SyncFetchError::Unauthorized(
                    "Your session expired. Sign in again to keep syncing.".into(),
                ),
                refreshed,
            });
        }
        if status != 200 {
            return Err(SyncFailure {
                error: SyncFetchError::Other(
                    error_message(&value)
                        .unwrap_or_else(|| format!("The sync server returned HTTP {status}.")),
                ),
                refreshed,
            });
        }

        let page = match parse_sync_response(value) {
            Ok(page) => page,
            Err(message) => {
                return Err(SyncFailure {
                    error: SyncFetchError::Other(message),
                    refreshed,
                });
            }
        };
        let cursor_after = page.cursor;
        let has_more = page.has_more;
        pages.push(page);
        pending_changes = None;
        if !has_more {
            break;
        }
        next_cursor = cursor_after;
    }

    Ok(SyncFetch { pages, refreshed })
}

/// Best-effort logout on the server (token revocation); never blocks or reports failures.
pub fn logout_request(base_url: &str, token: &str) {
    let url = format!("{}/api/auth/logout", base_url.trim_end_matches('/'));
    let _ = http_json("POST", &url, Some(token), None);
}

// Ocean CDN avatars can be multi-megabyte photos (e.g. 3054×3109 JPEG ≈ 2.6 MB),
// so leave a generous cap while still rejecting absurdly large downloads.
const MAX_AVATAR_BYTES: usize = 10 * 1024 * 1024;

/// Avatars are fetched without credentials and only over HTTPS (HTTP is allowed for local dev).
pub fn allowed_avatar_url(url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    match parsed.scheme() {
        "https" => true,
        "http" => parsed
            .host_str()
            .is_some_and(|host| matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")),
        _ => false,
    }
}

/// Downloads an Ocean/R2/S3 avatar image. No API token or cookies are sent.
pub fn fetch_avatar_bytes(url: &str) -> Result<Vec<u8>, String> {
    if url.len() > 2048 || !allowed_avatar_url(url) {
        return Err("Avatar URL is not allowed.".into());
    }
    let agent = http_agent(Duration::from_secs(12));
    let response = agent
        .get(url)
        .set("Accept", "image/*")
        .set("User-Agent", &user_agent())
        .call()
        .map_err(|_| "Couldn't download the profile photo.".to_string())?;
    if !allowed_avatar_url(response.get_url()) {
        return Err("Profile photo redirected to an insecure address.".into());
    }
    if response.status() != 200 {
        return Err(format!(
            "Profile photo returned HTTP {}.",
            response.status()
        ));
    }
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_AVATAR_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Couldn't read the profile photo.".to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_AVATAR_BYTES {
        return Err("Profile photo is empty or too large.".into());
    }
    Ok(bytes)
}

fn parse_sessions_response(value: &Value) -> Result<Vec<AccountSession>, String> {
    let sessions = value
        .get("sessions")
        .cloned()
        .ok_or_else(|| "The sync server returned an unexpected device list.".to_string())?;
    serde_json::from_value::<Vec<AccountSession>>(sessions)
        .map_err(|error| format!("Couldn't read the device list: {error}"))
}

/// Lists the signed-in account's device sessions.
pub fn fetch_sessions_request(base_url: &str, token: &str) -> Result<Vec<AccountSession>, String> {
    let url = format!("{}/api/auth/sessions", base_url.trim_end_matches('/'));
    let (status, value) = http_json("GET", &url, Some(token), None)?;
    if status == 200 {
        parse_sessions_response(&value)
    } else if status == 401 {
        Err("Your session expired. Sign in again to keep syncing.".into())
    } else {
        Err(error_message(&value)
            .unwrap_or_else(|| format!("Couldn't load your devices (HTTP {status}).")))
    }
}

/// Signs the given device sessions out, then returns the refreshed session list.
pub fn revoke_sessions_request(
    base_url: &str,
    token: &str,
    session_ids: &[i64],
) -> Result<Vec<AccountSession>, String> {
    for id in session_ids {
        let url = format!("{}/api/auth/sessions/{id}", base_url.trim_end_matches('/'));
        let (status, value) = http_json("DELETE", &url, Some(token), None)?;
        if status == 401 {
            return Err("Your session expired. Sign in again to keep syncing.".into());
        }
        if status != 204 && status != 200 && status != 404 {
            return Err(error_message(&value)
                .unwrap_or_else(|| format!("Couldn't sign that device out (HTTP {status}).")));
        }
    }
    fetch_sessions_request(base_url, token)
}

fn parse_mcp_tokens_response(value: &Value) -> Result<Vec<McpToken>, String> {
    let tokens = value
        .get("tokens")
        .cloned()
        .ok_or_else(|| "Couldn't read your MCP keys.".to_string())?;
    serde_json::from_value::<Vec<McpToken>>(tokens)
        .map_err(|_| "Couldn't read your MCP keys.".to_string())
}

/// Lists the signed-in account's personal MCP keys.
pub fn fetch_mcp_tokens_request(base_url: &str, token: &str) -> Result<Vec<McpToken>, String> {
    let url = format!("{}/api/mcp/tokens", base_url.trim_end_matches('/'));
    let (status, value) = http_json("GET", &url, Some(token), None)?;
    if status == 200 {
        parse_mcp_tokens_response(&value)
    } else if status == 401 {
        Err("Your session expired. Sign in again to keep syncing.".into())
    } else {
        Err(error_message(&value).unwrap_or_else(|| "Couldn't load your MCP keys.".into()))
    }
}

/// Creates one personal MCP key with read and write access.
pub fn create_mcp_token_request(
    base_url: &str,
    token: &str,
    name: &str,
) -> Result<CreatedMcpToken, String> {
    let url = format!("{}/api/mcp/tokens", base_url.trim_end_matches('/'));
    let (status, value) = http_json(
        "POST",
        &url,
        Some(token),
        Some(&json!({
            "name": name,
            "scopes": ["read", "write"],
        })),
    )?;
    if status == 201 || status == 200 {
        serde_json::from_value(value).map_err(|_| "Couldn't read the new MCP key.".to_string())
    } else if status == 401 {
        Err("Your session expired. Sign in again to keep syncing.".into())
    } else {
        Err(error_message(&value).unwrap_or_else(|| "Couldn't generate an MCP key.".into()))
    }
}

/// Revokes one personal MCP key; already-removed keys count as revoked.
pub fn revoke_mcp_token_request(base_url: &str, token: &str, key_id: i64) -> Result<(), String> {
    let url = format!("{}/api/mcp/tokens/{key_id}", base_url.trim_end_matches('/'));
    let (status, value) = http_json("DELETE", &url, Some(token), None)?;
    if status == 204 || status == 200 || status == 404 {
        Ok(())
    } else if status == 401 {
        Err("Your session expired. Sign in again to keep syncing.".into())
    } else {
        Err(error_message(&value).unwrap_or_else(|| "Couldn't revoke that MCP key.".into()))
    }
}

/// Public helper: resolves the backend UUID mapped to a local Sol entity, if any.
/// Resolves a remote UUID back to its local record id.
pub fn mapped_local_id(ws: &WorkspaceSync, kind: SyncKind, remote_id: &str) -> Option<u64> {
    mapping_local(ws, kind, remote_id)
}

pub fn mapped_remote_id(ws: &WorkspaceSync, kind: SyncKind, local_id: u64) -> Option<String> {
    find_remote(ws, kind, local_id).map(str::to_string)
}

/// Public helper: creates backend UUID mappings for every unsynced local entity.
pub fn ensure_mappings(store: &Store, ws: &mut WorkspaceSync) {
    ensure_all_mappings(store, ws);
}

// ----- sharing & live collaboration ---------------------------------------------------------

pub const PERMISSION_READ: &str = "read";
pub const PERMISSION_EDIT: &str = "edit";
pub const PERMISSION_DELETE: &str = "delete";

fn default_permission() -> String {
    PERMISSION_EDIT.to_string()
}

fn default_true() -> bool {
    true
}

/// Normalizes API permission strings; unknown/missing values stay on the safe editable default.
pub fn normalize_permission(value: &str) -> &'static str {
    match value.trim().to_ascii_lowercase().as_str() {
        PERMISSION_READ | "read_only" | "readonly" | "view" | "view_only" => PERMISSION_READ,
        PERMISSION_DELETE | "deletable" | "edit_delete" => PERMISSION_DELETE,
        _ => PERMISSION_EDIT,
    }
}

/// Short non-technical label for sharing rows, invitations, and shared page badges.
pub fn permission_label(value: &str) -> &'static str {
    match normalize_permission(value) {
        PERMISSION_READ => "View only",
        PERMISSION_DELETE => "Can edit & delete",
        _ => "Can edit",
    }
}

pub fn permission_can_edit(value: &str) -> bool {
    normalize_permission(value) != PERMISSION_READ
}

pub fn permission_can_delete(value: &str) -> bool {
    normalize_permission(value) == PERMISSION_DELETE
}

/// Cycles permissions for the compact share-row control: view -> edit -> edit & delete -> view.
pub fn next_permission(value: &str) -> &'static str {
    match normalize_permission(value) {
        PERMISSION_READ => PERMISSION_EDIT,
        PERMISSION_DELETE => PERMISSION_READ,
        _ => PERMISSION_DELETE,
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedWithMe {
    pub groups: Vec<SharedGroup>,
    pub pages: Vec<SharedPage>,
    #[serde(default)]
    pub events: Vec<SharedEvent>,
    #[serde(default)]
    pub todo_groups: Vec<SharedTodoGroup>,
    #[serde(default)]
    pub todos: Vec<SharedTodo>,
    #[serde(default)]
    pub alarm_groups: Vec<SharedAlarmGroup>,
    #[serde(default)]
    pub alarms: Vec<SharedAlarm>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedByMe {
    pub pages: Vec<String>,
    pub groups: Vec<String>,
    pub events: Vec<String>,
    #[serde(default)]
    pub todos: Vec<String>,
    #[serde(default)]
    pub todo_groups: Vec<String>,
    #[serde(default)]
    pub alarms: Vec<String>,
    #[serde(default)]
    pub alarm_groups: Vec<String>,
}

/// Read-only calendar event shared by another Sol account.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedEvent {
    pub owner_user_id: i64,
    pub owner_name: String,
    pub owner_email: String,
    pub event_id: String,
    pub title: String,
    pub notes: String,
    pub location: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub all_day: bool,
    pub repeat: String,
    pub color: String,
    pub reminder_offset_min: Option<i32>,
    pub permission: String,
}

impl SharedEvent {
    pub fn repeat_kind(&self) -> crate::model::CalendarRepeat {
        match self.repeat.as_str() {
            "daily" => crate::model::CalendarRepeat::Daily,
            "weekly" => crate::model::CalendarRepeat::Weekly,
            "monthly" => crate::model::CalendarRepeat::Monthly,
            "yearly" => crate::model::CalendarRepeat::Yearly,
            _ => crate::model::CalendarRepeat::None,
        }
    }

    pub fn color_kind(&self) -> crate::model::CalendarColor {
        match self.color.as_str() {
            "green" => crate::model::CalendarColor::Green,
            "amber" => crate::model::CalendarColor::Amber,
            "rose" => crate::model::CalendarColor::Rose,
            "violet" => crate::model::CalendarColor::Violet,
            _ => crate::model::CalendarColor::Blue,
        }
    }

    pub fn owner_label(&self) -> String {
        if self.owner_name.trim().is_empty() {
            self.owner_email.clone()
        } else {
            self.owner_name.trim().to_string()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SharedTodoKey {
    pub owner_user_id: i64,
    pub todo_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SharedAlarmKey {
    pub owner_user_id: i64,
    pub alarm_id: String,
}

fn shared_priority(value: &str) -> crate::model::Priority {
    match value.trim().to_ascii_lowercase().as_str() {
        "low" => crate::model::Priority::Low,
        "high" => crate::model::Priority::High,
        "critical" => crate::model::Priority::Critical,
        _ => crate::model::Priority::Medium,
    }
}

pub fn priority_wire(priority: crate::model::Priority) -> &'static str {
    match priority {
        crate::model::Priority::Low => "low",
        crate::model::Priority::Medium => "medium",
        crate::model::Priority::High => "high",
        crate::model::Priority::Critical => "critical",
    }
}

pub fn shared_priority_label(value: &str) -> &'static str {
    shared_priority(value).label()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedTodoGroup {
    pub owner_user_id: i64,
    pub owner_name: String,
    pub owner_email: String,
    pub group_id: String,
    pub name: String,
    pub collapsed: bool,
    pub created_ms: i64,
    #[serde(default = "default_permission")]
    pub permission: String,
}

impl SharedTodoGroup {
    pub fn owner_label(&self) -> String {
        if self.owner_name.trim().is_empty() {
            self.owner_email.clone()
        } else {
            self.owner_name.trim().to_string()
        }
    }

    pub fn can_edit(&self) -> bool {
        permission_can_edit(&self.permission)
    }

    pub fn can_delete(&self) -> bool {
        permission_can_delete(&self.permission)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedTodo {
    pub owner_user_id: i64,
    pub owner_name: String,
    pub owner_email: String,
    pub todo_id: String,
    pub group_id: Option<String>,
    pub shared_via_group: bool,
    pub title: String,
    pub done: bool,
    pub priority: String,
    pub created_ms: i64,
    pub completed_ms: Option<i64>,
    pub due_ms: Option<i64>,
    pub remind_ms: Option<i64>,
    pub reminder_offset_min: Option<i32>,
    #[serde(default)]
    pub repeat: Option<serde_json::Value>,
    #[serde(default)]
    pub series_id: Option<String>,
    #[serde(default)]
    pub occurrence_due_ms: Option<i64>,
    pub order: i64,
    #[serde(default = "default_permission")]
    pub permission: String,
}

impl SharedTodo {
    pub fn key(&self) -> SharedTodoKey {
        SharedTodoKey {
            owner_user_id: self.owner_user_id,
            todo_id: self.todo_id.clone(),
        }
    }

    pub fn owner_label(&self) -> String {
        if self.owner_name.trim().is_empty() {
            self.owner_email.clone()
        } else {
            self.owner_name.trim().to_string()
        }
    }

    pub fn can_edit(&self) -> bool {
        permission_can_edit(&self.permission)
    }

    pub fn can_delete(&self) -> bool {
        permission_can_delete(&self.permission)
    }

    pub fn priority_enum(&self) -> crate::model::Priority {
        shared_priority(&self.priority)
    }

    pub fn to_todo(&self) -> crate::model::Todo {
        crate::model::Todo {
            id: 0,
            title: self.title.clone(),
            done: self.done,
            priority: self.priority_enum(),
            created_ms: self.created_ms,
            completed_ms: self.completed_ms,
            group_id: None,
            due_ms: self.due_ms,
            remind_ms: self.remind_ms,
            reminder_offset_min: self.reminder_offset_min,
            reminded_for_ms: None,
            repeat: self
                .repeat
                .as_ref()
                .and_then(|value| serde_json::from_value(value.clone()).ok()),
            series_id: self.series_id.clone(),
            occurrence_due_ms: self.occurrence_due_ms,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedAlarmGroup {
    pub owner_user_id: i64,
    pub owner_name: String,
    pub owner_email: String,
    pub group_id: String,
    pub name: String,
    pub collapsed: bool,
    pub created_ms: i64,
    #[serde(default = "default_permission")]
    pub permission: String,
}

impl SharedAlarmGroup {
    pub fn owner_label(&self) -> String {
        if self.owner_name.trim().is_empty() {
            self.owner_email.clone()
        } else {
            self.owner_name.trim().to_string()
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedAlarm {
    pub owner_user_id: i64,
    pub owner_name: String,
    pub owner_email: String,
    pub alarm_id: String,
    pub group_id: Option<String>,
    pub shared_via_group: bool,
    pub label: String,
    pub hour: u8,
    pub minute: u8,
    pub priority: String,
    pub repeat: u8,
    pub once_date: Option<String>,
    pub monthly_day: Option<u8>,
    pub enabled: bool,
    pub snooze_until_ms: Option<i64>,
    pub created_ms: i64,
    pub order: i64,
    #[serde(default = "default_permission")]
    pub permission: String,
}

impl SharedAlarm {
    pub fn key(&self) -> SharedAlarmKey {
        SharedAlarmKey {
            owner_user_id: self.owner_user_id,
            alarm_id: self.alarm_id.clone(),
        }
    }

    pub fn owner_label(&self) -> String {
        if self.owner_name.trim().is_empty() {
            self.owner_email.clone()
        } else {
            self.owner_name.trim().to_string()
        }
    }

    pub fn to_alarm(&self) -> crate::model::Alarm {
        crate::model::Alarm {
            id: 0,
            label: self.label.clone(),
            hour: self.hour.min(23),
            minute: self.minute.min(59),
            priority: shared_priority(&self.priority),
            repeat: crate::model::Repeat(self.repeat & crate::model::Repeat::ALL_DAYS),
            once_date: self
                .once_date
                .as_deref()
                .and_then(|date| chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
            monthly_day: self.monthly_day.map(|day| day.clamp(1, 31)),
            enabled: self.enabled,
            snooze_until_ms: self.snooze_until_ms,
            created_ms: self.created_ms,
            group_id: None,
        }
    }

    pub fn display_label(&self) -> String {
        let trimmed = self.label.trim();
        if trimmed.is_empty() {
            "Alarm".to_string()
        } else {
            trimmed.to_string()
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedWorkspace {
    pub with_me: SharedWithMe,
    pub by_me: SharedByMe,
    pub invitations: Vec<InvitationRecord>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DirectoryUser {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct InvitationRecord {
    pub id: i64,
    #[serde(default)]
    pub owner_user_id: i64,
    pub kind: String,
    pub resource_id: String,
    pub owner_name: String,
    pub owner_email: String,
    pub title: String,
    pub page_count: i64,
    #[serde(default = "default_permission")]
    pub permission: String,
}

fn default_share_status() -> String {
    "accepted".to_string()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedGroup {
    pub owner_user_id: i64,
    pub owner_name: String,
    pub owner_email: String,
    pub group_id: String,
    pub name: String,
    pub collapsed: bool,
    pub created_ms: i64,
    #[serde(default = "default_permission")]
    pub permission: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharedPage {
    pub owner_user_id: i64,
    pub owner_name: String,
    pub owner_email: String,
    pub page_id: String,
    pub group_id: Option<String>,
    pub shared_via_group: bool,
    pub title: String,
    pub body: String,
    pub pinned: bool,
    pub created_ms: i64,
    pub updated_ms: i64,
    pub order: i64,
    #[serde(default = "default_permission")]
    pub permission: String,
}

impl SharedPage {
    pub fn can_edit(&self) -> bool {
        permission_can_edit(&self.permission)
    }

    pub fn can_delete(&self) -> bool {
        permission_can_delete(&self.permission)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ShareRecord {
    pub id: i64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub resource_id: String,
    pub email: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub linked: bool,
    #[serde(default = "default_share_status")]
    pub status: String,
    #[serde(default = "default_permission")]
    pub permission: String,
}

impl ShareRecord {
    pub fn pending(&self) -> bool {
        self.status == "pending"
    }

    pub fn can_edit(&self) -> bool {
        permission_can_edit(&self.permission)
    }

    pub fn can_delete(&self) -> bool {
        permission_can_delete(&self.permission)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CollabPage {
    pub page_id: String,
    pub owner_user_id: i64,
    pub title: String,
    pub body: String,
    pub rev: i64,
    pub updated_ms: i64,
    pub can_delete: bool,
    #[serde(default = "default_true")]
    pub can_edit: bool,
    #[serde(default = "default_permission")]
    pub permission: String,
}

impl CollabPage {
    pub fn editable(&self) -> bool {
        self.can_edit && permission_can_edit(&self.permission)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CollabPresence {
    pub user_id: i64,
    pub name: String,
    pub email: String,
    pub device_id: String,
    pub field: Option<String>,
    pub typing: bool,
    pub cursor: Option<i64>,
    pub selection_end: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CollabPoll {
    pub available: bool,
    pub page: CollabPage,
    pub presence: Vec<CollabPresence>,
    pub conflict_title: bool,
    pub conflict_body: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CollabPollRequest {
    pub owner_user_id: i64,
    pub device_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub typing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection_end: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub push_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub push_title_base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub push_body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub push_body_base: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CollabPollError {
    /// The page was deleted, revoked, or is no longer shared with this account.
    Unavailable(String),
    Unauthorized(String),
    Other(String),
}

fn api_error(status: u16, value: &Value, fallback: &str) -> String {
    if status == 401 {
        "Your session expired. Sign in again to keep syncing.".into()
    } else if status >= 500 {
        "Sharing is having trouble right now. Please try again in a moment.".into()
    } else {
        error_message(value).unwrap_or_else(|| format!("{fallback} (HTTP {status})."))
    }
}

/// Maps transport-level sharing errors to calm user-facing copy, leaving backend messages as-is.
pub fn friendly_share_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("couldn't reach")
        || lower.contains("could not reach")
        || lower.contains("transport")
        || lower.contains("timed out")
        || lower.contains("connection")
    {
        "Can't reach sharing right now. Check your internet connection and try again.".into()
    } else {
        raw.to_string()
    }
}

pub fn fetch_shared_workspace_request(
    base_url: &str,
    token: &str,
) -> Result<SharedWorkspace, String> {
    let url = format!("{}/api/shared", base_url.trim_end_matches('/'));
    let (status, value) = http_json("GET", &url, Some(token), None)?;
    if status == 200 {
        serde_json::from_value::<SharedWorkspace>(value)
            .map_err(|error| format!("Couldn't read shared pages: {error}"))
    } else {
        Err(api_error(status, &value, "Couldn't load shared pages"))
    }
}

pub fn fetch_shares_request(
    base_url: &str,
    token: &str,
    kind: &str,
    resource_id: &str,
) -> Result<Vec<ShareRecord>, String> {
    let url = format!(
        "{}/api/shares/{kind}/{resource_id}",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("GET", &url, Some(token), None)?;
    if status != 200 {
        return Err(api_error(status, &value, "Couldn't load who has access"));
    }
    let shares = value
        .get("shares")
        .cloned()
        .ok_or_else(|| "Couldn't read who has access.".to_string())?;
    serde_json::from_value::<Vec<ShareRecord>>(shares)
        .map_err(|error| format!("Couldn't read who has access: {error}"))
}

pub fn create_share_request(
    base_url: &str,
    token: &str,
    kind: &str,
    resource_id: &str,
    email: &str,
    permission: &str,
) -> Result<ShareRecord, String> {
    let url = format!("{}/api/shares", base_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "kind": kind,
        "resource_id": resource_id,
        "email": email,
        "permission": normalize_permission(permission),
    });
    let (status, value) = http_json("POST", &url, Some(token), Some(&body))?;
    if status == 201 || status == 200 {
        serde_json::from_value::<ShareRecord>(value)
            .map_err(|error| format!("Couldn't read the new share: {error}"))
    } else {
        Err(api_error(status, &value, "Couldn't share this page"))
    }
}

pub fn update_share_permission_request(
    base_url: &str,
    token: &str,
    share_id: i64,
    permission: &str,
) -> Result<ShareRecord, String> {
    let url = format!("{}/api/shares/{share_id}", base_url.trim_end_matches('/'));
    let body = serde_json::json!({ "permission": normalize_permission(permission) });
    let (status, value) = http_json("PATCH", &url, Some(token), Some(&body))?;
    if status == 200 {
        serde_json::from_value::<ShareRecord>(value)
            .map_err(|error| format!("Couldn't read the updated share: {error}"))
    } else {
        Err(api_error(status, &value, "Couldn't update permission"))
    }
}

pub fn delete_shared_page_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    page_id: &str,
) -> Result<(), String> {
    let url = format!(
        "{}/api/collab/pages/{page_id}?owner_user_id={owner_user_id}",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("DELETE", &url, Some(token), None)?;
    if status == 204 || status == 200 || status == 404 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't delete this page"))
    }
}

pub fn delete_share_request(base_url: &str, token: &str, share_id: i64) -> Result<(), String> {
    let url = format!("{}/api/shares/{share_id}", base_url.trim_end_matches('/'));
    let (status, value) = http_json("DELETE", &url, Some(token), None)?;
    if status == 204 || status == 200 || status == 404 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't remove access"))
    }
}

/// Local optimistic/action request for a shared to-do partial update.
pub fn update_shared_todo_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    todo_id: &str,
    patch: &serde_json::Value,
) -> Result<(), String> {
    let url = format!(
        "{}/api/shared/todos/{todo_id}?owner_user_id={owner_user_id}",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("PATCH", &url, Some(token), Some(patch))?;
    if status == 200 || status == 204 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't update this to-do"))
    }
}

pub fn delete_shared_todo_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    todo_id: &str,
) -> Result<(), String> {
    let url = format!(
        "{}/api/shared/todos/{todo_id}?owner_user_id={owner_user_id}",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("DELETE", &url, Some(token), None)?;
    if status == 204 || status == 200 || status == 404 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't delete this to-do"))
    }
}

pub fn create_shared_todo_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    group_id: &str,
    data: &serde_json::Value,
) -> Result<String, String> {
    let url = format!(
        "{}/api/shared/todo-groups/{group_id}/todos?owner_user_id={owner_user_id}",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("POST", &url, Some(token), Some(data))?;
    if status == 200 || status == 201 {
        value
            .get("id")
            .and_then(|id| id.as_str())
            .map(str::to_string)
            .ok_or_else(|| "Couldn't read the new to-do.".to_string())
    } else {
        Err(api_error(status, &value, "Couldn't add this to-do"))
    }
}

pub fn update_shared_alarm_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    alarm_id: &str,
    patch: &serde_json::Value,
) -> Result<(), String> {
    let url = format!(
        "{}/api/shared/alarms/{alarm_id}?owner_user_id={owner_user_id}",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("PATCH", &url, Some(token), Some(patch))?;
    if status == 200 || status == 204 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't update this alarm"))
    }
}

pub fn delete_shared_alarm_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    alarm_id: &str,
) -> Result<(), String> {
    let url = format!(
        "{}/api/shared/alarms/{alarm_id}?owner_user_id={owner_user_id}",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("DELETE", &url, Some(token), None)?;
    if status == 204 || status == 200 || status == 404 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't delete this alarm"))
    }
}

pub fn create_shared_alarm_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    group_id: &str,
    data: &serde_json::Value,
) -> Result<String, String> {
    let url = format!(
        "{}/api/shared/alarm-groups/{group_id}/alarms?owner_user_id={owner_user_id}",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("POST", &url, Some(token), Some(data))?;
    if status == 200 || status == 201 {
        value
            .get("id")
            .and_then(|id| id.as_str())
            .map(str::to_string)
            .ok_or_else(|| "Couldn't read the new alarm.".to_string())
    } else {
        Err(api_error(status, &value, "Couldn't add this alarm"))
    }
}

pub fn search_users_request(
    base_url: &str,
    token: &str,
    query: &str,
) -> Result<Vec<DirectoryUser>, String> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let url = format!(
        "{}/api/users/search?q={encoded}",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("GET", &url, Some(token), None)?;
    if status != 200 {
        return Err(api_error(status, &value, "Couldn't search for people"));
    }
    let users = value
        .get("users")
        .cloned()
        .ok_or_else(|| "Couldn't read people suggestions.".to_string())?;
    serde_json::from_value::<Vec<DirectoryUser>>(users)
        .map_err(|error| format!("Couldn't read people suggestions: {error}"))
}

pub fn accept_invitation_request(base_url: &str, token: &str, id: i64) -> Result<(), String> {
    let url = format!(
        "{}/api/invitations/{id}/accept",
        base_url.trim_end_matches('/')
    );
    let body = serde_json::json!({});
    let (status, value) = http_json("POST", &url, Some(token), Some(&body))?;
    if status == 200 || status == 204 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't accept the invitation"))
    }
}

pub fn decline_invitation_request(base_url: &str, token: &str, id: i64) -> Result<(), String> {
    let url = format!(
        "{}/api/invitations/{id}/decline",
        base_url.trim_end_matches('/')
    );
    let body = serde_json::json!({});
    let (status, value) = http_json("POST", &url, Some(token), Some(&body))?;
    if status == 200 || status == 204 || status == 404 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't decline the invitation"))
    }
}

pub fn collab_poll_request(
    base_url: &str,
    token: &str,
    page_id: &str,
    body: &CollabPollRequest,
) -> Result<CollabPoll, CollabPollError> {
    let url = format!(
        "{}/api/collab/pages/{page_id}",
        base_url.trim_end_matches('/')
    );
    let value = serde_json::to_value(body).map_err(|error| {
        CollabPollError::Other(format!("Couldn't prepare live updates: {error}"))
    })?;
    let (status, response) = http_json("POST", &url, Some(token), Some(&value))
        .map_err(|error| CollabPollError::Other(friendly_share_error(&error)))?;
    if status == 200 {
        serde_json::from_value::<CollabPoll>(response)
            .map_err(|error| CollabPollError::Other(format!("Couldn't read live updates: {error}")))
    } else if status == 401 {
        Err(CollabPollError::Unauthorized(
            "Your session expired. Sign in again to keep syncing.".into(),
        ))
    } else if status == 403 || status == 404 {
        Err(CollabPollError::Unavailable(
            error_message(&response)
                .unwrap_or_else(|| "This page isn't shared with you anymore.".into()),
        ))
    } else {
        Err(CollabPollError::Other(api_error(
            status,
            &response,
            "Couldn't refresh this shared page",
        )))
    }
}
// ----- unit tests --------------------------------------------------------------------------

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::model::{Store, demo_now_ms};

    fn note_payload_for(store: &Store, note_id: u64) -> Value {
        let note = store.note(note_id).unwrap();
        to_value(&NotePayload {
            title: note.title.clone(),
            body: note.body.clone(),
            pinned: note.pinned,
            created_ms: note.created_ms,
            updated_ms: note.updated_ms,
            group_id: None,
            order: note.order,
            trashed_ms: note.trashed_ms,
            trashed_by: note.trashed_by.clone(),
        })
    }

    #[test]
    fn pkce_challenge_matches_rfc_7636_example() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let (verifier, challenge) = generate_pkce();
        assert!((43..=128).contains(&verifier.len()));
        assert_eq!(pkce_challenge(&verifier), challenge);
        assert!(verifier.bytes().all(|b| b.is_ascii_alphanumeric()));
        assert_eq!(challenge.len(), 43);
    }

    #[test]
    fn auth_callback_parsing_accepts_sol_links_only() {
        let callback = parse_auth_callback(
            "sol://auth/callback?code=abc123&state=xyz&error=&error_description=",
        )
        .expect("callback");
        assert_eq!(callback.code.as_deref(), Some("abc123"));
        assert_eq!(callback.state.as_deref(), Some("xyz"));
        assert!(parse_auth_callback("sol://notification/1?rune.action=snooze").is_none());
        assert!(parse_auth_callback("https://auth/callback?code=abc").is_none());
        assert!(parse_auth_callback("not a url").is_none());
        let error = parse_auth_callback(
            "sol://auth/callback?error=access_denied&error_description=User+cancelled&state=xyz",
        )
        .unwrap();
        assert_eq!(error.error.as_deref(), Some("access_denied"));
        assert_eq!(error.error_description.as_deref(), Some("User cancelled"));
    }

    #[test]
    fn first_sync_is_pull_only_then_plans_all_local_entities() {
        let mut store = Store::fresh(demo_now_ms());
        store.add_todo("Buy milk", demo_now_ms());
        let mut ws = WorkspaceSync::default();
        ws.initialized = true;
        let plan = prepare_sync(&store, &mut ws, 1_000_000);
        assert!(!plan.pull_only);
        assert_eq!(plan.total_changes, 3, "note, todo, settings");
        assert!(plan.changes.iter().all(|change| !change.deleted));
        assert_eq!(ws.mappings.len(), 2, "note and todo mappings, groups none");

        let mut fresh = WorkspaceSync::default();
        let pull = prepare_sync(&Store::fresh(1), &mut fresh, 1_000_000);
        assert!(pull.pull_only);
        assert!(pull.changes.is_empty());
        assert_eq!(pull.total_changes, 0);
    }

    #[test]
    fn planning_detects_edits_deletions_and_increments_timestamps() {
        let mut store = Store::seeded(demo_now_ms());
        let mut ws = WorkspaceSync::default();
        ws.initialized = true;
        let plan = prepare_sync(&store, &mut ws, 1000);
        let accepted: Vec<AcceptedWire> = plan
            .changes
            .iter()
            .enumerate()
            .map(|(i, change)| AcceptedWire {
                kind: change.kind,
                id: change.id.clone(),
                rev: i as i64 + 1,
            })
            .collect();
        let page = SyncWireResponse {
            cursor: accepted.len() as i64,
            has_more: false,
            accepted,
            conflicts: vec![],
            changes: vec![],
            server_time_ms: 1000,
        };
        let outcome = apply_sync_pages(&mut store, &mut ws, "local", &plan, &[page], 1000);
        assert_eq!(outcome.accepted, plan.changes.len());
        assert_eq!(ws.base.len(), plan.changes.len());

        let quiet = prepare_sync(&store, &mut ws, 2000);
        assert_eq!(quiet.total_changes, 0);

        let note_id = store.notes[0].id;
        store.note_mut(note_id).unwrap().title = "Changed".into();
        let todo_id = store.todos.last().unwrap().id;
        store.delete_todo(todo_id);
        let diff = prepare_sync(&store, &mut ws, 2000);
        assert_eq!(diff.total_changes, 2);
        let note_change = diff
            .changes
            .iter()
            .find(|c| c.kind == SyncKind::Note)
            .unwrap();
        assert_eq!(note_change.updated_at, 2000);
        assert!(note_change.updated_at > 1000, "must be newer than base");
        let deletion = diff.changes.iter().find(|c| c.deleted).unwrap();
        assert_eq!(deletion.kind, SyncKind::Todo);
        assert!(deletion.data.is_none());
        assert!(deletion.updated_at > 1000);
    }

    #[test]
    fn applying_remote_records_maps_ids_groups_and_tombstones() {
        let mut store = Store::empty();
        let mut ws = WorkspaceSync::default();
        ws.initialized = true;
        let group_remote = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let note_remote = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
        let group_payload = GroupPayload {
            name: "Work".into(),
            collapsed: false,
            created_ms: 10,
            order: 0,
        };
        let note_payload = NotePayload {
            title: "Remote note".into(),
            body: "Body".into(),
            pinned: true,
            created_ms: 10,
            updated_ms: 20,
            group_id: Some(group_remote.into()),
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        };
        let settings_payload = SettingsPayload {
            theme: ThemePref::Light,
            volume: 30,
            muted: true,
            open_at_startup: false,
            close_to_tray: false,
            todo_sort: TodoSort::Manual,
        };
        let changes = vec![
            WireChange {
                kind: SyncKind::PageGroup,
                id: group_remote.into(),
                rev: 1,
                updated_at: 100,
                deleted: false,
                data: Some(to_value(&group_payload)),
                deleted_at: None,
                device_id: "remote".into(),
            },
            WireChange {
                kind: SyncKind::Note,
                id: note_remote.into(),
                rev: 2,
                updated_at: 100,
                deleted: false,
                data: Some(to_value(&note_payload)),
                deleted_at: None,
                device_id: "remote".into(),
            },
            WireChange {
                kind: SyncKind::Settings,
                id: "settings".into(),
                rev: 3,
                updated_at: 100,
                deleted: false,
                data: Some(to_value(&settings_payload)),
                deleted_at: None,
                device_id: "remote".into(),
            },
        ];
        let page = SyncWireResponse {
            cursor: 3,
            has_more: false,
            accepted: vec![],
            conflicts: vec![],
            changes,
            server_time_ms: 123_000,
        };
        let plan = SyncPlan {
            changes: vec![],
            total_changes: 0,
            client_time_ms: 100_000,
            pull_only: false,
        };
        let outcome =
            apply_sync_pages(&mut store, &mut ws, "local-device", &plan, &[page], 100_000);
        assert!(outcome.store_changed);
        assert_eq!(ws.cursor, 3);
        assert_eq!(ws.clock_offset_ms, 23_000);
        assert_eq!(store.notes.len(), 1);
        let note = &store.notes[0];
        assert_eq!(note.title, "Remote note");
        let local_group = ws
            .mappings
            .get(&format!("page_group:{group_remote}"))
            .copied()
            .unwrap();
        assert_eq!(note.group_id, Some(local_group));
        assert_eq!(store.settings.theme, ThemePref::Light);
        assert_eq!(store.settings.todo_sort, TodoSort::Manual);
        assert_eq!(prepare_sync(&store, &mut ws, 100_000).total_changes, 0);

        let deletion = WireChange {
            kind: SyncKind::PageGroup,
            id: group_remote.into(),
            rev: 4,
            updated_at: 200,
            deleted: true,
            data: None,
            deleted_at: Some(200),
            device_id: "remote".into(),
        };
        let page = SyncWireResponse {
            cursor: 4,
            has_more: false,
            accepted: vec![],
            conflicts: vec![],
            changes: vec![deletion],
            server_time_ms: 130_000,
        };
        apply_sync_pages(&mut store, &mut ws, "local-device", &plan, &[page], 100_000);
        assert!(store.groups.is_empty());
        assert_eq!(store.notes[0].group_id, None);
        assert!(ws.base[&format!("page_group:{group_remote}")].deleted);
    }

    #[test]
    fn own_device_changes_advance_base_without_overwriting_newer_local_edits() {
        let mut store = Store::fresh(1000);
        let note_id = store.notes[0].id;
        let mut ws = WorkspaceSync::default();
        ws.initialized = true;
        let plan = prepare_sync(&store, &mut ws, 1000);
        let note_remote = find_remote(&ws, SyncKind::Note, note_id)
            .unwrap()
            .to_string();
        let mut accepted = Vec::new();
        let mut changes = Vec::new();
        for (i, change) in plan.changes.iter().enumerate() {
            accepted.push(AcceptedWire {
                kind: change.kind,
                id: change.id.clone(),
                rev: i as i64 + 1,
            });
            changes.push(WireChange {
                kind: change.kind,
                id: change.id.clone(),
                rev: i as i64 + 1,
                updated_at: change.updated_at,
                deleted: false,
                data: change.data.clone(),
                deleted_at: None,
                device_id: "local".into(),
            });
        }
        let page = SyncWireResponse {
            cursor: accepted.len() as i64,
            has_more: false,
            accepted,
            conflicts: vec![],
            changes,
            server_time_ms: 1000,
        };
        store.note_mut(note_id).unwrap().title = "Newer local edit".into();
        apply_sync_pages(&mut store, &mut ws, "local", &plan, &[page], 1000);
        assert_eq!(
            store.note(note_id).unwrap().title,
            "Newer local edit",
            "own-device pull entries must not roll back newer local edits"
        );
        let follow = prepare_sync(&store, &mut ws, 2000);
        assert_eq!(
            follow.total_changes, 1,
            "the concurrent edit still needs syncing"
        );
        assert_eq!(follow.changes[0].kind, SyncKind::Note);
        assert_eq!(follow.changes[0].id, note_remote);
    }

    #[test]
    fn conflict_winner_overwrites_local_edit() {
        let mut store = Store::empty();
        let mut ws = WorkspaceSync::default();
        ws.initialized = true;
        let remote = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
        let local_id = store.add_note(10, "Local title", "Local body");
        ws.mappings.insert(format!("note:{remote}"), local_id);
        let current = note_payload_for(&store, local_id);
        let plan = prepare_sync(&store, &mut ws, 1000);
        assert_eq!(plan.changes.len(), 2, "note + settings");
        let mut payload: NotePayload = serde_json::from_value(current).unwrap();
        payload.title = "Server title".into();
        let conflict = WireChange {
            kind: SyncKind::Note,
            id: remote.into(),
            rev: 7,
            updated_at: 5000,
            deleted: false,
            data: Some(to_value(&payload)),
            deleted_at: None,
            device_id: "other".into(),
        };
        let page = SyncWireResponse {
            cursor: 7,
            has_more: false,
            accepted: vec![AcceptedWire {
                kind: SyncKind::Settings,
                id: "settings".into(),
                rev: 1,
            }],
            conflicts: vec![conflict],
            changes: vec![],
            server_time_ms: 2000,
        };
        let outcome = apply_sync_pages(&mut store, &mut ws, "local", &plan, &[page], 2000);
        assert_eq!(outcome.conflicts, 1);
        assert_eq!(store.note(local_id).unwrap().title, "Server title");
        assert_eq!(prepare_sync(&store, &mut ws, 3000).total_changes, 0);
        let stored = &ws.base[&format!("note:{remote}")];
        assert_eq!(stored.rev, 7);
    }

    #[test]
    fn remote_bulk_todos_arriving_in_arbitrary_order_keep_baseline_order() {
        let mut store = Store::empty();
        let mut ws = WorkspaceSync::default();
        ws.initialized = true;
        let mut changes = Vec::new();
        let mut rev = 0;
        // Order values 0..6 are delivered in a scrambled sequence (as UUID-sorted changes are).
        for order in [6_i64, 3, 1, 5, 0, 4, 2] {
            rev += 1;
            let id = format!("00000000-0000-4000-8000-{order:012}");
            let payload = TodoPayload {
                title: format!("Task {order}"),
                done: false,
                priority: WirePriority::Medium,
                created_ms: 1,
                completed_ms: None,
                group_id: None,
                order,
                due_ms: None,
                remind_ms: None,
                reminder_offset_min: None,
                reminded_for_ms: None,
                repeat: None,
                series_id: None,
                occurrence_due_ms: None,
            };
            changes.push(WireChange {
                kind: SyncKind::Todo,
                id,
                rev,
                updated_at: 100,
                deleted: false,
                data: Some(to_value(&payload)),
                deleted_at: None,
                device_id: "remote".into(),
            });
        }
        let page = SyncWireResponse {
            cursor: rev,
            has_more: false,
            accepted: vec![],
            conflicts: vec![],
            changes,
            server_time_ms: 1000,
        };
        let plan = SyncPlan {
            changes: vec![],
            total_changes: 0,
            client_time_ms: 1000,
            pull_only: false,
        };
        apply_sync_pages(&mut store, &mut ws, "local", &plan, &[page], 1000);
        let titles: Vec<_> = store.todos.iter().map(|todo| todo.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Task 0", "Task 1", "Task 2", "Task 3", "Task 4", "Task 5", "Task 6"
            ]
        );
        let pending = prepare_sync(&store, &mut ws, 2000);
        assert_eq!(
            pending.total_changes, 1,
            "only the absent settings record remains"
        );
        assert_eq!(pending.changes[0].kind, SyncKind::Settings);
    }

    #[test]
    fn pristine_store_is_replaced_by_existing_account_data() {
        let mut store = Store::fresh(1);
        let mut ws = WorkspaceSync::default();
        let remote = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
        let payload = NotePayload {
            title: "Existing account note".into(),
            body: "From another device".into(),
            pinned: false,
            created_ms: 1,
            updated_ms: 1,
            group_id: None,
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        };
        let page = SyncWireResponse {
            cursor: 1,
            has_more: false,
            accepted: vec![],
            conflicts: vec![],
            changes: vec![WireChange {
                kind: SyncKind::Note,
                id: remote.into(),
                rev: 1,
                updated_at: 100,
                deleted: false,
                data: Some(to_value(&payload)),
                deleted_at: None,
                device_id: "other".into(),
            }],
            server_time_ms: 1000,
        };
        let plan = SyncPlan {
            changes: vec![],
            total_changes: 0,
            client_time_ms: 1000,
            pull_only: true,
        };
        let outcome = apply_sync_pages(&mut store, &mut ws, "local", &plan, &[page], 1000);
        assert!(outcome.pristine_replaced);
        assert_eq!(store.notes.len(), 1);
        assert_eq!(store.notes[0].title, "Existing account note");
    }

    #[test]
    fn sync_state_round_trips_and_persists_private_state() {
        let dir = std::env::temp_dir().join(format!(
            "sol-sync-store-test-{}-{}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        let store = SyncStore::in_dir(&dir);
        let mut state = SyncState::default();
        state.server_url = "https://sync.example.com".into();
        state.device_id = "device-1".into();
        state.session = Some(Session {
            token: "secret-token".into(),
            expires_at: "2027-01-01T00:00:00Z".into(),
            user: AccountProfile {
                id: 7,
                name: "Jane".into(),
                email: "jane@example.com".into(),
                avatar_url: None,
            },
        });
        state.workspace.cursor = 42;
        state.workspace.initialized = true;
        state.workspace.mappings.insert("note:abc".into(), 3);
        store.save(&state).unwrap();
        let loaded = store.load();
        assert_eq!(loaded, state);
        let text = fs::read_to_string(store.file()).unwrap();
        assert!(text.contains("secret-token"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(store.file()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn corrupt_sync_file_is_backed_up_and_reset() {
        let dir = std::env::temp_dir().join(format!(
            "sol-sync-corrupt-test-{}-{}",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("sync.json"), b"{bad").unwrap();
        let store = SyncStore::in_dir(&dir);
        let state = store.load();
        assert!(state.session.is_none());
        assert!(!state.device_id.is_empty());
        assert_eq!(fs::read(dir.join("sync.json.bak")).unwrap(), b"{bad");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn friendly_errors_hide_technical_details() {
        assert_eq!(
            friendly_error_message(
                "Couldn't reach the sync server: http://127.0.0.1:8000/api/auth/ocean/start: Connection Failed: Connect error: Connection refused (os error 111)"
            ),
            "Can't reach sync right now. Check your internet connection and try again."
        );
        assert_eq!(
            friendly_error_message("Your session expired. Sign in again to keep syncing."),
            "Your session ended. Sign in again to keep syncing."
        );
        assert_eq!(
            friendly_error_message("Sync database unavailable"),
            "Sync is having trouble right now. Please try again in a moment."
        );
        assert_eq!(
            friendly_error_message("Ocean sign-in was cancelled"),
            "Sign-in wasn't completed. Please try again."
        );
        assert_eq!(
            friendly_error_message("some unexpected value"),
            "Something went wrong. Please try again."
        );
    }

    #[test]
    fn parses_session_list_response() {
        let value = json!({
            "sessions": [
                {"id": 4, "name": "Sol on laptop", "device_id": null, "current": true, "last_used_at": null, "expires_at": "2027-03-26T00:00:00Z", "created_at": "2026-12-26T00:00:00Z"},
                {"id": 9, "name": "Sol on desktop", "device_id": "d2", "current": false}
            ]
        });
        let sessions = parse_sessions_response(&value).unwrap();
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].id, 4);
        assert!(sessions[0].current);
        assert_eq!(sessions[1].name, "Sol on desktop");
        assert!(!sessions[1].current);
    }

    #[test]
    fn avatar_urls_must_be_https_or_localhost() {
        assert!(allowed_avatar_url(
            "https://avatars.example.com/u/1.png?v=2"
        ));
        assert!(allowed_avatar_url("http://127.0.0.1:19090/avatar.png"));
        assert!(allowed_avatar_url("http://localhost:19090/avatar.png"));
        assert!(!allowed_avatar_url("http://avatars.example.com/u/1.png"));
        assert!(!allowed_avatar_url(
            "https://user:pass@avatars.example.com/u/1.png"
        ));
        assert!(!allowed_avatar_url("file:///etc/passwd"));
        assert!(!allowed_avatar_url("data:image/png;base64,AAAA"));
        assert!(!allowed_avatar_url("not a url"));
    }

    #[test]
    fn avatar_download_accepts_multi_megabyte_photos() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        // Larger than the old 2 MiB cap, matching typical Ocean CDN profile photos.
        let payload = vec![b'x'; 3 * 1024 * 1024];
        let served = payload.clone();
        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    served.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&served);
                let _ = stream.flush();
            }
        });
        let bytes = fetch_avatar_bytes(&format!("http://127.0.0.1:{}/avatar.jpg", addr.port()))
            .expect("multi-megabyte avatar should download");
        assert_eq!(bytes.len(), payload.len());
        handle.join().unwrap();
    }

    #[test]
    fn backend_url_respects_override_compiled_default_and_stored_server() {
        assert_eq!(
            backend_url(Some("https://override.example/"), "https://stored.example"),
            "https://override.example"
        );
        if std::env::var("SOL_BACKEND_URL").is_ok_and(|url| !url.trim().is_empty()) {
            return;
        }
        if let Some(url) = option_env!("SOL_DEFAULT_BACKEND_URL")
            .map(str::trim)
            .filter(|url| !url.is_empty())
        {
            assert_eq!(
                backend_url(None, "https://stored.example"),
                url.trim_end_matches('/')
            );
        } else {
            assert_eq!(
                backend_url(None, "https://stored.example/"),
                "https://stored.example"
            );
            assert_eq!(backend_url(None, ""), "http://127.0.0.1:8000");
        }
    }

    #[test]
    fn sharing_permissions_default_safely_and_cycle_in_order() {
        assert_eq!(normalize_permission(""), PERMISSION_EDIT);
        assert_eq!(normalize_permission("unknown"), PERMISSION_EDIT);
        assert_eq!(normalize_permission("read_only"), PERMISSION_READ);
        assert_eq!(normalize_permission("edit"), PERMISSION_EDIT);
        assert_eq!(normalize_permission("deletable"), PERMISSION_DELETE);
        assert_eq!(permission_label(PERMISSION_READ), "View only");
        assert_eq!(permission_label(PERMISSION_EDIT), "Can edit");
        assert_eq!(permission_label(PERMISSION_DELETE), "Can edit & delete");
        assert_eq!(next_permission(PERMISSION_READ), PERMISSION_EDIT);
        assert_eq!(next_permission(PERMISSION_EDIT), PERMISSION_DELETE);
        assert_eq!(next_permission(PERMISSION_DELETE), PERMISSION_READ);
        assert!(!permission_can_edit(PERMISSION_READ));
        assert!(permission_can_edit(PERMISSION_EDIT));
        assert!(!permission_can_delete(PERMISSION_EDIT));
        assert!(permission_can_delete(PERMISSION_DELETE));
    }
}

// ----- attachments -------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RemoteAttachment {
    pub bytes: Vec<u8>,
    pub mime: String,
    pub name: Option<String>,
    pub id: Option<String>,
}

fn query_escape(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

fn attachment_error(value: &Value, fallback: &str) -> String {
    error_message(value).unwrap_or_else(|| fallback.to_string())
}

/// Uploads one attachment to the owner's account for a page. The client attachment id is sent so
/// page bodies referencing `sol-attachment://<id>` resolve identically across devices and shares.
#[allow(clippy::too_many_arguments)]
pub fn upload_attachment_request(
    base_url: &str,
    token: &str,
    id: &str,
    owner_user_id: i64,
    page_id: &str,
    name: &str,
    mime: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let url = format!(
        "{}/api/attachments?owner_user_id={owner_user_id}&page_id={}&name={}&id={}",
        base_url.trim_end_matches('/'),
        query_escape(page_id),
        query_escape(name),
        query_escape(id)
    );
    let agent = http_agent(Duration::from_secs(45));
    let request = agent
        .post(&url)
        .set("Accept", "application/json")
        .set("User-Agent", &user_agent())
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", mime);
    let result = request.send_bytes(bytes);
    let (status, text) = match result {
        Ok(response) => {
            let status = response.status();
            let text = response.into_string().unwrap_or_default();
            (status, text)
        }
        Err(ureq::Error::Status(status, response)) => {
            (status, response.into_string().unwrap_or_default())
        }
        Err(ureq::Error::Transport(transport)) => {
            return Err(format!("Couldn't reach the sync server: {transport}"));
        }
    };
    let value: Value = if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&text).unwrap_or(Value::String(text))
    };
    if status != 200 && status != 201 {
        return Err(attachment_error(
            &value,
            &format!("Couldn't upload attachment (HTTP {status})."),
        ));
    }
    Ok(value
        .get("client_id")
        .or_else(|| value.get("id"))
        .map(|id| match id {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .unwrap_or_else(|| id.to_string()))
}

/// Downloads attachment bytes for a page (owner or shared page). Returns bytes + content type.
pub fn download_attachment_request(
    base_url: &str,
    token: &str,
    id: &str,
    owner_user_id: i64,
    page_id: &str,
) -> Result<RemoteAttachment, String> {
    let url = format!(
        "{}/api/attachments/{}?owner_user_id={owner_user_id}&page_id={}",
        base_url.trim_end_matches('/'),
        query_escape(id),
        query_escape(page_id)
    );
    let agent = http_agent(Duration::from_secs(45));
    let result = agent
        .get(&url)
        .set("Accept", "*/*")
        .set("User-Agent", &user_agent())
        .set("Authorization", &format!("Bearer {token}"))
        .call();
    match result {
        Ok(response) => {
            let status = response.status();
            let mime = response
                .header("Content-Type")
                .unwrap_or("application/octet-stream")
                .split(';')
                .next()
                .unwrap_or("application/octet-stream")
                .trim()
                .to_ascii_lowercase();
            let name = response.header("Content-Disposition").and_then(|value| {
                value
                    .split(';')
                    .find_map(|part| {
                        part.trim()
                            .strip_prefix("filename=\"")
                            .and_then(|s| s.strip_suffix('"'))
                    })
                    .map(str::to_string)
            });
            let mut bytes = Vec::new();
            response
                .into_reader()
                .read_to_end(&mut bytes)
                .map_err(|e| format!("Couldn't read attachment: {e}"))?;
            if status != 200 {
                return Err("Couldn't download attachment.".into());
            }
            Ok(RemoteAttachment {
                bytes,
                mime,
                name,
                id: Some(id.to_string()),
            })
        }
        Err(ureq::Error::Status(status, response)) => {
            let text = response.into_string().unwrap_or_default();
            let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            Err(attachment_error(
                &value,
                &format!("Couldn't download attachment (HTTP {status})."),
            ))
        }
        Err(ureq::Error::Transport(transport)) => {
            Err(format!("Couldn't reach the sync server: {transport}"))
        }
    }
}

// ----- page history, comments & notifications ----------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryRevision {
    pub rev: i64,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub actor_user_id: Option<i64>,
    #[serde(default)]
    pub actor_name: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
}

pub fn fetch_history_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    page_id: &str,
) -> Result<Vec<HistoryRevision>, String> {
    let url = format!(
        "{}/api/history/pages/{owner_user_id}/{page_id}?limit=50",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("GET", &url, Some(token), None)?;
    if status != 200 {
        return Err(api_error(status, &value, "Couldn't load page history"));
    }
    let revisions = value
        .get("revisions")
        .cloned()
        .ok_or_else(|| "Couldn't read page history.".to_string())?;
    serde_json::from_value::<Vec<HistoryRevision>>(revisions)
        .map_err(|e| format!("Couldn't read page history: {e}"))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommentRecord {
    pub id: i64,
    pub owner_user_id: i64,
    pub page_id: String,
    pub author_user_id: i64,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_email: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub quote: Option<String>,
    #[serde(default)]
    pub parent_comment_id: Option<i64>,
    #[serde(default)]
    pub resolved: bool,
    #[serde(default)]
    pub resolved_by: Option<i64>,
    #[serde(default)]
    pub resolved_by_name: Option<String>,
    #[serde(default)]
    pub resolved_at_ms: Option<i64>,
    #[serde(default)]
    pub mention_user_ids: Vec<i64>,
    #[serde(default)]
    pub created_at_ms: i64,
    #[serde(default)]
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Collaborator {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct NotificationRecord {
    pub id: i64,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub actor_name: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub owner_user_id: Option<i64>,
    #[serde(default)]
    pub page_id: Option<String>,
    #[serde(default)]
    pub comment_id: Option<i64>,
    #[serde(default)]
    pub share_id: Option<i64>,
    #[serde(default)]
    pub created_at_ms: i64,
    #[serde(default)]
    pub read: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NotificationPage {
    #[serde(default)]
    pub notifications: Vec<NotificationRecord>,
    #[serde(default)]
    pub unread_count: i64,
}

pub fn fetch_comments_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    page_id: &str,
) -> Result<Vec<CommentRecord>, String> {
    let url = format!(
        "{}/api/pages/{owner_user_id}/{page_id}/comments",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("GET", &url, Some(token), None)?;
    if status != 200 {
        return Err(api_error(status, &value, "Couldn't load comments"));
    }
    let comments = value
        .get("comments")
        .cloned()
        .ok_or_else(|| "Couldn't read comments.".to_string())?;
    serde_json::from_value::<Vec<CommentRecord>>(comments)
        .map_err(|e| format!("Couldn't read comments: {e}"))
}

#[allow(clippy::too_many_arguments)]
pub fn create_comment_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    page_id: &str,
    body: &str,
    quote: Option<&str>,
    parent_comment_id: Option<i64>,
    mention_user_ids: &[i64],
) -> Result<CommentRecord, String> {
    let url = format!(
        "{}/api/pages/{owner_user_id}/{page_id}/comments",
        base_url.trim_end_matches('/')
    );
    let body = json!({
        "body": body,
        "quote": quote,
        "parent_comment_id": parent_comment_id,
        "mention_user_ids": mention_user_ids,
    });
    let (status, value) = http_json("POST", &url, Some(token), Some(&body))?;
    if status != 200 && status != 201 {
        return Err(api_error(status, &value, "Couldn't post comment"));
    }
    serde_json::from_value(value).map_err(|e| format!("Unexpected comment response: {e}"))
}

pub fn update_comment_request(
    base_url: &str,
    token: &str,
    id: i64,
    body: &str,
) -> Result<CommentRecord, String> {
    let url = format!("{}/api/comments/{id}", base_url.trim_end_matches('/'));
    let (status, value) = http_json("PATCH", &url, Some(token), Some(&json!({ "body": body })))?;
    if status != 200 {
        return Err(api_error(status, &value, "Couldn't edit comment"));
    }
    serde_json::from_value(value).map_err(|e| format!("Unexpected comment response: {e}"))
}

pub fn delete_comment_request(base_url: &str, token: &str, id: i64) -> Result<(), String> {
    let url = format!("{}/api/comments/{id}", base_url.trim_end_matches('/'));
    let (status, value) = http_json("DELETE", &url, Some(token), None)?;
    if status == 200 || status == 204 || status == 404 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't delete comment"))
    }
}

pub fn resolve_comment_request(
    base_url: &str,
    token: &str,
    id: i64,
    resolved: bool,
) -> Result<CommentRecord, String> {
    let url = format!(
        "{}/api/comments/{id}/resolve",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json(
        "POST",
        &url,
        Some(token),
        Some(&json!({ "resolved": resolved })),
    )?;
    if status != 200 {
        return Err(api_error(status, &value, "Couldn't update comment"));
    }
    serde_json::from_value(value).map_err(|e| format!("Unexpected comment response: {e}"))
}

pub fn fetch_collaborators_request(
    base_url: &str,
    token: &str,
    owner_user_id: i64,
    page_id: &str,
) -> Result<Vec<Collaborator>, String> {
    let url = format!(
        "{}/api/pages/{owner_user_id}/{page_id}/collaborators",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("GET", &url, Some(token), None)?;
    if status != 200 {
        return Err(api_error(status, &value, "Couldn't load collaborators"));
    }
    let list = value
        .get("collaborators")
        .cloned()
        .ok_or_else(|| "Couldn't read collaborators.".to_string())?;
    serde_json::from_value::<Vec<Collaborator>>(list)
        .map_err(|e| format!("Couldn't read collaborators: {e}"))
}

pub fn fetch_notifications_request(
    base_url: &str,
    token: &str,
    before: Option<i64>,
) -> Result<NotificationPage, String> {
    let mut url = format!(
        "{}/api/notifications?limit=30",
        base_url.trim_end_matches('/')
    );
    if let Some(before) = before {
        url.push_str(&format!("&before={before}"));
    }
    let (status, value) = http_json("GET", &url, Some(token), None)?;
    if status != 200 {
        return Err(api_error(status, &value, "Couldn't load notifications"));
    }
    serde_json::from_value(value).map_err(|e| format!("Couldn't read notifications: {e}"))
}

pub fn mark_notification_read_request(base_url: &str, token: &str, id: i64) -> Result<(), String> {
    let url = format!(
        "{}/api/notifications/{id}/read",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("POST", &url, Some(token), Some(&json!({})))?;
    if status == 200 || status == 204 || status == 404 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't update notification"))
    }
}

pub fn mark_all_notifications_read_request(base_url: &str, token: &str) -> Result<(), String> {
    let url = format!(
        "{}/api/notifications/read-all",
        base_url.trim_end_matches('/')
    );
    let (status, value) = http_json("POST", &url, Some(token), Some(&json!({})))?;
    if status == 200 || status == 204 {
        Ok(())
    } else {
        Err(api_error(status, &value, "Couldn't update notifications"))
    }
}

#[cfg(test)]
mod recurrence_sync_tests {
    use super::*;

    #[test]
    fn pulled_repeating_occurrence_dedupes_against_existing_series_due() {
        let mut store = Store::empty();
        let existing = store.add_todo("Water plants", 1);
        {
            let todo = store.todo_mut(existing).unwrap();
            todo.series_id = Some("series-1".into());
            todo.occurrence_due_ms = Some(1_000);
            todo.due_ms = Some(1_000);
            todo.repeat = Some(crate::model::TodoRepeat::Daily);
        }
        let mut ws = WorkspaceSync {
            initialized: true,
            ..WorkspaceSync::default()
        };
        let remote = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
        let change = WireChange {
            kind: SyncKind::Todo,
            id: remote.into(),
            rev: 5,
            updated_at: 100,
            deleted: false,
            deleted_at: None,
            device_id: "other-device".into(),
            data: Some(json!({
                "title": "Water plants",
                "done": false,
                "priority": "medium",
                "created_ms": 1,
                "completed_ms": null,
                "group_id": null,
                "order": 0,
                "due_ms": 1_000,
                "occurrence_due_ms": 1_000,
                "series_id": "series-1",
                "repeat": "daily",
            })),
        };
        assert!(apply_store_record(&mut store, &mut ws, &change));
        assert_eq!(store.todos.len(), 1, "duplicate occurrence skipped");
        assert_eq!(
            ws.mappings
                .get(&mapping_key(SyncKind::Todo, remote))
                .copied(),
            Some(existing),
            "remote id maps to the surviving local to-do"
        );
        // The same remote change with a distinct due date does insert.
        let remote2 = "ffffffff-ffff-4fff-8fff-ffffffffffff";
        let mut change2 = change.clone();
        change2.id = remote2.into();
        change2.data = Some(json!({
            "title": "Water plants",
            "done": false,
            "priority": "medium",
            "created_ms": 1,
            "completed_ms": null,
            "group_id": null,
            "order": 0,
            "due_ms": 2_000,
            "occurrence_due_ms": 2_000,
            "series_id": "series-1",
            "repeat": "daily",
        }));
        assert!(apply_store_record(&mut store, &mut ws, &change2));
        assert_eq!(store.todos.len(), 2);
    }

    #[test]
    fn alarm_monthly_day_plans_and_applies_without_weekly_mask() {
        use crate::model::Repeat;
        let date = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        let mut store = Store::empty();
        let mut ws = WorkspaceSync {
            initialized: true,
            ..Default::default()
        };
        store.add_alarm(
            0,
            Alarm {
                id: 0,
                label: "Pay rent".into(),
                hour: 9,
                minute: 0,
                priority: Priority::High,
                repeat: Repeat::NONE,
                once_date: Some(date),
                monthly_day: Some(31),
                enabled: true,
                snooze_until_ms: None,
                created_ms: 0,
                group_id: None,
            },
        );
        let plan = prepare_sync(&store, &mut ws, 1_000);
        let pushed = plan
            .changes
            .iter()
            .find(|change| change.kind == SyncKind::Alarm)
            .expect("alarm change planned");
        assert_eq!(pushed.data.as_ref().unwrap()["monthly_day"], 31);
        assert_eq!(pushed.data.as_ref().unwrap()["repeat"], 0);
        assert_eq!(pushed.data.as_ref().unwrap()["once_date"], "2026-12-25");

        // A remote monthly alarm carrying weekly bits normalizes to monthly-only.
        let remote_id = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";
        let page = SyncWireResponse {
            cursor: 5,
            has_more: false,
            accepted: vec![],
            conflicts: vec![],
            changes: vec![WireChange {
                kind: SyncKind::Alarm,
                id: remote_id.into(),
                rev: 1,
                updated_at: 500,
                deleted: false,
                data: Some(json!({
                    "label": "Remote rent",
                    "hour": 8,
                    "minute": 30,
                    "priority": "high",
                    "repeat": 127,
                    "once_date": null,
                    "monthly_day": 15,
                    "enabled": true,
                    "snooze_until_ms": null,
                    "created_ms": 50,
                    "group_id": null,
                    "order": 0,
                })),
                deleted_at: None,
                device_id: "remote-device".into(),
            }],
            server_time_ms: 2_000,
        };
        let pull_plan = SyncPlan {
            changes: vec![],
            total_changes: 0,
            client_time_ms: 1_000,
            pull_only: false,
        };
        apply_sync_pages(
            &mut store,
            &mut ws,
            "local-device",
            &pull_plan,
            &[page],
            2_000,
        );
        let pulled = store
            .alarms
            .iter()
            .find(|alarm| alarm.label == "Remote rent")
            .expect("remote monthly alarm inserted");
        assert_eq!(pulled.monthly_day, Some(15));
        assert!(pulled.repeat.once());
    }

    #[test]
    fn calendar_events_plan_and_apply_like_other_records() {
        let mut store = Store::empty();
        let mut ws = WorkspaceSync {
            initialized: true,
            ..Default::default()
        };
        let id = store.add_event(CalendarEvent {
            id: 0,
            title: "Design review".into(),
            notes: "Bring notes".into(),
            location: "Studio".into(),
            start_ms: 1_000,
            end_ms: 4_600,
            all_day: false,
            repeat: CalendarRepeat::Weekly,
            reminder_offset_min: Some(10),
            color: CalendarColor::Rose,
            created_ms: 100,
            updated_ms: 200,
            reminded_for_ms: None,
            excluded_ms: vec![1_000],
        });
        let plan = prepare_sync(&store, &mut ws, 1_000);
        let pushed = plan
            .changes
            .iter()
            .find(|change| change.kind == SyncKind::CalendarEvent)
            .expect("calendar event change planned");
        assert!(!pushed.deleted);
        assert_eq!(pushed.data.as_ref().unwrap()["title"], "Design review");
        assert_eq!(pushed.data.as_ref().unwrap()["repeat"], "weekly");
        assert_eq!(pushed.data.as_ref().unwrap()["excluded_ms"][0], 1_000);
        let remote = pushed.id.clone();
        assert_eq!(
            mapped_remote_id(&ws, SyncKind::CalendarEvent, id).as_deref(),
            Some(remote.as_str())
        );

        // Another device creates a remote event; pulling maps it into the local store.
        let remote_id = "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee";
        let page = SyncWireResponse {
            cursor: 5,
            has_more: false,
            accepted: vec![],
            conflicts: vec![],
            changes: vec![WireChange {
                kind: SyncKind::CalendarEvent,
                id: remote_id.into(),
                rev: 1,
                updated_at: 500,
                deleted: false,
                data: Some(json!({
                    "title": "Imported offsite",
                    "notes": "",
                    "location": "Lake house",
                    "start_ms": 20_000,
                    "end_ms": 40_000,
                    "all_day": true,
                    "repeat": "monthly",
                    "reminder_offset_min": 30,
                    "color": "green",
                    "created_ms": 50,
                    "updated_ms": 60,
                    "reminded_for_ms": null,
                    "excluded_ms": [20_000],
                })),
                deleted_at: None,
                device_id: "remote-device".into(),
            }],
            server_time_ms: 2_000,
        };
        let pull_plan = SyncPlan {
            changes: vec![],
            total_changes: 0,
            client_time_ms: 1_000,
            pull_only: false,
        };
        let outcome = apply_sync_pages(
            &mut store,
            &mut ws,
            "local-device",
            &pull_plan,
            &[page],
            2_000,
        );
        assert!(outcome.store_changed);
        let pulled = store
            .events
            .iter()
            .find(|event| event.title == "Imported offsite")
            .expect("remote event inserted");
        assert!(pulled.all_day);
        assert_eq!(pulled.repeat, CalendarRepeat::Monthly);
        assert_eq!(pulled.color, CalendarColor::Green);
        assert_eq!(pulled.reminder_offset_min, Some(30));
        assert_eq!(pulled.excluded_ms, vec![20_000]);
        assert_eq!(
            mapped_remote_id(&ws, SyncKind::CalendarEvent, pulled.id).as_deref(),
            Some(remote_id)
        );
    }
}
