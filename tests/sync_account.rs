//! End-to-end headless tests for Ocean account sign-in and local-first sync.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rune::rune_json::Value;
use rune::{Env, Runtime};
use serde_json::{Value as JsonValue, json};
use sol::app::{Section, State, SyncPhase};
use sol::entry;
use sol::model::{Alarm, GroupKind, Priority, Repeat};
use sol::storage::Storage;
use sol::sync::{SyncStore, pkce_challenge};

const DT: f64 = 1.0 / 60.0;
const SIZE: (f32, f32) = (1240.0, 800.0);

fn start(state: State) -> Runtime<State> {
    entry::headless_state(state).headless_runtime(SIZE, Env::new(true, 1.0))
}

fn find_node<'a>(node: &'a Value, pred: &impl Fn(&Value) -> bool) -> Option<&'a Value> {
    if pred(node) {
        return Some(node);
    }
    node.get("children")?
        .as_array()?
        .iter()
        .find_map(|child| find_node(child, pred))
}

fn by_key<'a>(tree: &'a Value, key: &str) -> Option<&'a Value> {
    find_node(tree, &|node| {
        node.get("key").and_then(Value::as_str) == Some(key)
    })
}

fn name_of(node: &Value) -> &str {
    node.get("name").and_then(Value::as_str).unwrap_or("")
}

fn has_state(node: &Value, state: &str) -> bool {
    node.get("states")
        .and_then(Value::as_array)
        .is_some_and(|states| states.iter().any(|value| value.as_str() == Some(state)))
}

fn collect_visible(node: &Value, out: &mut String) {
    if let Some(name) = node.get("name").and_then(Value::as_str) {
        out.push_str(name);
        out.push('\n');
    }
    if let Some(value) = node.get("value").and_then(Value::as_str) {
        out.push_str(value);
        out.push('\n');
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for child in children {
            collect_visible(child, out);
        }
    }
}

fn visible_text(tree: &Value) -> String {
    let mut out = String::new();
    collect_visible(tree, &mut out);
    out
}

fn contains_text(node: &Value, needle: &str) -> bool {
    if name_of(node).contains(needle)
        || node
            .get("value")
            .and_then(Value::as_str)
            .is_some_and(|v| v.contains(needle))
    {
        return true;
    }
    node.get("children")
        .and_then(Value::as_array)
        .is_some_and(|children| children.iter().any(|child| contains_text(child, needle)))
}

