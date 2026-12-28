//! End-to-end headless tests for internal invitations, directory search and live collaboration.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::rune_json::Value as RuneValue;
use rune::{Env, Key, KeyEvent, Runtime};
use serde_json::{Value as JsonValue, json};
use sol::app::{NoteDraft, Section, State};
use sol::entry;
use sol::model::Store;
use sol::sharing::CollabStatus;
use sol::sync::{self, AccountProfile, Session};

const DT: f64 = 0.05;
const SIZE: (f32, f32) = (1240.0, 800.0);

const GROUP_ID: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const NOTE_ONE: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const NOTE_TWO: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
const NOTE_STANDALONE: &str = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";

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
    find_node(tree, &|node| {
        node.get("key").and_then(RuneValue::as_str) == Some(key)
    })
}

fn name_of(node: &RuneValue) -> &str {
    node.get("name").and_then(RuneValue::as_str).unwrap_or("")
}

fn contains_text(node: &RuneValue, needle: &str) -> bool {
    if name_of(node).contains(needle)
        || node
            .get("value")
            .and_then(RuneValue::as_str)
            .is_some_and(|value| value.contains(needle))
    {
        return true;
    }
    node.get("children")
        .and_then(RuneValue::as_array)
        .is_some_and(|children| children.iter().any(|child| contains_text(child, needle)))
}

