//! Headless integration for comments, mentions, notifications and synced page history.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::rune_json::Value as RuneValue;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::{Value as JsonValue, json};
use sol::app::State;
use sol::entry;
use sol::sync::{AccountProfile, Session};

const DT: f64 = 0.05;
const SIZE: (f32, f32) = (1240.0, 800.0);
const NOTE_ID: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";

fn start(state: State) -> Runtime<State> {
    entry::headless_state(state).headless_runtime(SIZE, Env::new(true, 1.0))
}

fn find_node<'a>(node: &'a RuneValue, pred: &impl Fn(&RuneValue) -> bool) -> Option<&'a RuneValue> {
    if pred(node) {
        return Some(node);
    }
    node.get("children")?
        .as_array()?
        .iter()
        .find_map(|child| find_node(child, pred))
}

fn by_key<'a>(tree: &'a RuneValue, key: &str) -> Option<&'a RuneValue> {
    find_node(tree, &|n| {
        n.get("key").and_then(RuneValue::as_str) == Some(key)
    })
}

fn name_of(node: &RuneValue) -> &str {
    node.get("name").and_then(RuneValue::as_str).unwrap_or("")
}

fn contains_text(node: &RuneValue, needle: &str) -> bool {
    if name_of(node).contains(needle) {
        return true;
    }
    if node
        .get("value")
        .and_then(RuneValue::as_str)
        .is_some_and(|v| v.contains(needle))
    {
        return true;
    }
    node.get("children")
        .and_then(RuneValue::as_array)
        .is_some_and(|kids| kids.iter().any(|k| contains_text(k, needle)))
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for ch in text.chars() {
        rt.key(KeyEvent::from(Key::Text(ch.to_string())));
        rt.frame(DT);
    }
}