fn wait_until(rt: &mut Runtime<State>, what: &str, pred: impl Fn(&State) -> bool) {
    for _ in 0..3000 {
        if pred(&rt.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        rt.frame(0.002);
    }
    panic!(
        "timed out waiting for {what}: phase={:?}, error={:?}, signed_in={}",
        rt.state.sync.phase,
        rt.state.sync.error,
        rt.state.sync.data.signed_in()
    );
}

fn user_json(base: &str) -> JsonValue {
    json!({
        "id": 1,
        "name": "Jane Doe",
        "email": "jane@example.com",
        "avatar_url": format!("{base}/avatar.png"),
        "email_verified_at": null,
        "created_at": "2026-12-26T00:00:00Z",
    })
}

// ----- mock Sol backend --------------------------------------------------------------------

#[derive(Clone)]
struct MockSession {
    id: u32,
    name: String,
    token: String,
}

struct MockMcpToken {
    id: u32,
    name: String,
    scopes: Vec<String>,
}

struct MockBackend {
    challenge: Option<String>,
    pending_device_name: Option<String>,
    token_counter: u32,
    valid_tokens: Vec<String>,
    sessions: Vec<MockSession>,
    mcp_tokens: Vec<MockMcpToken>,
    mcp_counter: u32,
    require_refresh: bool,
    refreshed: bool,
    reject_all: bool,
    fail_sync_status: Option<u16>,
    next_rev: i64,
    records: BTreeMap<(String, String), JsonValue>,
    log: Vec<JsonValue>,
    requests: Vec<(String, String, JsonValue, Option<String>)>,
}

impl MockBackend {
    fn new() -> Self {
        Self {
            challenge: None,
            pending_device_name: None,
            token_counter: 0,
            valid_tokens: Vec::new(),
            sessions: Vec::new(),
            mcp_tokens: Vec::new(),
            mcp_counter: 0,
            require_refresh: false,
            refreshed: false,
            reject_all: false,
            fail_sync_status: None,
            next_rev: 0,
            records: BTreeMap::new(),
            log: Vec::new(),
            requests: Vec::new(),
        }
    }

    fn bearer<'a>(&self, request: &'a MockRequest) -> Option<&'a str> {
        request.auth.as_deref()?.strip_prefix("Bearer ")
    }

    fn issue_token(&mut self, name: &str) -> String {
        self.token_counter += 1;
        let id = self.token_counter;
        let token = format!("token-{id}");
        self.valid_tokens.push(token.clone());
        self.sessions.push(MockSession {
            id,
            name: name.to_string(),
            token: token.clone(),
        });
        token
    }

    /// Registers an already-issued token as a session (used by tests that seed a login).
    fn add_session(&mut self, token: &str, name: &str) {
        self.token_counter += 1;
        let id = self.token_counter;
        self.valid_tokens.push(token.to_string());
        self.sessions.push(MockSession {
            id,
            name: name.to_string(),
            token: token.to_string(),
        });
    }

    /// Creates another signed-in device whose token is returned for assertions.
    fn add_extra_session(&mut self, name: &str) -> String {
        self.issue_token(name)
    }

    fn remove_session_token(&mut self, token: &str) {
        self.valid_tokens.retain(|existing| existing != token);
        self.sessions.retain(|session| session.token != token);
    }

    fn push_remote(
        &mut self,
        device_id: &str,
        kind: &str,
        id: &str,
        updated_at: i64,
        deleted: bool,
        data: Option<JsonValue>,
    ) -> i64 {
        self.next_rev += 1;
        let record = json!({
            "kind": kind,
            "id": id,
            "rev": self.next_rev,
            "updated_at": updated_at,
            "deleted": deleted,
            "data": data,
            "deleted_at": if deleted { Some(updated_at) } else { None },
            "device_id": device_id,
        });
        self.records
            .insert((kind.to_string(), id.to_string()), record.clone());
        self.log.push(record);
        self.next_rev
    }

    fn handle(&mut self, base: &str, request: &MockRequest) -> (u16, JsonValue) {
        let path = request
            .path
            .split('?')
            .next()
            .unwrap_or(&request.path)
            .to_string();
        if request.method == "DELETE" && path.starts_with("/api/mcp/tokens/") {
            let Some(token) = self.bearer(request).map(str::to_string) else {
                return (401, json!({"message": "Unauthenticated."}));
            };
            if self.reject_all || !self.valid_tokens.contains(&token) {
                return (401, json!({"message": "Unauthenticated."}));
            }
            let id = path
                .trim_start_matches("/api/mcp/tokens/")
                .parse::<u32>()
                .ok();
            let before = self.mcp_tokens.len();
            if let Some(id) = id {
                self.mcp_tokens.retain(|key| key.id != id);
            }
            if self.mcp_tokens.len() < before {
                return (204, JsonValue::Null);
            }
            return (404, json!({"message": "MCP token not found."}));
        }
        if request.method == "DELETE" && path.starts_with("/api/auth/sessions/") {
            let Some(token) = self.bearer(request).map(str::to_string) else {
                return (401, json!({"message": "Unauthenticated."}));
            };
            if self.reject_all || !self.valid_tokens.contains(&token) {
                return (401, json!({"message": "Unauthenticated."}));
            }
            let id = path
                .trim_start_matches("/api/auth/sessions/")
                .parse::<u32>()
                .ok();
            let Some(session) =
                id.and_then(|id| self.sessions.iter().find(|s| s.id == id).cloned())
            else {
                return (404, json!({"message": "Session not found."}));
            };
            self.remove_session_token(&session.token);
            return (204, JsonValue::Null);
        }
        match (request.method.as_str(), path.as_str()) {
            ("POST", "/api/auth/ocean/start") => {
                let body = &request.body;
                if body["redirect_uri"] != "sol://auth/callback" {
                    return (422, json!({"message": "Invalid redirect URI"}));
                }
                self.challenge = body["code_challenge"].as_str().map(str::to_string);
                self.pending_device_name = body["device_name"].as_str().map(str::to_string);
                (
                    201,
                    json!({
                        "authorize_url": format!("{base}/mock/ocean/authorize"),
                        "expires_at": "2026-12-26T10:00:00Z",
                    }),
                )
            }
            ("POST", "/api/auth/token") => {
                let body = &request.body;
                let verifier = body["code_verifier"].as_str().unwrap_or_default();
                let valid = !verifier.is_empty()
                    && self.challenge.as_deref() == Some(pkce_challenge(verifier).as_str())
                    && body["redirect_uri"] == "sol://auth/callback";
                if !valid {
                    return (
                        400,
                        json!({
                            "error": "invalid_grant",
                            "error_description": "The sign-in code is invalid or has expired.",
                        }),
                    );
                }
                let name = self
                    .pending_device_name
                    .clone()
                    .unwrap_or_else(|| "Sol desktop".to_string());
                let token = self.issue_token(&name);
                (
                    200,
                    json!({
                        "token": token,
                        "token_type": "Bearer",
                        "expires_at": "2027-03-26T00:00:00Z",
                        "user": user_json(base),
                    }),
                )
            }
            ("POST", "/api/auth/refresh") => {
                let Some(token) = self.bearer(request).map(str::to_string) else {
                    return (401, json!({"message": "Unauthenticated."}));
                };
                if self.reject_all || !self.valid_tokens.contains(&token) {
                    return (401, json!({"message": "Unauthenticated."}));
                }
                let name = self
                    .sessions
                    .iter()
                    .find(|session| session.token == token)
                    .map(|session| session.name.clone())
                    .unwrap_or_else(|| "Sol desktop".to_string());
                self.remove_session_token(&token);
                let new_token = self.issue_token(&name);
                self.refreshed = true;
                (
                    200,
                    json!({
                        "token": new_token,
                        "token_type": "Bearer",
                        "expires_at": "2027-06-01T00:00:00Z",
                        "user": user_json(base),
                    }),
                )
            }
            ("POST", "/api/auth/logout") => {
                if let Some(token) = self.bearer(request).map(str::to_string) {
                    self.remove_session_token(&token);
                }
                (204, JsonValue::Null)
            }
            ("GET", "/api/auth/sessions") => {
                let Some(token) = self.bearer(request).map(str::to_string) else {
                    return (401, json!({"message": "Unauthenticated."}));
                };
                if self.reject_all || !self.valid_tokens.contains(&token) {
                    return (401, json!({"message": "Unauthenticated."}));
                }
                let sessions: Vec<JsonValue> = self
                    .sessions
                    .iter()
                    .map(|session| {
                        json!({
                            "id": session.id,
                            "name": session.name,
                            "device_id": null,
                            "current": session.token == token,
                            "last_used_at": null,
                            "expires_at": "2027-03-26T00:00:00Z",
                            "created_at": "2026-12-26T00:00:00Z",
                        })
                    })
                    .collect();
                (200, json!({ "sessions": sessions }))
            }
            ("GET", "/api/mcp/tokens") => {
                let Some(token) = self.bearer(request).map(str::to_string) else {
                    return (401, json!({"message": "Unauthenticated."}));
                };
                if self.reject_all || !self.valid_tokens.contains(&token) {
                    return (401, json!({"message": "Unauthenticated."}));
                }
                let tokens: Vec<JsonValue> = self
                    .mcp_tokens
                    .iter()
                    .rev()
                    .map(|key| {
                        json!({
                            "id": key.id,
                            "name": key.name,
                            "scopes": key.scopes,
                            "last_used_at": null,
                            "expires_at": null,
                            "created_at": "2027-01-02T00:00:00Z",
                        })
                    })
                    .collect();
                (200, json!({ "tokens": tokens }))
            }
            ("POST", "/api/mcp/tokens") => {
                let Some(token) = self.bearer(request).map(str::to_string) else {
                    return (401, json!({"message": "Unauthenticated."}));
                };
                if self.reject_all || !self.valid_tokens.contains(&token) {
                    return (401, json!({"message": "Unauthenticated."}));
                }
                let body = &request.body;
                let name = body["name"].as_str().unwrap_or("MCP key").to_string();
                let scopes: Vec<String> = body["scopes"]
                    .as_array()
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(JsonValue::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_else(|| vec!["read".to_string()]);
                self.mcp_counter += 1;
                let id = self.mcp_counter;
                self.mcp_tokens.push(MockMcpToken {
                    id,
                    name: name.clone(),
                    scopes: scopes.clone(),
                });
                (
                    201,
                    json!({
                        "token": format!("sol_mcp_test-{id}"),
                        "id": id,
                        "name": name,
                        "scopes": scopes,
                        "last_used_at": null,
                        "expires_at": null,
                        "created_at": "2027-01-02T00:00:00Z",
                    }),
                )
            }
            ("POST", "/api/sync") => {
                if let Some(status) = self.fail_sync_status {
                    return (status, json!({"message": "Sync database unavailable"}));
                }
                let Some(token) = self.bearer(request).map(str::to_string) else {
                    return (401, json!({"message": "Unauthenticated."}));
                };
                if self.reject_all || !self.valid_tokens.contains(&token) {
                    return (401, json!({"message": "Unauthenticated."}));
                }
                if self.require_refresh && !self.refreshed {
                    return (401, json!({"message": "Unauthenticated."}));
                }
                let body = &request.body;
                let cursor = body["cursor"].as_i64().unwrap_or(0);
                let device_id = body["device_id"].as_str().unwrap_or("unknown");
                let mut accepted = Vec::new();
                if let Some(changes) = body["changes"].as_array() {
                    for change in changes {
                        let kind = change["kind"].as_str().unwrap_or_default().to_string();
                        let id = change["id"].as_str().unwrap_or_default().to_string();
                        let updated_at = change["updated_at"].as_i64().unwrap_or(1);
                        let deleted = change["deleted"].as_bool().unwrap_or(false);
                        let data = if deleted {
                            None
                        } else {
                            Some(change["data"].clone())
                        };
                        self.next_rev += 1;
                        let rev = self.next_rev;
                        let record = json!({
                            "kind": kind,
                            "id": id,
                            "rev": rev,
                            "updated_at": updated_at,
                            "deleted": deleted,
                            "data": data,
                            "deleted_at": if deleted { Some(updated_at) } else { None },
                            "device_id": device_id,
                        });
                        self.records
                            .insert((kind.clone(), id.clone()), record.clone());
                        self.log.push(record);
                        accepted.push(json!({"kind": kind, "id": id, "rev": rev}));
                    }
                }
                let changes: Vec<JsonValue> = self
                    .log
                    .iter()
                    .filter(|record| record["rev"].as_i64().unwrap_or(0) > cursor)
                    .cloned()
                    .collect();
                let cursor_out = changes
                    .last()
                    .and_then(|record| record["rev"].as_i64())
                    .unwrap_or(cursor);
                let server_time_ms = body["client_time_ms"].as_i64().unwrap_or(1_765_000_000_000);
                (
                    200,
                    json!({
                        "cursor": cursor_out,
                        "has_more": false,
                        "accepted": accepted,
                        "conflicts": [],
                        "changes": changes,
                        "server_time_ms": server_time_ms,
                    }),
                )
            }
            _ => (404, json!({"message": "Not found"})),
        }
    }
}