fn wait_until(rt: &mut Runtime<State>, what: &str, pred: impl Fn(&State) -> bool) {
    for _ in 0..3000 {
        if pred(&rt.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
        rt.frame(DT);
    }
    panic!("timed out waiting for {what}");
}

fn wait_both(
    a: &mut Runtime<State>,
    b: &mut Runtime<State>,
    what: &str,
    pred: impl Fn(&State, &State) -> bool,
) {
    for _ in 0..3000 {
        if pred(&a.state, &b.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
        a.frame(DT);
        b.frame(DT);
    }
    panic!("timed out waiting for {what}");
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for ch in text.chars() {
        rt.key(KeyEvent::from(Key::Text(ch.to_string())));
        rt.frame(DT);
    }
}

// ----- mock sharing backend ----------------------------------------------------------------

#[derive(Clone)]
struct PageRec {
    owner_user_id: i64,
    group_id: Option<String>,
    title: String,
    body: String,
    pinned: bool,
    created_ms: i64,
    updated_ms: i64,
    order: i64,
    rev: i64,
    deleted: bool,
}

#[derive(Clone)]
struct GroupRec {
    owner_user_id: i64,
    name: String,
    collapsed: bool,
    created_ms: i64,
}

#[derive(Clone)]
struct ShareRec {
    owner_user_id: i64,
    id: i64,
    kind: String,
    resource_id: String,
    email: String,
    name: Option<String>,
    linked: bool,
    status: String,
    permission: String,
}

#[derive(Clone)]
struct DirectoryUserRec {
    id: i64,
    name: &'static str,
    email: &'static str,
}

const DIRECTORY: &[DirectoryUserRec] = &[
    DirectoryUserRec {
        id: 1,
        name: "Olivia Owner",
        email: "owner@example.com",
    },
    DirectoryUserRec {
        id: 2,
        name: "Riley Reader",
        email: "recipient@example.com",
    },
    DirectoryUserRec {
        id: 3,
        name: "Sam Stranger",
        email: "stranger@example.com",
    },
    DirectoryUserRec {
        id: 4,
        name: "Jordan Lee",
        email: "jordan@example.com",
    },
    DirectoryUserRec {
        id: 5,
        name: "Riley Chen",
        email: "riley.chen@example.com",
    },
];

#[derive(Clone)]
struct PresenceRec {
    owner_user_id: i64,
    page_id: String,
    user_id: i64,
    device_id: String,
    field: Option<String>,
    typing: bool,
    cursor: Option<i64>,
    selection_end: Option<i64>,
    seen: u64,
}

struct Backend {
    groups: BTreeMap<String, GroupRec>,
    pages: BTreeMap<String, PageRec>,
    shares: Vec<ShareRec>,
    next_share_id: i64,
    presence: Vec<PresenceRec>,
    poll_counter: u64,
    requests: Vec<(String, String, JsonValue, Option<String>)>,
}

impl Backend {
    fn new() -> Self {
        let mut backend = Self {
            groups: BTreeMap::new(),
            pages: BTreeMap::new(),
            shares: Vec::new(),
            next_share_id: 1,
            presence: Vec::new(),
            poll_counter: 0,
            requests: Vec::new(),
        };
        backend.groups.insert(
            GROUP_ID.to_string(),
            GroupRec {
                owner_user_id: 1,
                name: "Team Plan".into(),
                collapsed: false,
                created_ms: 1_766_000_000_000,
            },
        );
        for (id, group, title, body, order) in [
            (NOTE_ONE, Some(GROUP_ID), "Roadmap", "First draft", 0),
            (NOTE_TWO, Some(GROUP_ID), "Launch notes", "Second page", 1),
            (NOTE_STANDALONE, None, "Private page", "Only the owner", 2),
        ] {
            backend.pages.insert(
                id.to_string(),
                PageRec {
                    owner_user_id: 1,
                    group_id: group.map(str::to_string),
                    title: title.into(),
                    body: body.into(),
                    pinned: false,
                    created_ms: 1_766_000_000_000,
                    updated_ms: 1_766_000_001_000 + order,
                    order,
                    rev: 1,
                    deleted: false,
                },
            );
        }
        backend
    }

    fn user_by_id(user_id: i64) -> Option<(i64, &'static str, &'static str)> {
        DIRECTORY
            .iter()
            .find(|user| user.id == user_id)
            .map(|user| (user.id, user.name, user.email))
    }

    fn user_by_email(email: &str) -> Option<&'static DirectoryUserRec> {
        DIRECTORY
            .iter()
            .find(|user| user.email.eq_ignore_ascii_case(email))
    }

    fn token_user(token: &str) -> Option<(i64, &'static str, &'static str)> {
        match token {
            "owner-token" => Self::user_by_id(1),
            "recipient-token" => Self::user_by_id(2),
            "stranger-token" => Self::user_by_id(3),
            "jordan-token" => Self::user_by_id(4),
            _ => None,
        }
    }

    fn perm_rank(permission: &str) -> u8 {
        match permission {
            "delete" => 3,
            "edit" => 2,
            _ => 1,
        }
    }

    fn normalized_permission(permission: &str) -> &'static str {
        match permission.trim().to_ascii_lowercase().as_str() {
            "read" => "read",
            "delete" => "delete",
            _ => "edit",
        }
    }

    fn accepted_permission(
        &self,
        owner_user_id: i64,
        kind: &str,
        resource_id: &str,
        email: &str,
    ) -> Option<&'static str> {
        self.shares
            .iter()
            .filter(|share| {
                share.owner_user_id == owner_user_id
                    && share.kind == kind
                    && share.resource_id == resource_id
                    && share.email == email
                    && share.status == "accepted"
            })
            .map(|share| Self::normalized_permission(&share.permission))
            .max_by_key(|permission| Self::perm_rank(permission))
    }

    fn effective_permission(
        &self,
        user_id: i64,
        email: &str,
        page_id: &str,
        page: &PageRec,
    ) -> Option<&'static str> {
        if page.owner_user_id == user_id {
            return Some("delete");
        }
        let page_perm = self.accepted_permission(page.owner_user_id, "page", page_id, email);
        let group_perm = page.group_id.as_deref().and_then(|group_id| {
            self.accepted_permission(page.owner_user_id, "group", group_id, email)
        });
        match (page_perm, group_perm) {
            (Some(a), Some(b)) => Some(if Self::perm_rank(a) >= Self::perm_rank(b) {
                a
            } else {
                b
            }),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    fn share_json(share: &ShareRec) -> JsonValue {
        json!({
            "id": share.id,
            "kind": share.kind,
            "resource_id": share.resource_id,
            "email": share.email,
            "name": share.name,
            "linked": share.linked,
            "status": share.status,
            "permission": Self::normalized_permission(&share.permission),
        })
    }

    fn page_json(
        &self,
        page_id: &str,
        page: &PageRec,
        shared_via_group: bool,
        permission: &str,
    ) -> JsonValue {
        let (_, owner_name, owner_email) = Self::user_by_id(page.owner_user_id).unwrap_or((
            0,
            "Olivia Owner",
            "owner@example.com",
        ));
        json!({
            "owner_user_id": page.owner_user_id,
            "owner_name": owner_name,
            "owner_email": owner_email,
            "page_id": page_id,
            "group_id": page.group_id,
            "shared_via_group": shared_via_group,
            "title": page.title,
            "body": page.body,
            "pinned": page.pinned,
            "created_ms": page.created_ms,
            "updated_ms": page.updated_ms,
            "order": page.order,
            "permission": permission,
        })
    }

    fn invitations_json(&self, user_id: i64, email: &str) -> Vec<JsonValue> {
        let mut pending: Vec<&ShareRec> = self
            .shares
            .iter()
            .filter(|share| {
                share.owner_user_id != user_id && share.email == email && share.status == "pending"
            })
            .collect();
        pending.sort_by_key(|share| std::cmp::Reverse(share.id));
        pending
            .into_iter()
            .filter_map(|share| {
                let (_, owner_name, owner_email) = Self::user_by_id(share.owner_user_id)?;
                let (title, page_count) = if share.kind == "group" {
                    let group = self.groups.get(&share.resource_id)?;
                    let count = self
                        .pages
                        .values()
                        .filter(|page| {
                            !page.deleted
                                && page.owner_user_id == share.owner_user_id
                                && page.group_id.as_deref() == Some(share.resource_id.as_str())
                        })
                        .count() as i64;
                    (group.name.clone(), count)
                } else {
                    let page = self.pages.get(&share.resource_id)?;
                    if page.deleted {
                        return None;
                    }
                    (page.title.clone(), 1)
                };
                Some(json!({
                    "id": share.id,
                    "owner_user_id": share.owner_user_id,
                    "kind": share.kind,
                    "resource_id": share.resource_id,
                    "owner_name": owner_name,
                    "owner_email": owner_email,
                    "title": title,
                    "page_count": page_count,
                    "permission": Self::normalized_permission(&share.permission),
                    "created_at": 0,
                }))
            })
            .collect()
    }

    fn workspace_json(&self, user_id: i64, email: &str) -> JsonValue {
        let mut groups = Vec::new();
        let mut pages: Vec<JsonValue> = Vec::new();
        let mut seen_pages: Vec<String> = Vec::new();
        let mut shared_groups: Vec<&ShareRec> = self
            .shares
            .iter()
            .filter(|share| {
                share.owner_user_id != user_id
                    && share.kind == "group"
                    && share.email == email
                    && share.status == "accepted"
            })
            .collect();
        shared_groups.sort_by(|a, b| a.resource_id.cmp(&b.resource_id));
        for share in shared_groups {
            let Some(group) = self.groups.get(&share.resource_id) else {
                continue;
            };
            let (_, owner_name, owner_email) = Self::user_by_id(group.owner_user_id).unwrap_or((
                0,
                "Olivia Owner",
                "owner@example.com",
            ));
            groups.push(json!({
                "owner_user_id": group.owner_user_id,
                "owner_name": owner_name,
                "owner_email": owner_email,
                "group_id": share.resource_id,
                "name": group.name,
                "collapsed": group.collapsed,
                "created_ms": group.created_ms,
                "permission": Self::normalized_permission(&share.permission),
            }));
            let mut group_pages: Vec<(&String, &PageRec)> = self
                .pages
                .iter()
                .filter(|(_, page)| {
                    !page.deleted
                        && page.owner_user_id == group.owner_user_id
                        && page.group_id.as_deref() == Some(share.resource_id.as_str())
                })
                .collect();
            group_pages.sort_by_key(|(_, page)| (page.order, page.created_ms));
            for (page_id, page) in group_pages {
                seen_pages.push(page_id.clone());
                let permission = self
                    .effective_permission(user_id, email, page_id, page)
                    .unwrap_or("edit");
                pages.push(self.page_json(page_id, page, true, permission));
            }
        }
        for share in self.shares.iter().filter(|share| {
            share.owner_user_id != user_id
                && share.kind == "page"
                && share.email == email
                && share.status == "accepted"
        }) {
            if seen_pages.contains(&share.resource_id) {
                continue;
            }
            let Some(page) = self.pages.get(&share.resource_id) else {
                continue;
            };
            if page.deleted || page.owner_user_id == user_id {
                continue;
            }
            seen_pages.push(share.resource_id.clone());
            let permission = self
                .effective_permission(user_id, email, &share.resource_id, page)
                .unwrap_or("edit");
            pages.push(self.page_json(&share.resource_id, page, false, permission));
        }

        let mine: Vec<&ShareRec> = self
            .shares
            .iter()
            .filter(|share| share.owner_user_id == user_id && share.status == "accepted")
            .collect();
        let mut page_ids: Vec<String> = mine
            .iter()
            .filter(|share| share.kind == "page")
            .map(|share| share.resource_id.clone())
            .collect();
        page_ids.sort();
        page_ids.dedup();
        let mut group_ids: Vec<String> = mine
            .iter()
            .filter(|share| share.kind == "group")
            .map(|share| share.resource_id.clone())
            .collect();
        group_ids.sort();
        group_ids.dedup();

        json!({
            "with_me": { "groups": groups, "pages": pages },
            "by_me": { "pages": page_ids, "groups": group_ids },
            "invitations": self.invitations_json(user_id, email),
        })
    }

    fn search_users(&self, caller_id: i64, query: &str) -> Vec<JsonValue> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut matches: Vec<&DirectoryUserRec> = DIRECTORY
            .iter()
            .filter(|user| {
                user.id != caller_id
                    && (user.name.to_lowercase().contains(&needle)
                        || user.email.to_lowercase().contains(&needle))
            })
            .collect();
        matches.sort_by_key(|user| user.name);
        matches
            .into_iter()
            .take(8)
            .map(|user| {
                json!({
                    "id": user.id,
                    "name": user.name,
                    "email": user.email,
                    "avatar_url": null,
                })
            })
            .collect()
    }

    fn create_share(
        &mut self,
        caller_id: i64,
        caller_email: &str,
        kind: &str,
        resource_id: &str,
        email: &str,
        permission: &str,
    ) -> (u16, JsonValue) {
        let email = email.trim().to_ascii_lowercase();
        if !email.contains('@') {
            return (
                422,
                json!({"message": "Enter a valid email or choose a person."}),
            );
        }
        if email == caller_email {
            return (422, json!({"message": "You can't share with yourself."}));
        }
        let Some(recipient) = Self::user_by_email(&email) else {
            return (
                422,
                json!({"message": "No Sol account matches that person."}),
            );
        };
        let owned = match kind {
            "page" => self
                .pages
                .get(resource_id)
                .is_some_and(|page| !page.deleted && page.owner_user_id == caller_id),
            "group" => self
                .groups
                .get(resource_id)
                .is_some_and(|group| group.owner_user_id == caller_id),
            _ => false,
        };
        if !owned {
            return (
                404,
                json!({"message": "This page hasn't finished syncing yet. Please try again in a moment."}),
            );
        }
        if let Some(index) = self.shares.iter().position(|share| {
            share.owner_user_id == caller_id
                && share.kind == kind
                && share.resource_id == resource_id
                && share.email == email
        }) {
            self.shares[index].permission = permission.to_string();
            let existing = self.shares[index].clone();
            return (201, Self::share_json(&existing));
        }
        let share = ShareRec {
            owner_user_id: caller_id,
            id: self.next_share_id,
            kind: kind.to_string(),
            resource_id: resource_id.to_string(),
            email,
            name: Some(recipient.name.to_string()),
            linked: true,
            status: "pending".to_string(),
            permission: permission.to_string(),
        };
        self.next_share_id += 1;
        let json = Self::share_json(&share);
        self.shares.push(share);
        (201, json)
    }

    fn seed_accepted(
        &mut self,
        owner_user_id: i64,
        kind: &str,
        resource_id: &str,
        email: &str,
    ) -> i64 {
        let recipient = Self::user_by_email(email);
        if let Some(existing) = self.shares.iter_mut().find(|share| {
            share.owner_user_id == owner_user_id
                && share.kind == kind
                && share.resource_id == resource_id
                && share.email == email
        }) {
            existing.status = "accepted".into();
            existing.linked = true;
            return existing.id;
        }
        let share = ShareRec {
            owner_user_id,
            id: self.next_share_id,
            kind: kind.to_string(),
            resource_id: resource_id.to_string(),
            email: email.to_string(),
            name: recipient.map(|user| user.name.to_string()),
            linked: true,
            status: "accepted".to_string(),
            permission: "edit".to_string(),
        };
        let id = share.id;
        self.next_share_id += 1;
        self.shares.push(share);
        id
    }

    fn collab_poll(
        &mut self,
        user_id: i64,
        _user_name: &str,
        user_email: &str,
        page_id: &str,
        body: &JsonValue,
    ) -> (u16, JsonValue) {
        let owner_user_id = body["owner_user_id"].as_i64().unwrap_or(0);
        let Some(page) = self.pages.get(page_id) else {
            return (404, json!({"message": "This page isn't available."}));
        };
        if page.owner_user_id != owner_user_id || page.deleted {
            return (404, json!({"message": "This page isn't available."}));
        }
        let Some(permission) = self.effective_permission(user_id, user_email, page_id, page) else {
            return (
                403,
                json!({"message": "This page isn't shared with you anymore."}),
            );
        };
        let can_edit = permission != "read";
        let can_delete = permission == "delete";
        let device_id = body["device_id"].as_str().unwrap_or("").to_string();
        self.poll_counter += 1;
        let seen = self.poll_counter;
        self.presence.retain(|entry| {
            !(entry.owner_user_id == owner_user_id
                && entry.page_id == page_id
                && entry.user_id == user_id
                && entry.device_id == device_id)
        });
        self.presence.push(PresenceRec {
            owner_user_id,
            page_id: page_id.to_string(),
            user_id,
            device_id,
            field: if can_edit {
                body["field"].as_str().map(str::to_string)
            } else {
                None
            },
            typing: can_edit && body["typing"].as_bool().unwrap_or(false),
            cursor: if can_edit {
                body["cursor"].as_i64()
            } else {
                None
            },
            selection_end: if can_edit {
                body["selection_end"].as_i64()
            } else {
                None
            },
            seen,
        });
        let cutoff = seen.saturating_sub(30);
        self.presence.retain(|entry| entry.seen >= cutoff);

        let mut conflict_title = false;
        let mut conflict_body = false;
        let mut changed = false;
        let mut new_title = None;
        let mut new_body = None;
        if let Some(pushed) = body.get("push_title").and_then(|value| value.as_str()) {
            let base = body.get("push_title_base").and_then(|value| value.as_str());
            if can_edit && base == Some(page.title.as_str()) {
                new_title = Some(pushed.to_string());
            } else {
                conflict_title = true;
            }
        }
        if let Some(pushed) = body.get("push_body").and_then(|value| value.as_str()) {
            let base = body.get("push_body_base").and_then(|value| value.as_str());
            if can_edit && base == Some(page.body.as_str()) {
                new_body = Some(pushed.to_string());
            } else {
                conflict_body = true;
            }
        }
        if let Some(title) = new_title {
            let page = self.pages.get_mut(page_id).unwrap();
            if page.title != title {
                page.title = title;
                changed = true;
            }
        }
        if let Some(body_text) = new_body {
            let page = self.pages.get_mut(page_id).unwrap();
            if page.body != body_text {
                page.body = body_text;
                changed = true;
            }
        }
        if changed {
            let page = self.pages.get_mut(page_id).unwrap();
            page.rev += 1;
            page.updated_ms += 1000;
        }
        let page = self.pages.get(page_id).unwrap().clone();
        let presence: Vec<JsonValue> = self
            .presence
            .iter()
            .filter(|entry| {
                entry.owner_user_id == owner_user_id
                    && entry.page_id == page_id
                    && !(entry.user_id == user_id
                        && entry.device_id == body["device_id"].as_str().unwrap_or(""))
            })
            .filter_map(|entry| {
                let (_, name, email) = Self::user_by_id(entry.user_id)?;
                Some(json!({
                    "user_id": entry.user_id,
                    "name": name,
                    "email": email,
                    "device_id": entry.device_id,
                    "field": entry.field,
                    "typing": entry.typing,
                    "cursor": entry.cursor,
                    "selection_end": entry.selection_end,
                }))
            })
            .collect();
        (
            200,
            json!({
                "available": true,
                "page": {
                    "page_id": page_id,
                    "owner_user_id": owner_user_id,
                    "title": page.title,
                    "body": page.body,
                    "rev": page.rev,
                    "updated_ms": page.updated_ms,
                    "can_delete": can_delete,
                    "can_edit": can_edit,
                    "permission": permission,
                },
                "presence": presence,
                "conflict_title": conflict_title,
                "conflict_body": conflict_body,
            }),
        )
    }

    fn handle(&mut self, request: &MockRequest) -> (u16, JsonValue) {
        let (path, raw_query) = request
            .path
            .split_once('?')
            .unwrap_or((request.path.as_str(), ""));
        let token = request
            .auth
            .as_deref()
            .and_then(|value| value.strip_prefix("Bearer "));
        let Some((user_id, user_name, user_email)) = token.and_then(Self::token_user) else {
            return (401, json!({"message": "Unauthenticated."}));
        };
        match (request.method.as_str(), path) {
            ("GET", "/api/shared") => (200, self.workspace_json(user_id, user_email)),
            ("GET", "/api/users/search") => {
                let query = raw_query
                    .split('&')
                    .find_map(|pair| pair.strip_prefix("q="))
                    .map(percent_decode)
                    .unwrap_or_default();
                let users = self.search_users(user_id, &query);
                (200, json!({"users": users}))
            }
            ("POST", "/api/shares") => {
                let kind = request.body["kind"].as_str().unwrap_or("");
                let resource_id = request.body["resource_id"].as_str().unwrap_or("");
                let email = request.body["email"].as_str().unwrap_or("");
                let raw_permission = request.body["permission"].as_str().unwrap_or("edit");
                if !matches!(raw_permission, "read" | "edit" | "delete") {
                    return (
                        422,
                        json!({"message": "Choose view only, edit, or edit and delete."}),
                    );
                }
                self.create_share(
                    user_id,
                    user_email,
                    kind,
                    resource_id,
                    email,
                    Self::normalized_permission(raw_permission),
                )
            }
            ("PATCH", path) if path.starts_with("/api/shares/") => {
                let id = path.trim_start_matches("/api/shares/").parse::<i64>().ok();
                let raw_permission = request.body["permission"].as_str().unwrap_or("");
                if !matches!(raw_permission, "read" | "edit" | "delete") {
                    return (
                        422,
                        json!({"message": "Choose view only, edit, or edit and delete."}),
                    );
                }
                let permission = Self::normalized_permission(raw_permission);
                if let Some(index) = id.and_then(|id| {
                    self.shares
                        .iter()
                        .position(|share| share.id == id && share.owner_user_id == user_id)
                }) {
                    self.shares[index].permission = permission.to_string();
                    let share = self.shares[index].clone();
                    (200, Self::share_json(&share))
                } else {
                    (404, json!({"message": "Share not found."}))
                }
            }
            ("GET", path) if path.starts_with("/api/shares/") => {
                let rest = path.trim_start_matches("/api/shares/");
                let (kind, resource_id) = rest.split_once('/').unwrap_or(("", ""));
                let shares: Vec<JsonValue> = self
                    .shares
                    .iter()
                    .filter(|share| {
                        share.owner_user_id == user_id
                            && share.kind == kind
                            && share.resource_id == resource_id
                    })
                    .map(Self::share_json)
                    .collect();
                (200, json!({"shares": shares}))
            }
            ("DELETE", path) if path.starts_with("/api/shares/") => {
                let id = path.trim_start_matches("/api/shares/").parse::<i64>().ok();
                if let Some(index) = id.and_then(|id| {
                    self.shares
                        .iter()
                        .position(|share| share.id == id && share.owner_user_id == user_id)
                }) {
                    self.shares.remove(index);
                    (204, JsonValue::Null)
                } else {
                    (404, json!({"message": "Share not found."}))
                }
            }
            ("POST", path) if path.starts_with("/api/invitations/") => {
                let rest = path.trim_start_matches("/api/invitations/");
                let Some((id_text, action)) = rest.split_once('/') else {
                    return (404, json!({"message": "Not found"}));
                };
                let Ok(id) = id_text.parse::<i64>() else {
                    return (404, json!({"message": "Not found"}));
                };
                match action {
                    "accept" => {
                        let Some(index) = self.shares.iter().position(|share| {
                            share.id == id
                                && share.owner_user_id != user_id
                                && share.email == user_email
                                && share.status == "pending"
                        }) else {
                            return (
                                404,
                                json!({"message": "This invitation is no longer available."}),
                            );
                        };
                        self.shares[index].status = "accepted".into();
                        self.shares[index].linked = true;
                        (200, Self::share_json(&self.shares[index]))
                    }
                    "decline" => {
                        if let Some(index) = self.shares.iter().position(|share| {
                            share.id == id
                                && share.owner_user_id != user_id
                                && share.email == user_email
                                && share.status == "pending"
                        }) {
                            self.shares.remove(index);
                            (204, JsonValue::Null)
                        } else {
                            (
                                404,
                                json!({"message": "This invitation is no longer available."}),
                            )
                        }
                    }
                    _ => (404, json!({"message": "Not found"})),
                }
            }
            ("POST", "/api/sync") => {
                let cursor = request.body["cursor"].as_i64().unwrap_or(0);
                let client_time_ms = request.body["client_time_ms"]
                    .as_i64()
                    .unwrap_or(1_766_000_000_000);
                (
                    200,
                    json!({
                        "cursor": cursor,
                        "has_more": false,
                        "accepted": [],
                        "conflicts": [],
                        "changes": [],
                        "server_time_ms": client_time_ms,
                    }),
                )
            }
            ("DELETE", path) if path.starts_with("/api/collab/pages/") => {
                let page_id = path.trim_start_matches("/api/collab/pages/");
                let owner_user_id = raw_query
                    .split('&')
                    .find_map(|pair| pair.strip_prefix("owner_user_id="))
                    .and_then(|value| value.parse::<i64>().ok())
                    .unwrap_or(user_id);
                let Some(page) = self.pages.get(page_id).cloned() else {
                    return (404, json!({"message": "This page isn't available."}));
                };
                if page.owner_user_id != owner_user_id || page.deleted {
                    return (404, json!({"message": "This page isn't available."}));
                }
                let allowed = self
                    .effective_permission(user_id, user_email, page_id, &page)
                    .is_some_and(|permission| permission == "delete");
                if !allowed {
                    return (
                        403,
                        json!({"message": "You don't have permission to delete this page."}),
                    );
                }
                if let Some(page) = self.pages.get_mut(page_id) {
                    page.deleted = true;
                    page.rev += 1;
                    page.updated_ms += 1000;
                }
                self.shares.retain(|share| {
                    !(share.owner_user_id == owner_user_id
                        && share.kind == "page"
                        && share.resource_id == page_id)
                });
                self.presence.retain(|entry| {
                    !(entry.owner_user_id == owner_user_id && entry.page_id == page_id)
                });
                (204, JsonValue::Null)
            }
            ("POST", path) if path.starts_with("/api/collab/pages/") => {
                let page_id = path.trim_start_matches("/api/collab/pages/");
                self.collab_poll(user_id, user_name, user_email, page_id, &request.body)
            }
            _ => (404, json!({"message": "Not found"})),
        }
    }
}