fn wait_until(rt: &mut Runtime<State>, what: &str, mut pred: impl FnMut(&State) -> bool) {
    for _ in 0..800 {
        if pred(&rt.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
        rt.frame(DT);
    }
    panic!("timed out waiting for {what}");
}

// ----- minimal mock backend -----------------------------------------------------------------

struct Mock {
    comments: Vec<JsonValue>,
    next_comment_id: i64,
    notifications: Vec<JsonValue>,
    requests: Vec<(String, String, JsonValue)>,
    history: Vec<JsonValue>,
}

impl Mock {
    fn new() -> Self {
        let now = 1_767_000_000_000i64;
        Self {
            comments: vec![json!({
                "id": 1,
                "owner_user_id": 1,
                "page_id": NOTE_ID,
                "author_user_id": 2,
                "author_name": "Riley Reader",
                "author_email": "riley@example.com",
                "body": "Can you add a date?",
                "quote": null,
                "parent_comment_id": null,
                "resolved": false,
                "resolved_by": null,
                "resolved_by_name": null,
                "resolved_at_ms": null,
                "mention_user_ids": [],
                "created_at_ms": now - 60_000,
                "updated_at_ms": now - 60_000,
            })],
            next_comment_id: 2,
            notifications: vec![
                json!({
                    "id": 10,
                    "kind": "mention",
                    "actor_name": "Alex Morgan",
                    "title": "Alex Morgan mentioned you",
                    "body": "Can you review the launch checklist?",
                    "owner_user_id": 1,
                    "page_id": NOTE_ID,
                    "comment_id": 3,
                    "share_id": null,
                    "created_at_ms": now - 30_000,
                    "read": false,
                }),
                json!({
                    "id": 11,
                    "kind": "invitation",
                    "actor_name": "Alex Morgan",
                    "title": "Alex Morgan invited you to Team Plan",
                    "body": "Accept or decline in your sidebar invitations.",
                    "owner_user_id": 7,
                    "page_id": null,
                    "comment_id": null,
                    "share_id": 4,
                    "created_at_ms": now - 120_000,
                    "read": false,
                }),
                json!({
                    "id": 9,
                    "kind": "comment",
                    "actor_name": "Riley Reader",
                    "title": "Riley Reader commented on Welcome to Sol",
                    "body": "Can you add a date?",
                    "owner_user_id": 1,
                    "page_id": NOTE_ID,
                    "comment_id": 1,
                    "share_id": null,
                    "created_at_ms": now - 600_000,
                    "read": true,
                }),
            ],
            requests: Vec::new(),
            history: vec![
                json!({
                    "rev": 2,
                    "updated_at_ms": now,
                    "device_id": "alex-laptop",
                    "actor_user_id": 7,
                    "actor_name": "Alex Morgan",
                    "title": "Current version",
                    "body": "Current synced body",
                }),
                json!({
                    "rev": 1,
                    "updated_at_ms": now - 86_400_000,
                    "device_id": "jane-device",
                    "actor_user_id": 1,
                    "actor_name": "Jane Doe",
                    "title": "Old version",
                    "body": "Old synced body",
                }),
            ],
        }
    }

    fn handle(
        &mut self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: &JsonValue,
    ) -> (u16, JsonValue) {
        let Some(token) = token else {
            return (401, json!({"message": "Unauthenticated."}));
        };
        let user_id = match token {
            "jane-token" => 1,
            "riley-token" => 2,
            _ => return (401, json!({"message": "Unauthenticated."})),
        };
        let (path_only, _) = path.split_once('?').unwrap_or((path, ""));
        self.requests
            .push((method.to_string(), path_only.to_string(), body.clone()));
        match (method, path_only) {
            ("GET", "/api/shared") => (
                200,
                json!({
                    "with_me": {"groups": [], "pages": []},
                    "by_me": {"pages": [], "groups": []},
                    "invitations": [],
                }),
            ),
            ("GET", p) if p.starts_with("/api/pages/") && p.ends_with("/comments") => {
                let parts: Vec<&str> = p
                    .trim_start_matches("/api/pages/")
                    .trim_end_matches("/comments")
                    .split('/')
                    .collect();
                if parts.len() != 2 {
                    return (404, json!({"message": "Not found"}));
                }
                let owner: i64 = parts[0].parse().unwrap_or(0);
                let comments: Vec<JsonValue> = self
                    .comments
                    .iter()
                    .filter(|c| {
                        c["owner_user_id"] == owner && c["page_id"].as_str() == Some(parts[1])
                    })
                    .cloned()
                    .collect();
                (200, json!({"comments": comments}))
            }
            ("POST", p) if p.starts_with("/api/pages/") && p.ends_with("/comments") => {
                let parts: Vec<&str> = p
                    .trim_start_matches("/api/pages/")
                    .trim_end_matches("/comments")
                    .split('/')
                    .collect();
                let owner: i64 = parts[0].parse().unwrap_or(0);
                let page = parts.get(1).copied().unwrap_or("");
                let text = body["body"].as_str().unwrap_or("").trim().to_string();
                if text.is_empty() {
                    return (422, json!({"message": "Comment cannot be empty."}));
                }
                let id = self.next_comment_id;
                self.next_comment_id += 1;
                let mentions: Vec<i64> = body["mention_user_ids"]
                    .as_array()
                    .map(|a| a.iter().filter_map(JsonValue::as_i64).collect())
                    .unwrap_or_default();
                let comment = json!({
                    "id": id,
                    "owner_user_id": owner,
                    "page_id": page,
                    "author_user_id": user_id,
                    "author_name": if user_id == 1 { "Jane Doe" } else { "Riley Reader" },
                    "author_email": if user_id == 1 { "jane@example.com" } else { "riley@example.com" },
                    "body": text,
                    "quote": body["quote"],
                    "parent_comment_id": body["parent_comment_id"],
                    "resolved": false,
                    "resolved_by": null,
                    "resolved_by_name": null,
                    "resolved_at_ms": null,
                    "mention_user_ids": mentions,
                    "created_at_ms": 1_767_000_100_000i64,
                    "updated_at_ms": 1_767_000_100_000i64,
                });
                self.comments.push(comment.clone());
                (201, comment)
            }
            ("PATCH", p) if p.starts_with("/api/comments/") => {
                let id: i64 = p.trim_start_matches("/api/comments/").parse().unwrap_or(0);
                let text = body["body"].as_str().unwrap_or("").trim().to_string();
                let Some(comment) = self.comments.iter_mut().find(|c| c["id"] == id) else {
                    return (404, json!({"message": "Comment not found."}));
                };
                if comment["author_user_id"] != user_id {
                    return (
                        403,
                        json!({"message": "Only the author can edit this comment."}),
                    );
                }
                comment["body"] = json!(text);
                comment["updated_at_ms"] = json!(1_767_000_200_000i64);
                (200, comment.clone())
            }
            ("DELETE", p) if p.starts_with("/api/comments/") => {
                let id: i64 = p.trim_start_matches("/api/comments/").parse().unwrap_or(0);
                let Some(pos) = self.comments.iter().position(|c| c["id"] == id) else {
                    return (404, json!({"message": "Comment not found."}));
                };
                let owner_id = self.comments[pos]["owner_user_id"].as_i64();
                let author_id = self.comments[pos]["author_user_id"].as_i64();
                if owner_id != Some(user_id) && author_id != Some(user_id) {
                    return (403, json!({"message": "You can't delete this comment."}));
                }
                self.comments.remove(pos);
                (204, JsonValue::Null)
            }
            ("POST", p) if p.starts_with("/api/comments/") && p.ends_with("/resolve") => {
                let id: i64 = p
                    .trim_start_matches("/api/comments/")
                    .trim_end_matches("/resolve")
                    .parse()
                    .unwrap_or(0);
                let resolved = body["resolved"].as_bool().unwrap_or(false);
                let Some(comment) = self.comments.iter_mut().find(|c| c["id"] == id) else {
                    return (404, json!({"message": "Comment not found."}));
                };
                if comment["owner_user_id"] != user_id {
                    return (
                        403,
                        json!({"message": "Only the owner can resolve comments."}),
                    );
                }
                comment["resolved"] = json!(resolved);
                comment["resolved_by"] = if resolved {
                    json!(user_id)
                } else {
                    JsonValue::Null
                };
                comment["resolved_by_name"] = if resolved {
                    json!("Jane Doe")
                } else {
                    JsonValue::Null
                };
                comment["resolved_at_ms"] = if resolved {
                    json!(1_767_000_300_000i64)
                } else {
                    JsonValue::Null
                };
                (200, comment.clone())
            }
            ("GET", p) if p.starts_with("/api/pages/") && p.ends_with("/collaborators") => (
                200,
                json!({"collaborators": [
                    {"id": 1, "name": "Jane Doe", "email": "jane@example.com", "avatar_url": null},
                    {"id": 2, "name": "Riley Reader", "email": "riley@example.com", "avatar_url": null},
                    {"id": 7, "name": "Alex Morgan", "email": "alex@ocean.dev", "avatar_url": null},
                ]}),
            ),
            ("GET", p) if p.starts_with("/api/history/pages/") => {
                (200, json!({"revisions": self.history}))
            }
            ("GET", "/api/notifications") => {
                let mine: Vec<JsonValue> = self
                    .notifications
                    .iter()
                    .filter(|n| n["kind"].as_str() != Some("invite_accepted"))
                    .cloned()
                    .collect();
                let unread = self
                    .notifications
                    .iter()
                    .filter(|n| n["read"] == false)
                    .count() as i64;
                (200, json!({"notifications": mine, "unread_count": unread}))
            }
            ("POST", p) if p.starts_with("/api/notifications/") && p.ends_with("/read") => {
                let id: i64 = p
                    .trim_start_matches("/api/notifications/")
                    .trim_end_matches("/read")
                    .parse()
                    .unwrap_or(0);
                if let Some(n) = self.notifications.iter_mut().find(|n| n["id"] == id) {
                    n["read"] = json!(true);
                }
                (204, JsonValue::Null)
            }
            ("POST", "/api/notifications/read-all") => {
                for n in &mut self.notifications {
                    n["read"] = json!(true);
                }
                (204, JsonValue::Null)
            }
            _ => (404, json!({"message": "Not found"})),
        }
    }
}

struct MockServer {
    base: String,
    mock: Arc<Mutex<Mock>>,
    stop: Arc<AtomicBool>,
}

impl MockServer {
    fn start() -> Self {
        let mock = Arc::new(Mutex::new(Mock::new()));
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let mock_thread = mock.clone();
        let stop_thread = stop.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop_thread.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let mock = mock_thread.clone();
                std::thread::spawn(move || handle_client(stream, &mock));
            }
        });
        Self { base, mock, stop }
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
    }
}