#[derive(Clone)]
struct MockRequest {
    method: String,
    path: String,
    body: JsonValue,
    auth: Option<String>,
}

struct MockApi {
    base: String,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
    backend: Arc<Mutex<MockBackend>>,
}

impl MockApi {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let backend = Arc::new(Mutex::new(MockBackend::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let backend_thread = backend.clone();
        let base_thread = base.clone();
        let handle = std::thread::spawn(move || {
            while !stop_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        handle_client(&mut stream, &base_thread, &backend_thread);
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base,
            stop,
            handle: Some(handle),
            backend,
        }
    }

    fn lock(&self) -> MutexGuard<'_, MockBackend> {
        self.backend.lock().unwrap()
    }
}

impl Drop for MockApi {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn find_header_end(data: &[u8]) -> Option<usize> {
    data.windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|pos| pos + 4)
}

fn handle_client(stream: &mut TcpStream, base: &str, backend: &Arc<Mutex<MockBackend>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let mut header_end = None;
    let mut content_length = 0usize;
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => {
                data.extend_from_slice(&buf[..read]);
                if header_end.is_none() {
                    header_end = find_header_end(&data);
                    if let Some(end) = header_end {
                        let headers = String::from_utf8_lossy(&data[..end]);
                        for line in headers.lines() {
                            if let Some((name, value)) = line.split_once(':')
                                && name.eq_ignore_ascii_case("content-length")
                            {
                                content_length = value.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
                if let Some(end) = header_end
                    && data.len() >= end + content_length
                {
                    break;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if let Some(end) = header_end
                    && data.len() >= end + content_length
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let Some(end) = header_end else {
        return;
    };
    let headers = String::from_utf8_lossy(&data[..end]).to_string();
    let mut lines = headers.lines();
    let Some(request_line) = lines.next() else {
        return;
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut auth = None;
    for line in lines {
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("authorization")
        {
            auth = Some(value.trim().to_string());
        }
    }
    let body_bytes = data
        .get(end..end + content_length)
        .unwrap_or_default()
        .to_vec();
    let body: JsonValue = if body_bytes.is_empty() {
        JsonValue::Null
    } else {
        serde_json::from_slice(&body_bytes).unwrap_or(JsonValue::Null)
    };
    let request = MockRequest {
        method,
        path,
        body,
        auth,
    };
    if request.method == "GET" && request.path == "/avatar.png" {
        let bytes: &[u8] = include_bytes!("../assets/icons/ocean-256.png");
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(bytes);
        let _ = stream.flush();
        return;
    }
    let response = {
        let mut state = backend.lock().unwrap();
        state.requests.push((
            request.method.clone(),
            request.path.clone(),
            request.body.clone(),
            request.auth.clone(),
        ));
        state.handle(base, &request)
    };
    let (status, body) = response;
    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        422 => "Unprocessable Entity",
        500 => "Internal Server Error",
        _ => "Status",
    };
    let bytes = if status == 204 {
        Vec::new()
    } else {
        body.to_string().into_bytes()
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&bytes);
    let _ = stream.flush();
}

// ----- tests -------------------------------------------------------------------------------

#[test]
fn account_window_sign_in_cancel_pkce_profile_devices_and_sign_out() {
    let api = MockApi::start();
    let mut state = State::demo();
    state.sync.backend_override = Some(api.base.clone());
    let mut rt = start(state);
    rt.frame(0.0);

    // Sidebar signed-out entry is a single plain label.
    let tree = rt.accessibility_json();
    let account = by_key(&tree, "account-row").expect("account-row in sidebar");
    assert_eq!(account.get("role").and_then(Value::as_str), Some("button"));
    assert!(name_of(account).contains("Sign in to sync"));

    // Settings only keeps a compact account card with no technical copy.
    rt.click("open-settings");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    for key in ["account-block", "account-summary", "account-open"] {
        assert!(by_key(&tree, key).is_some(), "missing settings key {key}");
    }
    assert_eq!(name_of(by_key(&tree, "account-open").unwrap()), "Sign in");
    assert!(by_key(&tree, "sign-in-ocean").is_none());
    assert!(by_key(&tree, "sync-backend").is_none());
    let settings_visible = visible_text(&tree);
    for banned in ["sync server", "local-first", "30 seconds", "127.0.0.1"] {
        assert!(
            !settings_visible.to_ascii_lowercase().contains(banned),
            "settings exposed technical copy {banned:?}: {settings_visible}"
        );
    }

    // Sign in opens the dedicated Account window.
    rt.click("account-open");
    rt.frame(DT);
    assert!(rt.state.account_open);
    assert!(!rt.state.settings_open);
    let tree = rt.accessibility_json();
    for key in [
        "account-dialog",
        "account-backdrop",
        "account-welcome",
        "account-welcome-title",
        "account-welcome-copy",
        "sign-in-ocean",
        "account-cancel",
    ] {
        assert!(by_key(&tree, key).is_some(), "missing account key {key}");
    }
    assert!(by_key(&tree, "settings-dialog").is_none());
    assert_eq!(
        name_of(by_key(&tree, "account-welcome-title").unwrap()),
        "Sync with Ocean"
    );
    assert_eq!(
        name_of(by_key(&tree, "sign-in-ocean").unwrap()),
        "Continue with Ocean"
    );
    let welcome_visible = visible_text(&tree).to_ascii_lowercase();
    for banned in ["sync server", "local-first", "30 seconds", "127.0.0.1"] {
        assert!(
            !welcome_visible.contains(banned),
            "auth window exposed {banned:?}"
        );
    }

    rt.click("sign-in-ocean");
    rt.frame(DT);
    wait_until(&mut rt, "Ocean browser URL", |s| {
        s.sync.phase == Some(SyncPhase::AwaitingBrowser)
    });
    let expected_url = format!("{}/mock/ocean/authorize", api.base);
    assert_eq!(
        rt.state.sync.last_auth_url.as_deref(),
        Some(expected_url.as_str())
    );
    let first_state = rt.state.sync.pending_auth.as_ref().unwrap().state.clone();
    assert!(rt.state.sync.pending_auth.as_ref().unwrap().verifier.len() >= 43);
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "account-browser").is_some());
    assert_eq!(
        name_of(by_key(&tree, "account-status-text").unwrap()),
        "Check your browser"
    );
    assert!(by_key(&tree, "open-auth-browser").is_some());
    assert!(by_key(&tree, "cancel-sign-in").is_some());
    assert!(by_key(&tree, "sign-in-ocean").is_none());
    let waiting_visible = visible_text(&tree).to_ascii_lowercase();
    assert!(!waiting_visible.contains("sync server"));
    assert!(!waiting_visible.contains("127.0.0.1"));

    // Cancel returns to the welcome view inside the still-open Account window.
    rt.click("cancel-sign-in");
    rt.frame(DT);
    assert!(rt.state.sync.phase.is_none());
    assert!(rt.state.sync.pending_auth.is_none());
    assert!(!rt.state.sync.data.signed_in());
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "account-welcome").is_some());
    assert!(by_key(&tree, "sign-in-ocean").is_some());
    let requests_after_cancel = api.lock().requests.len();
    assert_eq!(
        api.lock()
            .requests
            .iter()
            .filter(|(_, path, _, _)| path == "/api/auth/token")
            .count(),
        0
    );

    // Start again; the mock validates PKCE against the start request's challenge.
    rt.click("sign-in-ocean");
    rt.frame(DT);
    wait_until(&mut rt, "second Ocean browser URL", |s| {
        s.sync.phase == Some(SyncPhase::AwaitingBrowser)
    });
    let pending_state = rt.state.sync.pending_auth.as_ref().unwrap().state.clone();
    assert_ne!(pending_state, first_state, "each attempt gets fresh state");
    let start_request = api
        .lock()
        .requests
        .iter()
        .rev()
        .find(|(_, path, _, _)| path == "/api/auth/ocean/start")
        .cloned()
        .expect("start request recorded");
    assert_eq!(start_request.2["redirect_uri"], "sol://auth/callback");
    assert_eq!(start_request.2["code_challenge_method"], "S256");
    assert_eq!(start_request.2["state"], pending_state);
    let start_challenge = start_request.2["code_challenge"]
        .as_str()
        .unwrap()
        .to_string();

    // A mismatched deep link is rejected with friendly copy, never raw details.
    rt.update(|s, _| {
        assert!(s.handle_auth_callback(&format!(
            "sol://auth/callback?code=test-code&state={}",
            "f".repeat(64)
        )));
    });
    rt.frame(DT);
    assert!(rt.state.sync.pending_auth.is_some());
    assert!(
        rt.state
            .sync
            .error
            .as_deref()
            .unwrap()
            .contains("different sign-in attempt")
    );
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "account-error").expect("friendly auth error")),
        "Sign-in wasn't completed. Please try again."
    );
    let error_visible = visible_text(&tree);
    assert!(!error_visible.contains("different sign-in attempt"));
    assert!(!error_visible.contains("http://"));
    assert_eq!(api.lock().requests.len(), requests_after_cancel + 1);
    assert!(rt.find("sign-in-ocean").is_none());