fn percent_decode(input: &str) -> String {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2]))
        {
            out.push(high * 16 + low);
            index += 3;
        } else if bytes[index] == b'+' {
            out.push(b' ');
            index += 1;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Clone)]
struct MockRequest {
    method: String,
    path: String,
    body: JsonValue,
    auth: Option<String>,
}

struct MockServer {
    base: String,
    backend: Arc<Mutex<Backend>>,
    stop: Arc<AtomicBool>,
}

impl MockServer {
    fn start() -> Self {
        let backend = Arc::new(Mutex::new(Backend::new()));
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock backend");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        {
            let stop = stop.clone();
            let backend = backend.clone();
            let base_thread = base.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(mut stream) = stream else {
                        continue;
                    };
                    let base_thread = base_thread.clone();
                    let backend = backend.clone();
                    std::thread::spawn(move || {
                        handle_client(&mut stream, &base_thread, &backend);
                    });
                }
            });
        }
        Self {
            base,
            backend,
            stop,
        }
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
    }
}

fn find_header_end(data: &[u8]) -> Option<usize> {
    data.windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| index + 4)
}

fn handle_client(stream: &mut TcpStream, _base: &str, backend: &Arc<Mutex<Backend>>) {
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
    let (status, body) = {
        let mut backend = backend.lock().unwrap();
        backend.requests.push((
            request.method.clone(),
            request.path.clone(),
            request.body.clone(),
            request.auth.clone(),
        ));
        backend.handle(&request)
    };
    let reason = match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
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

// ----- states ------------------------------------------------------------------------------

struct Fixture {
    group_id: u64,
    note_one: u64,
    note_standalone: u64,
}

fn fixture_store(s: &mut State) -> Fixture {
    let now = s.now_ms();
    let mut store = Store::empty();
    let group_id = store.add_page_group(now, "Team Plan");
    let note_one = store.add_note(now, "Roadmap", "First draft");
    store.move_note_to_group(note_one, Some(group_id));
    let note_two = store.add_note(now, "Launch notes", "Second page");
    store.move_note_to_group(note_two, Some(group_id));
    let note_standalone = store.add_note(now, "Private page", "Only the owner");
    s.store = store;
    s.note_drafts = s
        .store
        .notes
        .iter()
        .map(|note| (note.id, NoteDraft::from_note(note)))
        .collect();
    s.selected_note = Some(note_one);
    s.section = Section::Notes;
    s.note_preview = true;
    let ws = &mut s.sync.data.workspace;
    ws.mappings
        .insert(format!("page_group:{GROUP_ID}"), group_id);
    ws.mappings.insert(format!("note:{NOTE_ONE}"), note_one);
    ws.mappings.insert(format!("note:{NOTE_TWO}"), note_two);
    ws.mappings
        .insert(format!("note:{NOTE_STANDALONE}"), note_standalone);
    Fixture {
        group_id,
        note_one,
        note_standalone,
    }
}

fn signed_in_state(base: &str, token: &str, user_id: i64, name: &str, email: &str) -> State {
    let mut s = State::demo();
    s.sync.backend_override = Some(base.to_string());
    s.sync.data.server_url = base.to_string();
    s.sync.data.device_id = if user_id == 1 {
        "owner-device".into()
    } else {
        "recipient-device".into()
    };
    s.sync.data.session = Some(Session {
        token: token.into(),
        expires_at: "2027-03-26T00:00:00Z".into(),
        user: AccountProfile {
            id: user_id,
            name: name.into(),
            email: email.into(),
            avatar_url: None,
        },
    });
    s.sync.data.workspace.owner = Some(sync::workspace_owner(base, user_id));
    s.sync.data.workspace.initialized = true;
    s
}

#[test]
fn directory_search_invitations_accept_decline_and_revoke() {
    let server = MockServer::start();
    let base = server.base.clone();

    let mut owner_state =
        signed_in_state(&base, "owner-token", 1, "Olivia Owner", "owner@example.com");
    let fixture = fixture_store(&mut owner_state);
    let mut owner = start(owner_state);
    wait_until(&mut owner, "owner initial workspace", |s| {
        s.shared.workspace_loaded
    });
    owner.frame(DT);

    // Open the group Share dialog.
    owner.click(&format!("group-share-{}", fixture.group_id));
    owner.frame(DT);
    wait_until(&mut owner, "group share list loaded", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.loaded && dialog.title == "Team Plan")
    });
    owner.frame(DT);
    let tree = owner.accessibility_json();
    assert!(contains_text(&tree, "Share group"));
    assert!(contains_text(&tree, "including pages added later"));
    assert!(contains_text(
        &tree,
        "Only people you give delete access can delete its pages"
    ));
    assert!(by_key(&tree, "share-empty").is_some());

    // Search by name: two Riley matches appear, and picking one fills the recipient chip.
    owner.click("share-email");
    owner.frame(DT);
    type_text(&mut owner, "riley");
    wait_until(&mut owner, "name suggestions", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.suggestions.len() == 2)
    });
    owner.frame(DT);
    let tree = owner.accessibility_json();
    assert!(by_key(&tree, "share-suggestion-2").is_some());
    assert!(by_key(&tree, "share-suggestion-5").is_some());
    assert!(contains_text(&tree, "Riley Reader"));
    assert!(contains_text(&tree, "Riley Chen"));
    owner.click("share-suggestion-2");
    owner.frame(DT);
    assert_eq!(
        owner.state.shared.dialog.as_ref().unwrap().query.text,
        "recipient@example.com"
    );
    assert!(by_key(&owner.accessibility_json(), "share-selected").is_some());
    owner.click("share-submit");
    wait_until(&mut owner, "group invitation pending", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| !dialog.submitting && dialog.shares.len() == 1)
    });
    owner.frame(DT);
    {
        let dialog = owner.state.shared.dialog.as_ref().unwrap();
        assert!(dialog.shares[0].pending());
        assert_eq!(dialog.shares[0].email, "recipient@example.com");
        assert_eq!(
            dialog.notice.as_deref(),
            Some("Invitation sent to Riley Reader")
        );
    }
    let tree = owner.accessibility_json();
    assert!(contains_text(&tree, "Invitation pending"));
    assert!(
        owner.state.shared.workspace.by_me.groups.is_empty(),
        "a pending invitation must not grant or count as shared access yet"
    );
    assert!(!owner.state.group_is_shared(fixture.group_id));

    // An email with no Sol account is rejected with the backend's friendly message.
    owner.click("share-email");
    owner.frame(DT);
    type_text(&mut owner, "nobody@example.com");
    owner.key(KeyEvent::from(Key::Enter));
    owner.frame(DT);
    wait_until(&mut owner, "unknown account error", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog
                .error
                .as_deref()
                .is_some_and(|error| error.contains("No Sol account matches"))
        })
    });
    owner.frame(DT);
    assert!(contains_text(
        &owner.accessibility_json(),
        "No Sol account matches that person."
    ));

    // Invite Sam Stranger, then cancel that pending invitation from the owner dialog.
    owner.click("share-email");
    owner.frame(DT);
    owner.key(KeyEvent::from(Key::End));
    owner.frame(DT);
    for _ in 0.."nobody@example.com".len() {
        owner.key(KeyEvent::from(Key::Backspace));
        owner.frame(DT);
    }
    type_text(&mut owner, "sam");
    wait_until(&mut owner, "sam suggestion", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.suggestions.iter().any(|user| user.id == 3))
    });
    owner.frame(DT);
    owner.click("share-suggestion-3");
    owner.frame(DT);
    owner.click("share-submit");
    wait_until(&mut owner, "sam invitation pending", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| !dialog.submitting && dialog.shares.len() == 2)
    });
    owner.frame(DT);
    let sam_share = owner
        .state
        .shared
        .dialog
        .as_ref()
        .unwrap()
        .shares
        .iter()
        .find(|share| share.email == "stranger@example.com")
        .unwrap()
        .id;
    owner.click(&format!("share-remove-{sam_share}"));
    wait_until(&mut owner, "sam invitation cancelled", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.removing.is_none() && dialog.shares.len() == 1)
    });
    owner.frame(DT);
    assert_eq!(
        owner
            .state
            .shared
            .dialog
            .as_ref()
            .unwrap()
            .notice
            .as_deref(),
        Some("Invitation cancelled")
    );
    owner.click("share-done");
    owner.frame(DT);

    // Share the standalone page by searching for the recipient's email.
    owner.click(&format!("page-{}", fixture.note_standalone));
    owner.frame(DT);
    owner.click("note-share");
    owner.frame(DT);
    wait_until(&mut owner, "page share dialog", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.loaded && dialog.title == "Private page")
    });
    owner.frame(DT);
    let tree = owner.accessibility_json();
    assert!(contains_text(&tree, "Share page"));
    assert!(contains_text(
        &tree,
        "Only people you give delete access can delete it"
    ));
    owner.click("share-email");
    owner.frame(DT);
    type_text(&mut owner, "recipient");
    wait_until(&mut owner, "email suggestion", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.suggestions.len() == 1 && dialog.suggestions[0].id == 2)
    });
    owner.frame(DT);
    owner.click("share-suggestion-2");
    owner.frame(DT);
    owner.click("share-submit");
    wait_until(&mut owner, "page invitation pending", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| !dialog.submitting && dialog.shares.len() == 1)
    });
    owner.frame(DT);
    assert!(owner.state.shared.dialog.as_ref().unwrap().shares[0].pending());
    owner.click("share-done");
    owner.frame(DT);

    // Recipient signs in: nothing is accessible yet, and both invitations wait in the sidebar.
    let mut recipient_state = signed_in_state(
        &base,
        "recipient-token",
        2,
        "Riley Reader",
        "recipient@example.com",
    );
    let _ = fixture_store(&mut recipient_state);
    let mut recipient = start(recipient_state);
    wait_until(&mut recipient, "recipient invitations", |s| {
        s.shared.workspace_loaded && s.shared.workspace.invitations.len() == 2
    });
    recipient.frame(DT);
    assert!(recipient.state.shared.workspace.with_me.pages.is_empty());
    assert!(recipient.state.shared.workspace.with_me.groups.is_empty());
    let tree = recipient.accessibility_json();
    assert!(contains_text(&tree, "INVITATIONS"));
    assert!(by_key(&tree, "invitations").is_some());
    let group_inv = recipient
        .state
        .shared
        .workspace
        .invitations
        .iter()
        .find(|invitation| invitation.kind == "group")
        .unwrap()
        .id;
    let page_inv = recipient
        .state
        .shared
        .workspace
        .invitations
        .iter()
        .find(|invitation| invitation.kind == "page")
        .unwrap()
        .id;
    assert!(by_key(&tree, &format!("invitation-{group_inv}")).is_some());
    assert!(by_key(&tree, &format!("invitation-{page_inv}")).is_some());
    assert!(by_key(&tree, &format!("invitation-accept-{group_inv}")).is_some());
    assert!(by_key(&tree, &format!("invitation-decline-{page_inv}")).is_some());
    assert!(contains_text(&tree, "Group · 2 pages"));
    assert!(contains_text(&tree, "Olivia Owner · Page"));

    // Declining removes the invitation without granting access.
    recipient.click(&format!("invitation-decline-{page_inv}"));
    wait_until(&mut recipient, "page invitation declined", |s| {
        s.shared.workspace_loaded
            && s.shared.workspace.invitations.len() == 1
            && s.shared.invitation_pending.is_none()
    });
    recipient.frame(DT);
    assert!(recipient.state.shared.workspace.with_me.pages.is_empty());
    assert!(contains_text(
        &recipient.accessibility_json(),
        "Invitation declined"
    ));

    // Accepting the group invitation starts access and brings in every page in the group.
    recipient.click(&format!("invitation-accept-{group_inv}"));
    wait_until(&mut recipient, "group invitation accepted", |s| {
        s.shared.workspace_loaded
            && s.shared.workspace.invitations.is_empty()
            && s.shared.workspace.with_me.groups.len() == 1
            && s.shared.workspace.with_me.pages.len() == 2
            && s.shared.invitation_pending.is_none()
    });
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(contains_text(&tree, "Invitation accepted"));
    assert!(contains_text(&tree, "SHARED WITH ME"));
    assert!(contains_text(&tree, "Shared by Olivia Owner"));
    assert!(by_key(&tree, &format!("shared-page-1-{NOTE_ONE}")).is_some());
    assert!(by_key(&tree, &format!("shared-page-1-{NOTE_TWO}")).is_some());
    assert!(by_key(&tree, &format!("shared-page-1-{NOTE_STANDALONE}")).is_none());

    // The owner's dialog refreshes to show the accepted status and revoke action.
    wait_until(&mut owner, "owner sees accepted group", |s| {
        s.group_is_shared(fixture.group_id)
    });
    owner.click(&format!("group-share-{}", fixture.group_id));
    owner.frame(DT);
    wait_until(&mut owner, "owner accepted list", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.loaded && dialog.shares.len() == 1 && !dialog.shares[0].pending()
        })
    });
    owner.frame(DT);
    let tree = owner.accessibility_json();
    assert!(contains_text(&tree, "Has access"));
    assert!(!contains_text(&tree, "Invitation pending"));
    owner.click("share-done");
    owner.frame(DT);

    // Re-inviting the page after a decline works and can be accepted separately.
    owner.click(&format!("page-{}", fixture.note_standalone));
    owner.frame(DT);
    owner.click("note-share");
    owner.frame(DT);
    wait_until(&mut owner, "page dialog reopened", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.loaded && dialog.shares.is_empty() && dialog.title == "Private page"
        })
    });
    owner.click("share-email");
    owner.frame(DT);
    type_text(&mut owner, "recipient");
    wait_until(&mut owner, "recipient suggestion again", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.suggestions.len() == 1 && dialog.suggestions[0].id == 2)
    });
    owner.frame(DT);
    owner.click("share-suggestion-2");
    owner.frame(DT);
    owner.click("share-submit");
    wait_until(&mut owner, "page invitation resent", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| !dialog.submitting && dialog.shares.len() == 1)
    });
    owner.frame(DT);
    owner.click("share-done");
    owner.frame(DT);

    wait_until(&mut recipient, "recipient page invitation again", |s| {
        s.shared.workspace.invitations.len() == 1
            && s.shared.workspace.invitations[0].kind == "page"
    });
    recipient.frame(DT);
    let page_inv = recipient.state.shared.workspace.invitations[0].id;
    recipient.click(&format!("invitation-accept-{page_inv}"));
    wait_until(&mut recipient, "page invitation accepted", |s| {
        s.shared.workspace.invitations.is_empty()
            && s.shared.workspace.with_me.pages.len() == 3
            && s.shared.invitation_pending.is_none()
    });
    recipient.frame(DT);
    assert!(
        by_key(
            &recipient.accessibility_json(),
            &format!("shared-page-1-{NOTE_STANDALONE}")
        )
        .is_some()
    );

    // Open the standalone shared page; the recipient still cannot delete it.
    recipient.click(&format!("shared-page-1-{NOTE_STANDALONE}"));
    wait_until(&mut recipient, "standalone shared page open", |s| {
        s.selected_shared
            .as_ref()
            .is_some_and(|key| key.page_id == NOTE_STANDALONE)
            && s.shared_collab_for_selected()
                .is_some_and(|session| session.status == CollabStatus::Live)
    });
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(by_key(&tree, "note-delete").is_none());
    assert!(contains_text(
        &tree,
        "Only Olivia Owner can delete this page"
    ));
    assert!(contains_text(&tree, "Only the owner"));

    // Revoking an accepted group share removes group pages but keeps the explicitly shared page.
    owner.click(&format!("group-share-{}", fixture.group_id));
    owner.frame(DT);
    wait_until(&mut owner, "group dialog before revoke", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.loaded && dialog.shares.len() == 1)
    });
    owner.frame(DT);
    let group_share = owner.state.shared.dialog.as_ref().unwrap().shares[0].id;
    owner.click(&format!("share-remove-{group_share}"));
    wait_until(&mut owner, "group share revoked", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.removing.is_none() && dialog.shares.is_empty())
    });
    owner.frame(DT);
    assert_eq!(
        owner
            .state
            .shared
            .dialog
            .as_ref()
            .unwrap()
            .notice
            .as_deref(),
        Some("Access revoked")
    );
    assert!(!owner.state.group_is_shared(fixture.group_id));
    owner.click("share-done");
    owner.frame(DT);
    wait_until(&mut recipient, "recipient loses group access only", |s| {
        s.shared.workspace.with_me.groups.is_empty()
            && s.shared.workspace.with_me.pages.len() == 1
            && s.shared.workspace.with_me.pages[0].page_id == NOTE_STANDALONE
    });
    recipient.frame(DT);
    assert!(
        by_key(
            &recipient.accessibility_json(),
            &format!("shared-page-1-{NOTE_ONE}")
        )
        .is_none()
    );

    // Revoking the accepted page share leaves the recipient back on their own notes.
    owner.click(&format!("page-{}", fixture.note_standalone));
    owner.frame(DT);
    owner.click("note-share");
    owner.frame(DT);
    wait_until(&mut owner, "page dialog before revoke", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.loaded && dialog.shares.len() == 1)
    });
    owner.frame(DT);
    let page_share = owner.state.shared.dialog.as_ref().unwrap().shares[0].id;
    owner.click(&format!("share-remove-{page_share}"));
    wait_until(&mut owner, "page share revoked", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.removing.is_none() && dialog.shares.is_empty())
    });
    owner.frame(DT);
    owner.click("share-done");
    owner.frame(DT);
    assert!(
        !owner
            .state
            .shared
            .workspace
            .by_me
            .pages
            .contains(&NOTE_STANDALONE.to_string())
    );
    wait_until(&mut recipient, "recipient loses last shared page", |s| {
        s.shared.workspace.with_me.pages.is_empty()
            && s.selected_shared.is_none()
            && s.shared.draft.is_none()
    });
    recipient.frame(DT);
    assert!(
        recipient.state.selected_note.is_some(),
        "recipient should fall back to their own local note"
    );
    assert!(
        owner.state.store.note(fixture.note_standalone).is_some(),
        "the owner keeps their own page"
    );
}