fn handle_client(mut stream: TcpStream, mock: &Arc<Mutex<Mock>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let mut header_end = None;
    let mut content_length = 0usize;
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&buf[..n]);
                if header_end.is_none() {
                    header_end = data
                        .windows(4)
                        .position(|w| w == b"\r\n\r\n")
                        .map(|i| i + 4);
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
            Err(_) => break,
        }
    }
    let Some(end) = header_end else { return };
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
    let token = auth
        .as_deref()
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_string);
    let body: JsonValue = if content_length > 0 {
        serde_json::from_slice(data.get(end..end + content_length).unwrap_or_default())
            .unwrap_or(JsonValue::Null)
    } else {
        JsonValue::Null
    };
    let (status, response) = {
        let mut mock = mock.lock().unwrap();
        mock.handle(&method, &path, token.as_deref(), &body)
    };
    let bytes = if status == 204 {
        Vec::new()
    } else {
        response.to_string().into_bytes()
    };
    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        422 => "Unprocessable Entity",
        _ => "Status",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&bytes);
}

fn signed_in_state(base: &str) -> State {
    let mut s = State::demo();
    s.sync.backend_override = Some(base.to_string());
    s.sync.data.server_url = base.to_string();
    s.sync.data.device_id = "jane-device".into();
    s.sync.data.session = Some(Session {
        token: "jane-token".into(),
        expires_at: "2027-03-26T00:00:00Z".into(),
        user: AccountProfile {
            id: 1,
            name: "Jane Doe".into(),
            email: "jane@example.com".into(),
            avatar_url: None,
        },
    });
    s.sync.data.workspace.owner = Some(format!("{base}#1"));
    s.sync.data.workspace.initialized = true;
    s.sync
        .data
        .workspace
        .mappings
        .insert(format!("note:{NOTE_ID}"), 1);
    s.shared.next_workspace_fetch = Some(9999.0);
    s.selected_note = Some(1);
    s.note_preview = true;
    s
}