    rt.update(|s, _| {
        let state = s.sync.pending_auth.as_ref().unwrap().state.clone();
        assert!(
            s.handle_auth_callback(&format!("sol://auth/callback?code=test-code&state={state}"))
        );
    });
    rt.frame(DT);
    wait_until(&mut rt, "signed-in session and devices", |s| {
        s.sync.data.signed_in()
            && s.sync.phase.is_none()
            && s.sync.sessions_loaded
            && s.sync.sessions.len() == 1
    });
    wait_until(&mut rt, "profile photo", |s| {
        s.avatar_image
            .as_ref()
            .is_some_and(|image| image.size().is_some())
    });
    assert!(
        rt.state
            .sync
            .data
            .session
            .as_ref()
            .unwrap()
            .user
            .avatar_url
            .as_deref()
            .is_some_and(|url| url.ends_with("/avatar.png")),
        "avatar URL from the backend should be kept on the session"
    );
    let token_request = api
        .lock()
        .requests
        .iter()
        .find(|(_, path, _, _)| path == "/api/auth/token")
        .cloned()
        .expect("token request recorded");
    assert_eq!(token_request.2["code"], "test-code");
    assert_eq!(token_request.2["redirect_uri"], "sol://auth/callback");
    let verifier = token_request.2["code_verifier"].as_str().unwrap();
    assert_eq!(pkce_challenge(verifier), start_challenge);
    assert_ne!(start_challenge.len(), verifier.len());
    assert_eq!(
        rt.state.sync.data.session.as_ref().unwrap().token,
        "token-1"
    );
    assert_eq!(
        rt.state.sync.data.session.as_ref().unwrap().user.name,
        "Jane Doe"
    );
    let owner = format!("{}#1", api.base);
    assert_eq!(
        rt.state.sync.data.workspace.owner.as_deref(),
        Some(owner.as_str())
    );