#[test]
fn accepted_group_share_supports_live_editing_presence_and_revocation() {
    let server = MockServer::start();
    let base = server.base.clone();
    server
        .backend
        .lock()
        .unwrap()
        .seed_accepted(1, "group", GROUP_ID, "recipient@example.com");

    let mut owner_state =
        signed_in_state(&base, "owner-token", 1, "Olivia Owner", "owner@example.com");
    let fixture = fixture_store(&mut owner_state);
    let mut owner = start(owner_state);
    let mut recipient_state = signed_in_state(
        &base,
        "recipient-token",
        2,
        "Riley Reader",
        "recipient@example.com",
    );
    let _ = fixture_store(&mut recipient_state);
    let mut recipient = start(recipient_state);

    wait_until(&mut owner, "owner initial workspace", |s| {
        s.shared.workspace_loaded && s.group_is_shared(fixture.group_id)
    });
    wait_until(&mut recipient, "recipient shared pages", |s| {
        s.shared.workspace_loaded && s.shared.workspace.with_me.pages.len() == 2
    });
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(contains_text(&tree, "SHARED WITH ME"));
    assert!(contains_text(&tree, "Team Plan"));
    assert!(contains_text(&tree, "Shared by Olivia Owner"));
    assert!(by_key(&tree, &format!("shared-page-1-{NOTE_ONE}")).is_some());
    assert!(by_key(&tree, &format!("shared-page-1-{NOTE_TWO}")).is_some());
    assert!(by_key(&tree, &format!("shared-page-1-{NOTE_STANDALONE}")).is_none());

    // Opening a shared page starts live presence polling.
    recipient.click(&format!("shared-page-1-{NOTE_ONE}"));
    wait_until(&mut recipient, "recipient live session", |s| {
        s.selected_shared.is_some()
            && s.shared_collab_for_selected()
                .is_some_and(|session| session.status == CollabStatus::Live)
    });
    recipient.frame(DT);
    assert_eq!(recipient.state.selected_note, None);
    let tree = recipient.accessibility_json();
    assert!(by_key(&tree, "note-title").is_some());
    assert!(
        by_key(&tree, "note-delete").is_none(),
        "recipient cannot delete the shared page"
    );
    assert!(contains_text(
        &tree,
        "Only Olivia Owner can delete this page"
    ));
    assert!(contains_text(&tree, "Shared by Olivia Owner"));
    assert!(
        by_key(&tree, "collab-strip").is_none(),
        "the old verbose strip is gone"
    );
    assert!(by_key(&tree, "presence-cluster").is_some());
    assert!(contains_text(&tree, "Live"));
    recipient.click("presence-cluster");
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(by_key(&tree, "people-popover").is_some());
    assert!(contains_text(&tree, "Who's here"));
    assert!(contains_text(&tree, "Olivia Owner"));
    assert!(contains_text(&tree, "Viewing"));
    recipient.click("people-backdrop");
    recipient.frame(DT);
    assert!(by_key(&recipient.accessibility_json(), "people-popover").is_none());

    // Owner's own open page also runs a live session and shows the recipient viewing.
    owner.click(&format!("page-{}", fixture.note_one));
    wait_until(&mut owner, "owner live session", |s| {
        s.shared_collab_for_note(fixture.note_one)
            .is_some_and(|session| session.status == CollabStatus::Live)
    });
    wait_until(&mut owner, "owner sees recipient viewing", |s| {
        s.shared_collab_for_note(fixture.note_one)
            .is_some_and(|session| {
                session
                    .presence
                    .iter()
                    .any(|presence| presence.name == "Riley Reader")
            })
    });
    owner.frame(DT);
    let tree = owner.accessibility_json();
    assert!(by_key(&tree, "presence-cluster").is_some());
    assert!(by_key(&tree, "collab-strip").is_none());
    assert!(by_key(&tree, "note-delete").is_some());
    owner.click("presence-cluster");
    owner.frame(DT);
    let tree = owner.accessibility_json();
    assert!(by_key(&tree, "people-popover").is_some());
    assert!(contains_text(&tree, "Riley Reader"));
    assert!(contains_text(&tree, "Viewing"));
    owner.click("people-backdrop");
    owner.frame(DT);

    // Owner edits the body; the recipient sees typing presence and the live text.
    owner.click("mode-write");
    owner.frame(DT);
    owner
        .state
        .note_drafts
        .get_mut(&fixture.note_one)
        .unwrap()
        .body
        .replace_text("First draft + owner edit");
    owner.update(|s, tx| {
        tx.focus("note-body", false);
        if let Some(draft) = s.note_drafts.get_mut(&fixture.note_one) {
            draft.body.focus = draft.body.text.len().saturating_sub(" owner edit".len());
            draft.body.anchor = draft.body.focus;
        }
        tx.instant();
    });
    owner.frame(DT);
    wait_both(
        &mut owner,
        &mut recipient,
        "recipient sees owner typing presence",
        |_, recipient| {
            recipient
                .shared_collab_for_selected()
                .is_some_and(|session| {
                    session
                        .presence
                        .iter()
                        .any(|presence| presence.name == "Olivia Owner" && presence.typing)
                })
                && recipient
                    .shared
                    .draft
                    .as_ref()
                    .is_some_and(|draft| draft.body.text == "First draft + owner edit")
        },
    );
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(
        by_key(&tree, "preview-cursor-1-owner-device").is_some(),
        "owner should have an inline cursor flag on the edited block"
    );
    assert!(contains_text(&tree, "Olivia Owner"));
    assert!(contains_text(&tree, "First draft + owner edit"));
    recipient.click("presence-cluster");
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(contains_text(
        &tree,
        "Typing in the body — “First draft + owner edit”"
    ));
    recipient.click("people-backdrop");
    recipient.frame(DT);

    // Recipient switches to Edit and adds a line; the owner receives it live.
    recipient.click("mode-write");
    recipient.frame(DT);
    recipient.click("note-body");
    recipient.frame(DT);
    recipient.update(|s, tx| {
        if let Some(draft) = s.shared.draft.as_mut() {
            draft
                .body
                .replace_text("First draft + owner edit\nRiley added a line");
            draft.body.focus = draft.body.text.len();
            draft.body.anchor = draft.body.focus;
        }
        tx.focus("note-body", false);
        tx.instant();
    });
    recipient.frame(DT);
    wait_both(
        &mut owner,
        &mut recipient,
        "owner receives recipient edit",
        |owner, _| {
            owner
                .note_drafts
                .get(&fixture.note_one)
                .is_some_and(|draft| draft.body.text.contains("Riley added a line"))
        },
    );
    assert!(
        owner
            .state
            .store
            .note(fixture.note_one)
            .unwrap()
            .body
            .contains("Riley added a line"),
        "remote edit should update the owner's local store"
    );
    wait_both(
        &mut owner,
        &mut recipient,
        "owner sees recipient presence",
        |owner, _| {
            owner
                .shared_collab_for_note(fixture.note_one)
                .is_some_and(|session| {
                    session.presence.iter().any(|presence| {
                        presence.name == "Riley Reader"
                            && (presence.typing || presence.field.as_deref() == Some("body"))
                    })
                })
        },
    );
    owner.frame(DT);
    let tree = owner.accessibility_json();
    assert!(contains_text(&tree, "Riley Reader"));
    assert!(
        by_key(&tree, "field-flags-body").is_some(),
        "edit mode should show who is in the body field"
    );
    assert_eq!(
        server
            .backend
            .lock()
            .unwrap()
            .pages
            .get(NOTE_ONE)
            .unwrap()
            .body,
        "First draft + owner edit\nRiley added a line"
    );

    // The owner dialog lists the accepted person; revoking ends the live session cleanly.
    owner.click(&format!("group-share-{}", fixture.group_id));
    owner.frame(DT);
    wait_until(&mut owner, "reopened share list", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.loaded && dialog.shares.len() == 1 && !dialog.shares[0].pending()
        })
    });
    owner.frame(DT);
    let tree = owner.accessibility_json();
    assert!(contains_text(&tree, "Has access"));
    let share_id = owner.state.shared.dialog.as_ref().unwrap().shares[0].id;
    owner.click(&format!("share-remove-{share_id}"));
    owner.frame(DT);
    wait_until(&mut owner, "recipient access removed", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.removing.is_none() && dialog.shares.is_empty())
    });
    wait_both(
        &mut owner,
        &mut recipient,
        "recipient access revoked while open",
        |_, recipient| {
            recipient.selected_shared.is_none()
                && recipient.shared.draft.is_none()
                && recipient.shared.workspace.with_me.pages.is_empty()
                && recipient.shared.workspace.with_me.groups.is_empty()
        },
    );
    assert!(recipient.state.selected_note.is_some());
    owner.click("share-done");
    owner.frame(DT);
    assert!(!owner.state.group_is_shared(fixture.group_id));
    assert!(owner.state.store.note(fixture.note_one).is_some());
}