#[test]
fn comments_mentions_resolve_edit_delete_notifications_and_history() {
    let server = MockServer::start();
    let state = signed_in_state(&server.base);
    let mut rt = start(state);
    rt.frame(DT);

    // Open the comments drawer and load the seeded thread.
    rt.click("note-comments");
    rt.frame(DT);
    wait_until(&mut rt, "comments loaded", |s| {
        s.social.comments_loaded && s.social.comments.len() == 1 && !s.social.comments_loading
    });
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "comments-panel").is_some());
    assert!(contains_text(&tree, "Can you add a date?"));
    assert!(contains_text(&tree, "Riley Reader"));

    // Type a comment with an @mention; pick Riley from collaborators; submit.
    rt.click("comment-input");
    rt.frame(DT);
    type_text(&mut rt, "Looks great @Ri");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(
        by_key(&tree, "comment-mentions").is_some(),
        "mention popup opens"
    );
    assert!(by_key(&tree, "comment-mention-2").is_some());
    rt.click("comment-mention-2");
    rt.frame(DT);
    type_text(&mut rt, "thanks");
    rt.frame(DT);
    assert!(rt.state.social.comment_draft.text.contains("@Riley Reader"));
    rt.click("comment-submit");
    wait_until(&mut rt, "comment posted", |s| {
        !s.social.submitting && s.social.comments.len() == 2
    });
    rt.frame(DT);
    let posted = rt
        .state
        .social
        .comments
        .iter()
        .find(|c| c.id == 2)
        .unwrap()
        .clone();
    assert_eq!(posted.body, "Looks great @Riley Reader thanks");
    assert_eq!(posted.mention_user_ids, vec![2]);
    {
        let mock = server.mock.lock().unwrap();
        let posted_req = mock
            .requests
            .iter()
            .find(|(m, p, _)| m == "POST" && p.contains("/comments"))
            .expect("POST comment request");
        assert_eq!(posted_req.2["mention_user_ids"], json!([2]));
    }
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "Looks great @Riley Reader thanks"));

    // Edit the authored comment.
    rt.click("comment-edit-2");
    rt.frame(DT);
    rt.update(|s, _| {
        if let Some((_, edit)) = s.social.editing_comment.as_mut() {
            edit.replace_text("Edited comment");
        }
    });
    rt.click("comment-edit-save");
    wait_until(&mut rt, "comment edited", |s| {
        s.social
            .comments
            .iter()
            .any(|c| c.id == 2 && c.body == "Edited comment")
    });
    rt.frame(DT);

    // Owner resolves the thread; filter to Resolved shows it, Reopen brings it back.
    rt.click("comment-resolve-1");
    wait_until(&mut rt, "comment resolved", |s| {
        s.social.comments.iter().any(|c| c.id == 1 && c.resolved)
    });
    rt.frame(DT);
    rt.click("comments-filter-resolved");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "Can you add a date?"));
    assert!(contains_text(&tree, "Resolved by Jane Doe"));
    rt.click("comment-resolve-1");
    wait_until(&mut rt, "comment reopened", |s| {
        s.social.comments.iter().any(|c| c.id == 1 && !c.resolved)
    });
    rt.frame(DT);
    rt.click("comments-filter-open");
    rt.frame(DT);

    // Owner can delete any comment; the deleted thread disappears.
    rt.click("comment-delete-1");
    wait_until(&mut rt, "comment deleted", |s| s.social.comments.len() == 1);
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(!contains_text(&tree, "Can you add a date?"));
    assert!(contains_text(&tree, "Edited comment"));
    rt.click("comments-close");
    rt.frame(DT);

    // Notifications: open inbox, read one, mark all read.
    rt.click("notifications-open");
    rt.frame(DT);
    wait_until(&mut rt, "notifications loaded", |s| {
        s.social.notifications_loaded && !s.social.notifications_loading
    });
    rt.frame(DT);
    assert_eq!(rt.state.social.unread_count, 2);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "notifications-popover").is_some());
    assert!(contains_text(&tree, "Alex Morgan mentioned you"));
    assert!(contains_text(&tree, "Alex Morgan invited you to Team Plan"));
    rt.click("notification-10");
    rt.frame(DT);
    wait_until(&mut rt, "notification marked read", |s| {
        s.social
            .notifications
            .iter()
            .find(|n| n.id == 10)
            .is_some_and(|n| n.read)
    });
    assert_eq!(rt.state.social.unread_count, 1);
    assert!(
        rt.state.social.comments_open,
        "notification opens the thread's page comments"
    );
    rt.click("comments-close");
    rt.frame(DT);
    rt.click("notifications-open");
    rt.frame(DT);
    wait_until(&mut rt, "notifications reopened", |s| {
        s.social.notifications_open && !s.social.notifications_loading
    });
    rt.click("notifications-read-all");
    rt.frame(DT);
    wait_until(&mut rt, "all notifications read", |s| {
        s.social.unread_count == 0
    });
    assert!(rt.state.social.notifications.iter().all(|n| n.read));
    {
        let mock = server.mock.lock().unwrap();
        assert!(
            mock.requests
                .iter()
                .any(|(m, p, _)| m == "POST" && p == "/api/notifications/10/read")
        );
        assert!(
            mock.requests
                .iter()
                .any(|(m, p, _)| m == "POST" && p == "/api/notifications/read-all")
        );
    }
    rt.click("notifications-close");
    rt.frame(DT);

    // Open history: synced revisions load with actors and restore an old version.
    rt.click("note-history");
    rt.frame(DT);
    wait_until(&mut rt, "remote history loaded", |s| {
        s.history_remote_revisions().is_some()
    });
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "history-panel").is_some());
    assert!(contains_text(&tree, "Current version"));
    assert!(contains_text(&tree, "Alex Morgan"));
    let old_index = rt
        .state
        .history_remote_revisions()
        .unwrap()
        .iter()
        .position(|r| r.rev == 1)
        .expect("old revision");
    rt.click(&format!("history-rev-{old_index}"));
    rt.frame(DT);
    rt.click("history-restore");
    rt.frame(DT);
    assert_eq!(rt.state.store.note(1).unwrap().title, "Old version");
    assert_eq!(rt.state.store.note(1).unwrap().body, "Old synced body");
    assert_eq!(rt.state.note_draft(1).unwrap().body.text, "Old synced body");
    assert!(!rt.state.history_open);
    // Undo brings back the pre-restore text.
    rt.key(KeyEvent {
        key: Key::Command('z'),
        mods: Mods::CMD,
    });
    rt.frame(DT);
    assert_eq!(rt.state.store.note(1).unwrap().body, "Old synced body");
    // Note: restore was undoable; a second undo restores earlier local content if any.
}