    // The same Account window now shows the profile, status and current device.
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "account-signed-in").is_some());
    assert_eq!(name_of(by_key(&tree, "account-name").unwrap()), "Jane Doe");
    assert_eq!(
        name_of(by_key(&tree, "account-email").unwrap()),
        "jane@example.com"
    );
    assert_eq!(name_of(by_key(&tree, "account-provider").unwrap()), "Ocean");
    assert_eq!(
        name_of(by_key(&tree, "sync-status-text").unwrap()),
        "Waiting to sync"
    );
    assert_eq!(name_of(by_key(&tree, "sync-now").unwrap()), "Sync now");
    assert_eq!(name_of(by_key(&tree, "sign-out").unwrap()), "Sign out");
    assert_eq!(name_of(by_key(&tree, "account-done").unwrap()), "Done");
    assert!(by_key(&tree, "session-row-1").is_some());
    assert!(by_key(&tree, "sign-in-ocean").is_none());
    assert!(rt.state.sync.error.is_none());
    let profile_visible = visible_text(&tree).to_ascii_lowercase();
    for banned in ["sync server", "local-first", "30 seconds", "127.0.0.1"] {
        assert!(
            !profile_visible.contains(banned),
            "profile exposed {banned:?}"
        );
    }

    // Add another signed-in device; reopening the Account window loads both.
    let extra_token = api.lock().add_extra_session("Sol on Work Laptop");
    rt.click("account-done");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    let account = by_key(&tree, "account-row").unwrap();
    assert!(name_of(account).contains("Account: Jane Doe — Waiting to sync"));
    rt.click("account-row");
    rt.frame(DT);
    wait_until(&mut rt, "device list", |s| {
        s.sync.sessions_loaded && !s.sync.sessions_loading && s.sync.sessions.len() == 2
    });
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "session-row-1").is_some());
    assert!(by_key(&tree, "session-row-2").is_some());
    assert!(contains_text(&tree, "Sol on Work Laptop"));
    assert!(by_key(&tree, "sign-out-others").is_some());
    assert!(by_key(&tree, "session-sign-out-2").is_some());

    // Sign out other devices revokes the other token and refreshes the list.
    rt.click("sign-out-others");
    rt.frame(DT);
    wait_until(&mut rt, "other device signed out", |s| {
        s.sync.sessions_loaded && !s.sync.sessions_loading && s.sync.sessions.len() == 1
    });
    assert!(!api.lock().valid_tokens.contains(&extra_token));
    assert!(
        api.lock()
            .sessions
            .iter()
            .all(|session| session.name != "Sol on Work Laptop")
    );
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "session-row-2").is_none());
    assert!(by_key(&tree, "sign-out-others").is_none());
    assert!(by_key(&tree, "session-row-1").is_some());

    // Signing out this device returns the Account window to the welcome screen.
    rt.click("sign-out");
    rt.frame(DT);
    assert!(!rt.state.sync.data.signed_in());
    assert!(rt.state.sync.error.is_none());
    assert_eq!(
        rt.state.sync.data.workspace.owner.as_deref(),
        Some(owner.as_str())
    );
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "account-welcome").is_some());
    assert!(by_key(&tree, "sign-in-ocean").is_some());
    assert!(by_key(&tree, "sign-out").is_none());

    // Closing the window leaves the sidebar in its simple signed-out state.
    rt.click("account-cancel");
    rt.frame(DT);
    assert!(!rt.state.account_open);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "account-dialog").is_none());
    assert!(name_of(by_key(&tree, "account-row").unwrap()).contains("Sign in to sync"));
}
#[test]
fn sync_signs_in_first_pull_pushes_local_data_pulls_interval_remote_refresh_and_expiry() {
    let api = MockApi::start();
    let dir = std::env::temp_dir().join(format!(
        "sol-sync-flow-{}-{}",
        std::process::id(),
        sol::sync::generate_state()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let storage = Storage::in_dir(dir.join("data"));
    let now = 1_766_000_000_000_i64;
    let mut state = State::with_storage_and_clock(storage, now);
    state.sync.backend_override = Some(api.base.clone());
    state.sync.auto_sync = true;
    state.sync.data.device_id = "device-test-1".into();

    let page_group = state.store.add_page_group(now, "Work");
    state.store.move_note_to_group(1, Some(page_group));
    let todo_group = state.store.add_group(GroupKind::Todos, now, "Today");
    let todo = state
        .store
        .add_todo_with_priority("Sync this", Priority::High, now);
    state.store.move_todo_to_group(todo, Some(todo_group));
    let alarm_group = state.store.add_group(GroupKind::Alarms, now, "Morning");
    let alarm = state.store.add_alarm(
        now,
        Alarm {
            id: 0,
            label: "Sync alarm".into(),
            hour: 7,
            minute: 45,
            priority: Priority::Critical,
            repeat: Repeat(Repeat::WEEKDAYS),
            once_date: None,
            monthly_day: None,
            enabled: true,
            snooze_until_ms: None,
            created_ms: now,
            group_id: Some(alarm_group),
        },
    );
    assert!(state.save_now());
    let mut rt = start(state);
    rt.frame(0.0);

    rt.click("open-settings");
    rt.frame(DT);
    rt.click("account-open");
    rt.frame(DT);
    rt.click("sign-in-ocean");
    rt.frame(DT);
    wait_until(&mut rt, "Ocean browser URL", |s| {
        s.sync.phase == Some(SyncPhase::AwaitingBrowser)
    });
    rt.update(|s, _| {
        let pending = s.sync.pending_auth.as_ref().unwrap().state.clone();
        assert!(s.handle_auth_callback(&format!(
            "sol://auth/callback?code=test-code&state={pending}"
        )));
    });
    rt.frame(DT);
    wait_until(&mut rt, "initial pull + upload sync", |s| {
        s.sync.data.signed_in()
            && s.sync.phase.is_none()
            && s.sync.rx.is_none()
            && s.sync.data.last_sync_ms.is_some()
            && s.sync.data.workspace.initialized
    });

    {
        let backend = api.lock();
        let sync_requests: Vec<_> = backend
            .requests
            .iter()
            .filter(|(_, path, _, _)| path == "/api/sync")
            .collect();
        assert!(
            sync_requests.len() >= 2,
            "expected pull-only then upload call"
        );
        assert_eq!(
            sync_requests[0].2["changes"].as_array().unwrap().len(),
            0,
            "first ever sync must pull before pushing"
        );
        assert!(!sync_requests[1].2["changes"].as_array().unwrap().is_empty());
        let kinds: std::collections::BTreeSet<_> = backend
            .log
            .iter()
            .filter_map(|record| record["kind"].as_str())
            .collect();
        for kind in [
            "page_group",
            "todo_group",
            "alarm_group",
            "note",
            "todo",
            "alarm",
            "settings",
        ] {
            assert!(
                kinds.contains(kind),
                "backend should receive {kind}: {kinds:?}"
            );
        }
        assert!(
            backend
                .log
                .iter()
                .all(|record| record["device_id"] == "device-test-1")
        );
        let note = backend
            .log
            .iter()
            .find(|record| record["kind"] == "note")
            .expect("note uploaded");
        let page_group_remote = backend
            .records
            .keys()
            .find(|(kind, _)| kind == "page_group")
            .map(|(_, id)| id.clone())
            .unwrap();
        assert_eq!(note["data"]["group_id"], page_group_remote);
        assert!(backend.log.iter().any(|record| record["kind"] == "alarm"
            && record["data"]["priority"] == "critical"
            && record["data"]["repeat"] == 31));
    }

    let cursor_after_upload = rt.state.sync.data.workspace.cursor;
    assert_eq!(cursor_after_upload, 7);
    assert_eq!(rt.state.sync.data.workspace.mappings.len(), 6);
    assert_eq!(rt.state.sync.data.workspace.base.len(), 7);
    let persisted = SyncStore::in_dir(dir.join("data")).load();
    assert_eq!(persisted.session.as_ref().unwrap().token, "token-1");
    assert_eq!(persisted.workspace.cursor, cursor_after_upload);
    assert!(persisted.workspace.initialized);
    assert_eq!(persisted.workspace.base.len(), 7);
    assert_eq!(rt.state.store.todos.len(), 1);
    let remote_todo_group = rt
        .state
        .sync
        .data
        .workspace
        .mappings
        .iter()
        .find(|(key, value)| key.starts_with("todo_group:") && **value == todo_group)
        .map(|(key, _)| key.trim_start_matches("todo_group:").to_string())
        .unwrap();

    let remote_note_id = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let remote_temp_id = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let todo_remote = rt
        .state
        .sync
        .data
        .workspace
        .mappings
        .iter()
        .find(|(key, value)| key.starts_with("todo:") && **value == todo)
        .map(|(key, _)| key.trim_start_matches("todo:").to_string())
        .unwrap();
    {
        let mut backend = api.lock();
        backend.push_remote(
            "other-device",
            "note",
            remote_note_id,
            2_000_000_000_100,
            false,
            Some(json!({
                "title": "From the cloud",
                "body": "Written on another device",
                "pinned": false,
                "created_ms": 2_000_000_000_000_i64,
                "updated_ms": 2_000_000_000_100_i64,
                "group_id": null,
                "order": 0,
            })),
        );
        backend.push_remote(
            "other-device",
            "todo",
            &todo_remote,
            2_000_000_000_200,
            false,
            Some(json!({
                "title": "Sync this (edited remotely)",
                "done": true,
                "priority": "low",
                "created_ms": now,
                "completed_ms": 2_000_000_000_200_i64,
                "group_id": remote_todo_group,
                "order": 0,
            })),
        );
        backend.push_remote(
            "other-device",
            "todo",
            remote_temp_id,
            2_000_000_000_300,
            false,
            Some(json!({
                "title": "Temporary",
                "done": false,
                "priority": "medium",
                "created_ms": 2_000_000_000_300_i64,
                "completed_ms": null,
                "group_id": null,
                "order": 1,
            })),
        );
        backend.push_remote(
            "other-device",
            "todo",
            remote_temp_id,
            2_000_000_000_400,
            true,
            None,
        );
    }

    rt.frame(5.0);
    assert!(
        rt.state
            .store
            .notes
            .iter()
            .all(|note| note.title != "From the cloud")
    );

    let sync_requests_before = api
        .lock()
        .requests
        .iter()
        .filter(|(_, path, _, _)| path == "/api/sync")
        .count();
    for _ in 0..33 {
        rt.frame(1.0);
        if rt
            .state
            .store
            .notes
            .iter()
            .any(|note| note.title == "From the cloud")
        {
            break;
        }
    }
    wait_until(&mut rt, "interval sync pull", |s| {
        s.store
            .notes
            .iter()
            .any(|note| note.title == "From the cloud")
            && s.sync.phase.is_none()
            && s.sync.rx.is_none()
            && s.sync.data.last_sync_ms.is_some()
    });
    let (remote_note_local_id, remote_note_body) = {
        let remote_note = rt
            .state
            .store
            .notes
            .iter()
            .find(|note| note.title == "From the cloud")
            .unwrap();
        (remote_note.id, remote_note.body.clone())
    };
    assert_eq!(remote_note_body, "Written on another device");
    assert!(
        remote_note_local_id > alarm
            && remote_note_local_id > todo
            && remote_note_local_id > alarm_group
    );
    assert!(rt.state.note_drafts.contains_key(&remote_note_local_id));
    let updated_todo = rt.state.store.todo(todo).unwrap();
    assert_eq!(updated_todo.title, "Sync this (edited remotely)");
    assert!(updated_todo.done);
    assert_eq!(updated_todo.priority, Priority::Low);
    assert_eq!(updated_todo.completed_ms, Some(2_000_000_000_200));
    assert_eq!(updated_todo.group_id, Some(todo_group));
    assert!(
        rt.state
            .store
            .todos
            .iter()
            .all(|todo| todo.title != "Temporary")
    );
    assert!(
        api.lock()
            .requests
            .iter()
            .filter(|(_, path, _, _)| path == "/api/sync")
            .count()
            > sync_requests_before
    );
    assert_eq!(
        rt.state
            .store
            .alarms
            .iter()
            .filter(|a| a.id == alarm)
            .count(),
        1
    );
    assert_eq!(rt.state.store.groups.len(), 1);

    let delete_cursor = rt.state.sync.data.workspace.cursor;
    api.lock().push_remote(
        "other-device",
        "note",
        remote_note_id,
        2_000_000_000_500,
        true,
        None,
    );
    rt.update(|s, _| s.sync_now());
    rt.frame(DT);
    wait_until(&mut rt, "tombstone pull", |s| {
        s.store
            .notes
            .iter()
            .all(|note| note.title != "From the cloud")
            && s.sync.phase.is_none()
            && s.sync.rx.is_none()
            && s.sync.data.workspace.cursor > delete_cursor
    });
    assert!(!rt.state.note_drafts.contains_key(&remote_note_local_id));
    let delete_cursor_after = rt.state.sync.data.workspace.cursor;

    {
        let mut backend = api.lock();
        backend.require_refresh = true;
        backend.refreshed = false;
    }
    rt.update(|s, _| s.sync_now());
    rt.frame(DT);
    wait_until(&mut rt, "refreshed token sync", |s| {
        s.sync
            .data
            .session
            .as_ref()
            .is_some_and(|session| session.token == "token-2")
            && s.sync.phase.is_none()
            && s.sync.rx.is_none()
            && s.sync.data.workspace.cursor >= delete_cursor_after
            && s.sync.data.last_sync_ms.is_some()
    });
    {
        let backend = api.lock();
        assert!(backend.requests.iter().any(|(_, path, _, auth)| {
            path == "/api/auth/refresh" && auth.as_deref() == Some("Bearer token-1")
        }));
        let persisted = SyncStore::in_dir(dir.join("data")).load();
        assert_eq!(persisted.session.unwrap().token, "token-2");
        assert!(backend.refreshed);
    }
    assert!(rt.state.sync.error.is_none());

    api.lock().reject_all = true;
    let stale_owner = rt.state.sync.data.workspace.owner.clone();
    let stale_mappings = rt.state.sync.data.workspace.mappings.len();
    rt.update(|s, _| s.sync_now());
    rt.frame(DT);
    wait_until(&mut rt, "session expiry", |s| {
        !s.sync.data.signed_in() && s.sync.phase.is_none() && s.sync.rx.is_none()
    });
    assert!(
        rt.state
            .sync
            .error
            .as_deref()
            .unwrap()
            .contains("session expired")
    );
    assert_eq!(rt.state.sync.data.workspace.owner, stale_owner);
    assert_eq!(rt.state.sync.data.workspace.mappings.len(), stale_mappings);
    assert!(
        !rt.state.store.notes.is_empty(),
        "local notes remain after sign-out"
    );
    assert_eq!(rt.state.section, Section::Notes);
    let persisted = SyncStore::in_dir(dir.join("data")).load();
    assert!(persisted.session.is_none());
    assert!(persisted.workspace.initialized);
    assert_eq!(persisted.workspace.mappings.len(), stale_mappings);
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "account-welcome").is_some());
    assert!(by_key(&tree, "sign-in-ocean").is_some());
    let error = by_key(&tree, "account-error").expect("friendly expired-session message");
    assert_eq!(
        name_of(error),
        "Your session ended. Sign in again to keep syncing."
    );
    let visible = visible_text(&tree);
    assert!(!visible.contains("session expired"));
    assert!(!visible.contains(&api.base));
    assert!(!visible.to_ascii_lowercase().contains("sync server"));
    rt.click("account-cancel");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(name_of(by_key(&tree, "account-row").unwrap()).contains("Sign in to sync"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_failure_keeps_session_local_data_and_reports_error_in_ui() {
    let api = MockApi::start();
    let dir = std::env::temp_dir().join(format!(
        "sol-sync-fail-{}-{}",
        std::process::id(),
        sol::sync::generate_state()
    ));
    let _ = fs::remove_dir_all(&dir);
    let storage = Storage::in_dir(dir.join("data"));
    let now = 1_766_000_000_000_i64;
    let mut state = State::with_storage_and_clock(storage, now);
    state.sync.backend_override = Some(api.base.clone());
    state.sync.auto_sync = false;
    state.sync.data.device_id = "device-test-fail".into();
    state.sync.data.server_url = api.base.clone();
    state.sync.data.session = Some(sol::sync::Session {
        token: "token-1".into(),
        expires_at: "2027-03-26T00:00:00Z".into(),
        user: sol::sync::AccountProfile {
            id: 1,
            name: "Jane Doe".into(),
            email: "jane@example.com".into(),
            avatar_url: None,
        },
    });
    state.sync.data.workspace.owner = Some(format!("{}#1", api.base));
    state.sync.data.workspace.initialized = true;
    api.lock().add_session("token-1", "Sol desktop");
    api.lock().fail_sync_status = Some(500);
    let note_id = state.store.add_note(now, "Offline note", "Saved locally");
    let mut rt = start(state);
    rt.frame(0.0);

    rt.click("open-settings");
    rt.frame(DT);
    rt.click("account-open");
    rt.frame(DT);
    rt.click("sync-now");
    rt.frame(DT);
    wait_until(&mut rt, "sync failure reported", |s| {
        s.sync.error.as_deref() == Some("Sync database unavailable")
            && s.sync.phase.is_none()
            && s.sync.rx.is_none()
    });
    assert!(
        rt.state.sync.data.signed_in(),
        "transient failures keep the session"
    );
    assert_eq!(rt.state.store.note(note_id).unwrap().title, "Offline note");
    assert!(rt.state.sync.next_sync_at.is_none());
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "account-dialog").is_some());
    assert_eq!(name_of(by_key(&tree, "account-name").unwrap()), "Jane Doe");
    assert_eq!(
        name_of(by_key(&tree, "sync-status-text").unwrap()),
        "Sync paused"
    );
    let detail = by_key(&tree, "sync-status-detail").expect("friendly sync detail");
    assert_eq!(
        name_of(detail),
        "Sync is having trouble right now. Please try again in a moment."
    );
    let visible = visible_text(&tree);
    assert!(!visible.contains("Sync database unavailable"));
    assert!(!visible.contains("HTTP"));
    assert!(!visible.contains(&api.base));
    assert!(!visible.to_ascii_lowercase().contains("sync server"));
    // The Account window lists this device even while sync is paused.
    assert!(by_key(&tree, "session-row-1").is_some());
    assert!(contains_text(&tree, "This device"));

    rt.click("account-done");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(name_of(by_key(&tree, "account-row").unwrap()).contains("Sync paused"));
    assert!(by_key(&tree, "account-dialog").is_none());
    rt.click("account-row");
    rt.frame(DT);

    api.lock().fail_sync_status = None;
    rt.click("sync-now");
    rt.frame(DT);
    wait_until(&mut rt, "successful retry", |s| {
        s.sync.error.is_none()
            && s.sync.phase.is_none()
            && s.sync.rx.is_none()
            && s.sync.data.last_sync_ms.is_some()
    });
    assert!(
        api.lock()
            .log
            .iter()
            .any(|record| record["kind"] == "note" && record["data"]["title"] == "Offline note")
    );
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "sync-status-text").unwrap()),
        "All caught up"
    );
    let detail = name_of(by_key(&tree, "sync-status-detail").unwrap());
    assert!(detail.starts_with("Synced "), "detail: {detail}");
    assert!(by_key(&tree, "account-error").is_none());
    assert!(!visible_text(&tree).contains("Sync database unavailable"));
    let _ = fs::remove_dir_all(&dir);
}