#[test]
fn share_permissions_view_only_edit_delete_flow() {
    let server = MockServer::start();
    let base = server.base.clone();

    let mut owner_state =
        signed_in_state(&base, "owner-token", 1, "Olivia Owner", "owner@example.com");
    let fixture = fixture_store(&mut owner_state);
    let mut owner = start(owner_state);
    wait_until(&mut owner, "owner initial workspace", |s| {
        s.shared.workspace_loaded
    });
    owner.frame(DT);

    // Open the group Share dialog: default permission is Can edit (delete is off).
    owner.click(&format!("group-share-{}", fixture.group_id));
    owner.frame(DT);
    wait_until(&mut owner, "group share dialog loaded", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.loaded && dialog.title == "Team Plan")
    });
    owner.frame(DT);
    let tree = owner.accessibility_json();
    assert!(by_key(&tree, "share-permission-picker").is_some());
    assert_eq!(
        owner.state.shared.dialog.as_ref().unwrap().permission,
        "edit"
    );
    assert!(by_key(&tree, "share-perm-read").is_some());
    assert!(by_key(&tree, "share-perm-edit").is_some());
    assert!(by_key(&tree, "share-perm-delete").is_some());

    // Choose View only, search the recipient, and send the invite.
    owner.click("share-perm-read");
    owner.frame(DT);
    assert_eq!(
        owner.state.shared.dialog.as_ref().unwrap().permission,
        "read"
    );
    owner.click("share-email");
    owner.frame(DT);
    type_text(&mut owner, "riley");
    wait_until(&mut owner, "riley suggestions", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.suggestions.len() == 2)
    });
    owner.frame(DT);
    owner.click("share-suggestion-2");
    owner.frame(DT);
    owner.click("share-submit");
    wait_until(&mut owner, "read-only invitation sent", |s| {
        s.shared
            .dialog
            .as_ref()
            .is_some_and(|dialog| !dialog.submitting && dialog.shares.len() == 1)
    });
    owner.frame(DT);
    {
        let dialog = owner.state.shared.dialog.as_ref().unwrap();
        assert_eq!(dialog.shares[0].permission, "read");
        assert!(dialog.shares[0].pending());
    }
    let tree = owner.accessibility_json();
    assert!(by_key(&tree, "share-permission-1").is_some());
    assert!(contains_text(&tree, "View only"));

    // Clicking the row permission pill cycles: read -> edit -> delete -> read.
    owner.click("share-permission-1");
    wait_until(&mut owner, "permission edit", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.permission_pending.is_none()
                && dialog
                    .shares
                    .first()
                    .is_some_and(|share| share.permission == "edit")
        })
    });
    owner.click("share-permission-1");
    wait_until(&mut owner, "permission delete", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.permission_pending.is_none()
                && dialog
                    .shares
                    .first()
                    .is_some_and(|share| share.permission == "delete")
        })
    });
    owner.click("share-permission-1");
    wait_until(&mut owner, "permission read again", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.permission_pending.is_none()
                && dialog
                    .shares
                    .first()
                    .is_some_and(|share| share.permission == "read")
        })
    });
    owner.frame(DT);
    owner.click("share-done");
    owner.frame(DT);

    // Recipient sees the pending invitation with its View only permission and accepts it.
    let mut recipient_state = signed_in_state(
        &base,
        "recipient-token",
        2,
        "Riley Reader",
        "recipient@example.com",
    );
    let _ = fixture_store(&mut recipient_state);
    let mut recipient = start(recipient_state);
    wait_until(&mut recipient, "recipient invitation", |s| {
        s.shared.workspace_loaded
            && s.shared.workspace.invitations.len() == 1
            && s.shared.workspace.invitations[0].permission == "read"
    });
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(contains_text(&tree, "View only"));
    let invitation_id = recipient.state.shared.workspace.invitations[0].id;
    recipient.click(&format!("invitation-accept-{invitation_id}"));
    wait_until(&mut recipient, "recipient accepted read-only group", |s| {
        s.shared.workspace.invitations.is_empty()
            && s.shared.workspace.with_me.groups.len() == 1
            && s.shared.workspace.with_me.pages.len() == 2
            && s.shared
                .workspace
                .with_me
                .pages
                .iter()
                .all(|page| page.permission == "read")
    });
    recipient.frame(DT);

    // Open the shared page: view-only shows preview only, no edit fields or delete control.
    recipient.click(&format!("shared-page-1-{NOTE_ONE}"));
    wait_until(&mut recipient, "recipient live read-only session", |s| {
        s.selected_shared.is_some()
            && s.shared_collab_for_selected()
                .is_some_and(|session| session.status == CollabStatus::Live)
    });
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(by_key(&tree, "shared-view-only").is_some());
    assert!(by_key(&tree, "note-body").is_none());
    assert!(by_key(&tree, "mode-write").is_none());
    assert!(by_key(&tree, "note-delete").is_none());
    assert!(contains_text(&tree, "View only"));
    assert!(contains_text(
        &tree,
        "Only Olivia Owner can edit or delete this page"
    ));

    // Ctrl+Shift+P cannot enter Edit on a view-only page.
    recipient.key(KeyEvent {
        key: Key::Command('p'),
        mods: rune::Mods::CMD | rune::Mods::SHIFT,
    });
    recipient.frame(DT);
    assert!(recipient.state.note_preview);
    assert!(by_key(&recipient.accessibility_json(), "mode-write").is_none());

    // Owner upgrades to Can edit: the live session updates without reopening the page.
    owner.click(&format!("group-share-{}", fixture.group_id));
    owner.frame(DT);
    wait_until(&mut owner, "owner dialog reopened", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.loaded && dialog.shares.len() == 1 && dialog.shares[0].permission == "read"
        })
    });
    owner.frame(DT);
    owner.click("share-permission-1");
    wait_until(&mut owner, "owner upgraded to edit", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.permission_pending.is_none()
                && dialog
                    .shares
                    .first()
                    .is_some_and(|share| share.permission == "edit")
        })
    });
    owner.click("share-done");
    owner.frame(DT);

    wait_until(&mut recipient, "recipient becomes editable", |s| {
        s.shared_page_can_edit()
            && s.shared_collab_for_selected()
                .is_some_and(|session| session.can_edit && !session.can_delete)
    });
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(by_key(&tree, "shared-view-only").is_none());
    assert!(by_key(&tree, "mode-write").is_some());
    assert!(by_key(&tree, "note-delete").is_none());
    assert!(contains_text(&tree, "Can edit"));
    assert!(contains_text(
        &tree,
        "Only Olivia Owner can delete this page"
    ));
    let history_rect_before = recipient
        .presented("note-history")
        .expect("page history button rect")
        .0;
    recipient.click("mode-write");
    recipient.frame(DT);
    recipient.update(|s, tx| {
        if let Some(draft) = s.shared.draft.as_mut() {
            draft.body.replace_text("Edited after upgrade");
            draft.body.focus = draft.body.text.len();
            draft.body.anchor = draft.body.focus;
        }
        tx.focus("note-body", false);
        tx.instant();
    });
    recipient.frame(DT);
    for _ in 0..80 {
        if server
            .backend
            .lock()
            .unwrap()
            .pages
            .get(NOTE_ONE)
            .is_some_and(|page| page.body == "Edited after upgrade")
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
        recipient.frame(DT);
    }
    assert_eq!(
        server
            .backend
            .lock()
            .unwrap()
            .pages
            .get(NOTE_ONE)
            .unwrap()
            .body,
        "Edited after upgrade"
    );

    // Owner upgrades to Can edit & delete: recipient gets a delete control and can delete it.
    owner.click(&format!("group-share-{}", fixture.group_id));
    owner.frame(DT);
    wait_until(&mut owner, "owner dialog edit", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.loaded && dialog.shares.len() == 1 && dialog.shares[0].permission == "edit"
        })
    });
    owner.frame(DT);
    owner.click("share-permission-1");
    wait_until(&mut owner, "owner upgraded to delete", |s| {
        s.shared.dialog.as_ref().is_some_and(|dialog| {
            dialog.permission_pending.is_none()
                && dialog
                    .shares
                    .first()
                    .is_some_and(|share| share.permission == "delete")
        })
    });
    owner.click("share-done");
    owner.frame(DT);

    wait_until(&mut recipient, "recipient becomes deletable", |s| {
        s.shared_page_can_delete()
            && s.shared_collab_for_selected()
                .is_some_and(|session| session.can_edit && session.can_delete)
    });
    recipient.frame(DT);
    let tree = recipient.accessibility_json();
    assert!(by_key(&tree, "note-delete").is_some());
    assert!(contains_text(&tree, "Can edit & delete"));
    assert!(contains_text(&tree, "You can edit or delete this page"));
    let history_rect_after = recipient
        .presented("note-history")
        .expect("page history button rect")
        .0;
    assert_eq!(
        history_rect_after, history_rect_before,
        "adding delete permission must not shift the shared-page header controls"
    );
    recipient.click("note-delete");
    wait_until(&mut recipient, "shared page deleted by recipient", |s| {
        s.selected_shared.is_none()
            && s.shared
                .workspace
                .with_me
                .pages
                .iter()
                .all(|page| page.page_id != NOTE_ONE)
    });
    recipient.frame(DT);
    assert!(recipient.state.selected_note.is_some());
    assert!(contains_text(
        &recipient.accessibility_json(),
        "Page moved to Trash"
    ));
    assert!(
        server
            .backend
            .lock()
            .unwrap()
            .pages
            .get(NOTE_ONE)
            .unwrap()
            .deleted
    );
}