fn scroll_settings_to(rt: &mut Runtime<State>, key: &str) {
    let body = rt.presented("settings-body").expect("settings body").0;
    let x = body[0] + body[2] * 0.5;
    let y = body[1] + body[3] * 0.5;
    for _ in 0..200 {
        let rect = rt
            .presented(key)
            .unwrap_or_else(|| panic!("missing {key} in settings"))
            .0;
        let center_y = rect[1] + rect[3] * 0.5;
        let top_ok = center_y >= body[1] + 8.0;
        let bottom_ok = center_y <= body[1] + body[3] - 8.0;
        if top_ok && bottom_ok {
            return;
        }
        let delta = if center_y < body[1] { 420.0 } else { -420.0 };
        rt.pointer_move(x, y);
        rt.wheel(x, y, delta);
        for _ in 0..4 {
            rt.frame(DT);
        }
    }
    panic!("could not scroll {key} into the settings viewport");
}

#[test]
fn settings_mcp_enable_generate_copy_and_revoke_keys() {
    let api = MockApi::start();
    let mut state = State::demo();
    state.sync.backend_override = Some(api.base.clone());
    state.sync.data.server_url = api.base.clone();
    state.sync.data.session = Some(sol::sync::Session {
        token: "token-1".into(),
        expires_at: "2027-03-26T00:00:00Z".into(),
        user: sol::sync::AccountProfile {
            id: 1,
            name: "Jane Doe".into(),
            email: "jane@example.com".into(),
            avatar_url: None,
        },
    });
    state.sync.data.workspace.owner = Some(format!("{}#1", api.base));
    state.sync.data.workspace.initialized = true;
    api.lock().add_session("token-1", "Sol desktop");
    let mut rt = start(state);
    rt.frame(0.0);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);

    rt.click("open-settings");
    rt.frame(DT);
    scroll_settings_to(&mut rt, "mcp-switch");
    let tree = rt.accessibility_json();
    let mcp_switch = by_key(&tree, "mcp-switch").expect("MCP switch in settings");
    assert_eq!(
        mcp_switch.get("role").and_then(Value::as_str),
        Some("switch")
    );
    assert_eq!(name_of(mcp_switch), "Enable MCP");
    assert!(!has_state(mcp_switch, "checked"));
    assert!(by_key(&tree, "mcp-url").is_none());
    assert!(by_key(&tree, "mcp-generate").is_none());

    // Enabling MCP shows the address and loads the account's keys.
    rt.click("mcp-switch");
    rt.frame(DT);
    assert!(rt.state.store.settings.mcp_enabled);
    assert!(rt.state.dirty);
    wait_until(&mut rt, "MCP keys loaded", |s| {
        s.sync.mcp_tokens_loaded && !s.sync.mcp_tokens_loading
    });
    rt.frame(DT);
    scroll_settings_to(&mut rt, "mcp-copy-url");
    let tree = rt.accessibility_json();
    assert!(has_state(by_key(&tree, "mcp-switch").unwrap(), "checked"));
    let url = format!("{}/api/mcp", api.base);
    assert_eq!(name_of(by_key(&tree, "mcp-url").unwrap()), url);
    assert_eq!(
        name_of(by_key(&tree, "mcp-copy-url").unwrap()),
        "Copy address"
    );
    assert_eq!(
        name_of(by_key(&tree, "mcp-generate").unwrap()),
        "Generate key"
    );
    assert!(by_key(&tree, "mcp-empty").is_some());
    assert_eq!(
        api.lock()
            .requests
            .iter()
            .filter(|(_, path, _, _)| path == "/api/mcp/tokens")
            .count(),
        1
    );

    rt.click("mcp-copy-url");
    rt.frame(DT);
    assert_eq!(
        board.content().expect("address copied").text(),
        url,
        "copy button should put the MCP address on the clipboard"
    );
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(text, _)| text == "MCP address copied")
    );

    // Generate the first key: the secret is shown once with a copy button.
    scroll_settings_to(&mut rt, "mcp-generate");
    rt.click("mcp-generate");
    rt.frame(DT);
    wait_until(&mut rt, "first MCP key", |s| {
        !s.sync.mcp_tokens_loading && s.sync.mcp_new_key.is_some()
    });
    assert_eq!(rt.state.sync.mcp_tokens.len(), 1);
    assert_eq!(rt.state.sync.mcp_tokens[0].name, "MCP key 1");
    assert_eq!(rt.state.sync.mcp_tokens[0].scopes, vec!["read", "write"]);
    let first_secret = rt.state.sync.mcp_new_key.as_ref().unwrap().token.clone();
    assert_eq!(first_secret, "sol_mcp_test-1");
    rt.frame(DT);
    scroll_settings_to(&mut rt, "mcp-copy-key");
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "mcp-key-1").is_some());
    assert!(by_key(&tree, "mcp-revoke-1").is_some());
    assert_eq!(
        name_of(by_key(&tree, "mcp-new-key-token").unwrap()),
        first_secret
    );
    assert_eq!(name_of(by_key(&tree, "mcp-copy-key").unwrap()), "Copy key");
    assert_eq!(
        by_key(&tree, "mcp-key-1")
            .unwrap()
            .get("name")
            .and_then(Value::as_str),
        Some("MCP key 1")
    );

    rt.click("mcp-copy-key");
    rt.frame(DT);
    assert_eq!(
        board.content().expect("key copied").text(),
        first_secret,
        "copy button should put the new MCP key on the clipboard"
    );
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(text, _)| text == "MCP key copied")
    );

    // Generate a second key; both remain listed and each can be revoked separately.
    scroll_settings_to(&mut rt, "mcp-generate");
    rt.click("mcp-generate");
    rt.frame(DT);
    wait_until(&mut rt, "second MCP key", |s| {
        !s.sync.mcp_tokens_loading
            && s.sync.mcp_tokens.len() == 2
            && s.sync
                .mcp_new_key
                .as_ref()
                .is_some_and(|key| key.info.id == 2)
    });
    assert_eq!(
        rt.state
            .sync
            .mcp_tokens
            .iter()
            .map(|key| key.name.as_str())
            .collect::<Vec<_>>(),
        vec!["MCP key 2", "MCP key 1"]
    );
    let first_post = api
        .lock()
        .requests
        .iter()
        .find(|(method, path, _, _)| method == "POST" && path == "/api/mcp/tokens")
        .cloned()
        .expect("create MCP token request");
    assert_eq!(first_post.2["name"], "MCP key 1");
    assert_eq!(first_post.2["scopes"], json!(["read", "write"]));
    let second_posts: Vec<_> = api
        .lock()
        .requests
        .iter()
        .filter(|(method, path, _, _)| method == "POST" && path == "/api/mcp/tokens")
        .cloned()
        .collect();
    assert_eq!(second_posts.len(), 2);
    assert_eq!(second_posts[1].2["name"], "MCP key 2");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "mcp-key-1").is_some());
    assert!(by_key(&tree, "mcp-key-2").is_some());
    assert_eq!(
        name_of(by_key(&tree, "mcp-new-key-token").unwrap()),
        "sol_mcp_test-2"
    );

    // Revoke the first key; the second stays active and its new-key card remains.
    scroll_settings_to(&mut rt, "mcp-revoke-1");
    rt.click("mcp-revoke-1");
    rt.frame(DT);
    wait_until(&mut rt, "first MCP key revoked", |s| {
        !s.sync.mcp_tokens_loading && s.sync.mcp_tokens.len() == 1
    });
    assert_eq!(rt.state.sync.mcp_tokens[0].id, 2);
    assert_eq!(rt.state.sync.mcp_new_key.as_ref().unwrap().info.id, 2);
    assert!(
        api.lock()
            .requests
            .iter()
            .any(|(method, path, _, _)| method == "DELETE" && path == "/api/mcp/tokens/1")
    );
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(text, _)| text == "MCP key revoked")
    );

    // Revoking the key currently shown as new clears the one-time secret.
    scroll_settings_to(&mut rt, "mcp-revoke-2");
    rt.click("mcp-revoke-2");
    rt.frame(DT);
    wait_until(&mut rt, "second MCP key revoked", |s| {
        !s.sync.mcp_tokens_loading && s.sync.mcp_tokens.is_empty()
    });
    assert!(rt.state.sync.mcp_new_key.is_none());
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "mcp-empty").is_some());
    assert!(by_key(&tree, "mcp-key-2").is_none());

    // Closing and reopening Settings clears any one-time secret but keeps the local toggle.
    scroll_settings_to(&mut rt, "mcp-generate");
    rt.click("mcp-generate");
    rt.frame(DT);
    wait_until(&mut rt, "third MCP key", |s| {
        !s.sync.mcp_tokens_loading && s.sync.mcp_new_key.is_some()
    });
    rt.click("settings-done");
    rt.frame(DT);
    assert!(!rt.state.settings_open);
    assert!(rt.state.sync.mcp_new_key.is_none());

    rt.click("open-settings");
    rt.frame(DT);
    wait_until(&mut rt, "MCP keys reloaded", |s| {
        s.sync.mcp_tokens_loaded && !s.sync.mcp_tokens_loading
    });
    rt.frame(DT);
    scroll_settings_to(&mut rt, "mcp-switch");
    let tree = rt.accessibility_json();
    assert!(has_state(by_key(&tree, "mcp-switch").unwrap(), "checked"));
    assert!(by_key(&tree, "mcp-key-3").is_some());
    assert!(by_key(&tree, "mcp-new-key").is_none());

    // Disabling hides the address/key panel until it is turned back on.
    scroll_settings_to(&mut rt, "mcp-switch");
    rt.click("mcp-switch");
    rt.frame(DT);
    assert!(!rt.state.store.settings.mcp_enabled);
    let tree = rt.accessibility_json();
    assert!(!has_state(by_key(&tree, "mcp-switch").unwrap(), "checked"));
    assert!(by_key(&tree, "mcp-url").is_none());
    assert!(by_key(&tree, "mcp-key-3").is_none());
}
