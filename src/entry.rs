//! App wiring: the Rune `AppSpec`, scenes for headless snapshots, shortcuts and lifecycle hooks.

use chrono::{NaiveDate, Weekday};
use rune::{App, AppSpec, CloseResponse, KeyEvent, TextEdit, Tx};

use crate::app::{
    PendingAuth, Ring, Section, State, SyncPhase, TodoScheduleEditor, TodoScheduleTarget,
    UpdatePhase,
};
use crate::model::{
    Alarm, CalendarColor, CalendarEvent, CalendarRepeat, GroupKind, Priority, Repeat, Store,
    ThemePref, local_datetime_ms, local_midnight_ms,
};
use crate::views;

/// Windows toast protocol activation: a click on an action opens
/// `sol://notification/<id>?rune.action=...`; turn it back into a notification click.
fn on_open_url(s: &mut State, url: &str, _tx: &mut Tx) {
    if s.handle_auth_callback(url) {
        return;
    }
    if let Some(click) = rune_notify::click_from_url(url) {
        s.handle_notification_click(&click);
    }
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.handle_shortcut(ev, tx)
}

fn poll(s: &mut State, clock: f64, tx: &mut Tx) -> bool {
    s.poll(clock, tx)
}

fn flush_on_close(s: &mut State, _tx: &mut Tx) {
    if s.dirty {
        s.save_now();
    }
}

fn on_quit(s: &mut State, _tx: &mut Tx) {
    if s.dirty {
        s.save_now();
    }
    s.install_ready_update_on_quit();
}

/// User-initiated window close: hide into the system tray when available, otherwise close
/// normally (the app then exits).
fn on_close_request(s: &mut State, _tx: &mut Tx) -> CloseResponse {
    s.handle_close_request()
}

/// A second launch (or desktop Activate) reopens the running Sol. Returning false lets Rune's
/// default bring back and focus the hidden window; we just record that it is visible again.
fn on_reopen(s: &mut State, _visible: bool, _tx: &mut Tx) -> bool {
    s.mark_reopened();
    false
}

fn page(s: &mut State, section: Section) {
    s.set_section(section);
    s.settings_open = false;
    s.account_open = false;
    s.alarm_editor = None;
    s.todo_edit = None;
    s.toast = None;
}

// ----- scenes for `--snap` / `--scene` and headless review --------------------------------

fn scene_notes(s: &mut State) {
    page(s, Section::Notes);
    s.selected_note = Some(
        s.store
            .notes_in_sidebar_order()
            .first()
            .map(|n| n.id)
            .unwrap_or(1),
    );
    // Notes open in the formatted Preview by default.
    s.note_preview = true;
}

fn scene_preview(s: &mut State) {
    scene_notes(s);
}

fn scene_notes_edit(s: &mut State) {
    scene_notes(s);
    s.note_preview = false;
}

fn scene_links(s: &mut State) {
    page(s, Section::Notes);
    s.selected_note = Some(1);
    s.note_preview = true;
    if let Some(draft) = s.note_drafts.get_mut(&1) {
        draft.title.replace_text("SignPath apply");
        draft.body.replace_text(
            "# SignPath apply

Apply at **https://signpath.org/apply** as the project maintainer.

- **Repository:** https://github.com/AntlersLabs/sol
- **Docs:** [Code signing notes](https://example.com/docs)

> Links open in your browser. Drag to select text and copy it with Ctrl+C.

1. Read the [SignPath terms](https://signpath.org/terms.html)
2. Keep `signpath/sol-binaries.xml` in sync with SignPath",
        );
    }
    s.toast = None;
}

const MARKDOWN_DEMO: &str = r#"## Notes that stay out of your way

Write **bold**, *italic*, ~~cut~~ and `inline code` beside [links](https://example.com/docs).

> Keep prose calm, scannable and easy to copy.

### Release checklist

- Draft the release notes
  - Link the migration guide
- Share with the team

| Stage | Owner | Ready |
| :--- | :--- | ---: |
| Draft | Maya | 1 |

```rust
fn main() {
    let greeting = "Hello, Sol";
    println!("{greeting}");
    // Ready to ship
}
```

```sql
SELECT id, title FROM pages WHERE pinned ORDER BY updated;
```"#;

fn scene_markdown(s: &mut State) {
    page(s, Section::Notes);
    s.selected_note = Some(1);
    s.note_preview = true;
    if let Some(note) = s.store.note_mut(1) {
        note.title = "Markdown field guide".into();
        note.body = MARKDOWN_DEMO.into();
    }
    if let Some(draft) = s.note_drafts.get_mut(&1) {
        draft.title.replace_text("Markdown field guide");
        draft.body.replace_text(MARKDOWN_DEMO);
    }
    s.toast = None;
}

fn scene_markdown_light(s: &mut State) {
    scene_markdown(s);
    s.store.settings.theme = ThemePref::Light;
}

fn scene_light(s: &mut State) {
    scene_notes(s);
    s.store.settings.theme = ThemePref::Light;
}

fn scene_releases(s: &mut State) {
    page(s, Section::Releases);
}

fn scene_groups(s: &mut State) {
    page(s, Section::Notes);
    s.selected_note = Some(1);
    s.note_preview = true;
    let work = s.store.add_page_group(s.now_ms(), "Work");
    let personal = s.store.add_page_group(s.now_ms(), "Personal");
    s.store.move_note_to_group(2, Some(work));
    s.store.move_note_to_group(3, Some(work));
    s.store.move_note_to_group(4, Some(personal));
    s.store.set_page_group_collapsed(personal, true);
    s.toast = None;
}

fn scene_todo_groups(s: &mut State) {
    page(s, Section::Todos);
    let now = s.now_ms();
    let work = s.store.add_group(GroupKind::Todos, now, "Work");
    let errands = s.store.add_group(GroupKind::Todos, now, "Errands");
    s.store.move_todo_to_group(6, Some(work));
    s.store.move_todo_to_group(7, Some(work));
    s.store.move_todo_to_group(10, Some(errands));
    s.todo_new_group = Some(work);
    s.toast = None;
}

fn scene_alarm_groups(s: &mut State) {
    page(s, Section::Alarms);
    let now = s.now_ms();
    let mornings = s.store.add_group(GroupKind::Alarms, now, "Mornings");
    let evenings = s.store.add_group(GroupKind::Alarms, now, "Evenings");
    s.store.move_alarm_to_group(14, Some(mornings));
    s.store.move_alarm_to_group(13, Some(mornings));
    s.store.move_alarm_to_group(15, Some(evenings));
    s.toast = None;
}

fn scene_todos(s: &mut State) {
    page(s, Section::Todos);
}

fn scene_todos_light(s: &mut State) {
    scene_todos(s);
    s.store.settings.theme = ThemePref::Light;
}

fn scene_alarms(s: &mut State) {
    page(s, Section::Alarms);
}

fn scene_alarms_light(s: &mut State) {
    scene_alarms(s);
    s.store.settings.theme = ThemePref::Light;
}

fn scene_alarm_editor(s: &mut State) {
    page(s, Section::Alarms);
    if let Some(id) = s
        .store
        .alarms
        .iter()
        .find(|a| a.label == "Team standup")
        .map(|a| a.id)
    {
        s.open_edit_alarm(id);
    }
    s.toast = None;
}

fn scene_alarm_monthly(s: &mut State) {
    page(s, Section::Alarms);
    let now = s.now_ms();
    let start =
        NaiveDate::from_ymd_opt(2026, 12, 25).unwrap_or_else(|| crate::app::today_local(now));
    let id = s.store.add_alarm(
        now,
        Alarm {
            id: 0,
            label: "Pay rent".into(),
            hour: 9,
            minute: 0,
            priority: Priority::High,
            repeat: Repeat::NONE,
            once_date: Some(start),
            monthly_day: Some(31),
            enabled: true,
            snooze_until_ms: None,
            created_ms: now,
            group_id: None,
        },
    );
    s.open_edit_alarm(id);
    s.toast = None;
}

fn scene_new_alarm(s: &mut State) {
    page(s, Section::Alarms);
    s.open_new_alarm();
    s.toast = None;
}

fn seed_shared_items(s: &mut State) {
    let now = s.now_ms();
    const OWNER_ID: i64 = 9;
    const TODO_GROUP: &str = "11111111-1111-4111-8111-111111111111";
    const TODO_ONE: &str = "22222222-2222-4222-8222-222222222222";
    const TODO_STANDALONE: &str = "33333333-3333-4333-8333-333333333333";
    const ALARM_GROUP: &str = "44444444-4444-4444-8444-444444444444";
    const ALARM_ONE: &str = "55555555-5555-4555-8555-555555555555";
    const ALARM_STANDALONE: &str = "66666666-6666-4666-8666-666666666666";
    s.shared.workspace_loaded = true;
    s.shared.next_workspace_fetch = Some(9999.0);
    s.shared.workspace.with_me.todo_groups = vec![crate::sync::SharedTodoGroup {
        owner_user_id: OWNER_ID,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@example.com".into(),
        group_id: TODO_GROUP.into(),
        name: "Errands".into(),
        collapsed: false,
        created_ms: now - 86_400_000,
        permission: "edit".into(),
    }];
    s.shared.workspace.with_me.todos = vec![
        crate::sync::SharedTodo {
            owner_user_id: OWNER_ID,
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@example.com".into(),
            todo_id: TODO_ONE.into(),
            group_id: Some(TODO_GROUP.into()),
            shared_via_group: true,
            title: "Buy milk".into(),
            done: false,
            priority: "high".into(),
            created_ms: now - 86_000_000,
            completed_ms: None,
            due_ms: Some(now + 3 * 3_600_000),
            remind_ms: Some(now + 3 * 3_600_000 - 10 * 60_000),
            reminder_offset_min: Some(10),
            repeat: None,
            series_id: None,
            occurrence_due_ms: None,
            order: 0,
            permission: "edit".into(),
        },
        crate::sync::SharedTodo {
            owner_user_id: OWNER_ID,
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@example.com".into(),
            todo_id: TODO_STANDALONE.into(),
            group_id: None,
            shared_via_group: false,
            title: "Book flights for the offsite".into(),
            done: false,
            priority: "medium".into(),
            created_ms: now - 80_000_000,
            completed_ms: None,
            due_ms: None,
            remind_ms: None,
            reminder_offset_min: None,
            repeat: None,
            series_id: None,
            occurrence_due_ms: None,
            order: 1,
            permission: "read".into(),
        },
    ];
    s.shared.workspace.with_me.alarm_groups = vec![crate::sync::SharedAlarmGroup {
        owner_user_id: OWNER_ID,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@example.com".into(),
        group_id: ALARM_GROUP.into(),
        name: "Morning".into(),
        collapsed: false,
        created_ms: now - 86_400_000,
        permission: "edit".into(),
    }];
    s.shared.workspace.with_me.alarms = vec![
        crate::sync::SharedAlarm {
            owner_user_id: OWNER_ID,
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@example.com".into(),
            alarm_id: ALARM_ONE.into(),
            group_id: Some(ALARM_GROUP.into()),
            shared_via_group: true,
            label: "Wake up".into(),
            hour: 7,
            minute: 0,
            priority: "high".into(),
            repeat: Repeat::WEEKDAYS,
            once_date: None,
            monthly_day: None,
            enabled: true,
            snooze_until_ms: None,
            created_ms: now - 86_400_000,
            order: 0,
            permission: "edit".into(),
        },
        crate::sync::SharedAlarm {
            owner_user_id: OWNER_ID,
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@example.com".into(),
            alarm_id: ALARM_STANDALONE.into(),
            group_id: None,
            shared_via_group: false,
            label: "Team standup".into(),
            hour: 9,
            minute: 30,
            priority: "medium".into(),
            repeat: Repeat::WEEKDAYS,
            once_date: None,
            monthly_day: None,
            enabled: true,
            snooze_until_ms: None,
            created_ms: now - 86_000_000,
            order: 1,
            permission: "edit".into(),
        },
    ];
}

fn scene_todos_shared(s: &mut State) {
    page(s, Section::Todos);
    seed_demo_account(s);
    seed_shared_items(s);
    s.store.todos.truncate(2);
    s.todo_filter = crate::model::TodoFilter::Active;
    s.toast = None;
}

fn scene_alarms_shared(s: &mut State) {
    page(s, Section::Alarms);
    seed_demo_account(s);
    seed_shared_items(s);
    s.store.alarms.truncate(1);
    s.store.alarm_groups.clear();
    s.toast = None;
}

fn scene_share_todo(s: &mut State) {
    page(s, Section::Todos);
    seed_demo_account(s);
    let now = s.now_ms();
    let todo_id = s.store.todos.first().map(|todo| todo.id).unwrap_or(1);
    let title = s
        .store
        .todo(todo_id)
        .map(|todo| todo.title.clone())
        .unwrap_or_else(|| "Shared to-do".into());
    const REMOTE_ID: &str = "77777777-7777-4777-8777-777777777777";
    s.sync
        .data
        .workspace
        .mappings
        .insert(format!("todo:{REMOTE_ID}"), todo_id);
    s.shared.workspace.by_me.todos.push(REMOTE_ID.into());
    s.shared.dialog = Some(crate::sharing::ShareDialog {
        kind: crate::sharing::ShareKind::Todo,
        local_id: todo_id,
        resource_id: REMOTE_ID.into(),
        title,
        query: TextEdit::new(""),
        selected_user: None,
        suggestions: Vec::new(),
        searching: false,
        search_error: None,
        permission: "edit".into(),
        permission_pending: None,
        shares: vec![
            crate::sync::ShareRecord {
                id: 1,
                kind: "todo".into(),
                resource_id: REMOTE_ID.into(),
                email: "sam@example.com".into(),
                name: Some("Sam Rivera".into()),
                linked: true,
                status: "accepted".into(),
                permission: "edit".into(),
            },
            crate::sync::ShareRecord {
                id: 2,
                kind: "todo".into(),
                resource_id: REMOTE_ID.into(),
                email: "jordan@example.com".into(),
                name: Some("Jordan Lee".into()),
                linked: true,
                status: "pending".into(),
                permission: "read".into(),
            },
        ],
        loading: false,
        loaded: true,
        submitting: false,
        removing: None,
        error: None,
        notice: None,
    });
    let _ = now;
    s.toast = None;
}

fn scene_share_alarm(s: &mut State) {
    page(s, Section::Alarms);
    seed_demo_account(s);
    let now = s.now_ms();
    let alarm_id = s.store.alarms.first().map(|alarm| alarm.id).unwrap_or(1);
    let title = s
        .store
        .alarm(alarm_id)
        .map(|alarm| alarm.label.clone())
        .unwrap_or_else(|| "Shared alarm".into());
    const REMOTE_ID: &str = "88888888-8888-4888-8888-888888888888";
    s.sync
        .data
        .workspace
        .mappings
        .insert(format!("alarm:{REMOTE_ID}"), alarm_id);
    s.shared.workspace.by_me.alarms.push(REMOTE_ID.into());
    s.shared.dialog = Some(crate::sharing::ShareDialog {
        kind: crate::sharing::ShareKind::Alarm,
        local_id: alarm_id,
        resource_id: REMOTE_ID.into(),
        title,
        query: TextEdit::new(""),
        selected_user: None,
        suggestions: Vec::new(),
        searching: false,
        search_error: None,
        permission: "edit".into(),
        permission_pending: None,
        shares: vec![
            crate::sync::ShareRecord {
                id: 1,
                kind: "alarm".into(),
                resource_id: REMOTE_ID.into(),
                email: "sam@example.com".into(),
                name: Some("Sam Rivera".into()),
                linked: true,
                status: "accepted".into(),
                permission: "edit".into(),
            },
            crate::sync::ShareRecord {
                id: 2,
                kind: "alarm".into(),
                resource_id: REMOTE_ID.into(),
                email: "jordan@example.com".into(),
                name: Some("Jordan Lee".into()),
                linked: true,
                status: "pending".into(),
                permission: "edit".into(),
            },
        ],
        loading: false,
        loaded: true,
        submitting: false,
        removing: None,
        error: None,
        notice: None,
    });
    let _ = now;
    s.toast = None;
}

fn scene_ring_shared(s: &mut State) {
    page(s, Section::Alarms);
    seed_demo_account(s);
    seed_shared_items(s);
    let now = s.now_ms();
    let key = crate::sync::SharedAlarmKey {
        owner_user_id: 9,
        alarm_id: "55555555-5555-4555-8555-555555555555".into(),
    };
    s.ring = Some(Ring {
        alarm_id: 0,
        priority: Priority::High,
        since_ms: now,
        shared: Some(crate::app::RingShared {
            key,
            owner_name: "Alex Morgan".into(),
            label: "Wake up".into(),
            time_text: "07:00".into(),
            repeat_label: "Weekdays".into(),
        }),
    });
    s.engine.start_ring(
        Priority::High,
        s.store.settings.volume,
        s.store.settings.muted,
        true,
    );
    s.toast = None;
}

fn scene_settings(s: &mut State) {
    page(s, Section::Notes);
    s.settings_open = true;
}

fn scene_settings_light(s: &mut State) {
    scene_settings(s);
    s.store.settings.theme = ThemePref::Light;
}

fn seed_demo_account(s: &mut State) {
    let now = s.now_ms();
    s.sync.data.device_id = "demo-device".into();
    s.sync.data.server_url = crate::sync::DEFAULT_BACKEND_URL.into();
    s.sync.data.session = Some(crate::sync::Session {
        token: "demo-token".into(),
        expires_at: "2027-03-26T00:00:00Z".into(),
        user: crate::sync::AccountProfile {
            id: 1,
            name: "Jane Doe".into(),
            email: "jane@example.com".into(),
            avatar_url: None,
        },
    });
    s.sync.data.last_sync_ms = Some(now - 4 * 60 * 1000);
    s.sync.data.workspace.owner = Some("demo#1".into());
    s.sync.data.workspace.initialized = true;
    s.sync.data.workspace.cursor = 42;
}

fn demo_device(id: i64, name: &str, current: bool) -> crate::sync::AccountSession {
    crate::sync::AccountSession {
        id,
        name: name.into(),
        device_id: None,
        current,
        last_used_at: None,
        expires_at: None,
        created_at: None,
    }
}

fn scene_settings_account(s: &mut State) {
    scene_settings(s);
    seed_demo_account(s);
    s.toast = None;
}

fn scene_settings_mcp(s: &mut State) {
    scene_settings(s);
    seed_demo_account(s);
    s.sync.data.server_url = "https://sol-backend.kprsoftware.com".into();
    s.store.settings.mcp_enabled = true;
    let first = crate::sync::McpToken {
        id: 1,
        name: "MCP key 1".into(),
        scopes: vec!["read".into()],
        last_used_at: None,
        expires_at: None,
        created_at: None,
    };
    let second = crate::sync::McpToken {
        id: 2,
        name: "MCP key 2".into(),
        scopes: vec!["read".into(), "write".into()],
        last_used_at: None,
        expires_at: None,
        created_at: None,
    };
    let third = crate::sync::McpToken {
        id: 3,
        name: "MCP key 3".into(),
        scopes: vec!["read".into(), "write".into()],
        last_used_at: None,
        expires_at: None,
        created_at: None,
    };
    s.sync.mcp_new_key = Some(crate::sync::CreatedMcpToken {
        token: "sol_mcp_demo3f9a2c7b8d4e1f6a0b5c9d2e7f3a8b4c6d1e9f0a2b7c5d8e3f6a1b4c9d2e7f".into(),
        info: third.clone(),
    });
    s.sync.mcp_tokens = vec![third, second, first];
    s.sync.mcp_tokens_loaded = true;
    s.toast = None;
}

fn scene_account(s: &mut State) {
    page(s, Section::Notes);
    seed_demo_account(s);
    s.sync.sessions = vec![
        demo_device(1, "Sol on this computer", true),
        demo_device(2, "Sol on Work Laptop", false),
    ];
    s.sync.sessions_loaded = true;
    s.account_open = true;
    s.settings_open = false;
    s.toast = None;
}

fn scene_account_signin(s: &mut State) {
    page(s, Section::Notes);
    s.account_open = true;
    s.settings_open = false;
    s.toast = None;
}

fn scene_account_browser(s: &mut State) {
    page(s, Section::Notes);
    s.sync.phase = Some(SyncPhase::AwaitingBrowser);
    s.sync.pending_auth = Some(PendingAuth {
        state: "demo-state".into(),
        verifier: "demo-verifier".into(),
        base_url: crate::sync::DEFAULT_BACKEND_URL.into(),
    });
    s.account_open = true;
    s.settings_open = false;
    s.toast = None;
}

fn scene_sharing(s: &mut State) {
    page(s, Section::Notes);
    seed_demo_account(s);
    let now = s.now_ms();
    let launch = s.store.add_page_group(now, "Launch");
    s.store.move_note_to_group(2, Some(launch));
    s.store.move_note_to_group(3, Some(launch));
    s.store.set_page_group_collapsed(launch, false);
    const GROUP_ID: &str = "44444444-4444-4444-8444-444444444444";
    s.sync
        .data
        .workspace
        .mappings
        .insert(format!("page_group:{GROUP_ID}"), launch);
    s.shared.workspace.by_me.groups.push(GROUP_ID.into());
    s.shared.workspace_loaded = true;
    s.shared.next_workspace_fetch = Some(9999.0);
    s.selected_note = Some(1);
    s.note_preview = true;
    s.shared.dialog = Some(crate::sharing::ShareDialog {
        kind: crate::sharing::ShareKind::Group,
        local_id: launch,
        resource_id: GROUP_ID.into(),
        title: "Launch".into(),
        query: rune::TextEdit::new(""),
        selected_user: None,
        suggestions: Vec::new(),
        searching: false,
        search_error: None,
        permission: "edit".into(),
        permission_pending: None,
        shares: vec![
            crate::sync::ShareRecord {
                id: 1,
                kind: "group".into(),
                resource_id: GROUP_ID.into(),
                email: "sam@example.com".into(),
                name: Some("Sam Rivera".into()),
                linked: true,
                status: "accepted".into(),
                permission: "edit".into(),
            },
            crate::sync::ShareRecord {
                id: 2,
                kind: "group".into(),
                resource_id: GROUP_ID.into(),
                email: "jordan@example.com".into(),
                name: Some("Jordan Lee".into()),
                linked: true,
                status: "pending".into(),
                permission: "read".into(),
            },
            crate::sync::ShareRecord {
                id: 3,
                kind: "group".into(),
                resource_id: GROUP_ID.into(),
                email: "riley@example.com".into(),
                name: Some("Riley Chen".into()),
                linked: true,
                status: "accepted".into(),
                permission: "delete".into(),
            },
        ],
        loading: false,
        loaded: true,
        submitting: false,
        removing: None,
        error: None,
        notice: None,
    });
    s.toast = None;
}

fn scene_sharing_search(s: &mut State) {
    scene_sharing(s);
    if let Some(dialog) = s.shared.dialog.as_mut() {
        dialog.query.replace_text("sam");
        dialog.searching = false;
        dialog.suggestions = vec![
            crate::sync::DirectoryUser {
                id: 9,
                name: "Sam Patel".into(),
                email: "sam.patel@example.com".into(),
                avatar_url: None,
            },
            crate::sync::DirectoryUser {
                id: 12,
                name: "Samantha Ortiz".into(),
                email: "samantha@example.com".into(),
                avatar_url: None,
            },
        ];
        dialog.notice = None;
    }
}

fn scene_invitations(s: &mut State) {
    page(s, Section::Notes);
    seed_demo_account(s);
    s.selected_note = Some(1);
    s.note_preview = true;
    s.shared.workspace_loaded = true;
    s.shared.next_workspace_fetch = Some(9999.0);
    s.shared.workspace.invitations = vec![
        crate::sync::InvitationRecord {
            id: 21,
            owner_user_id: 7,
            kind: "group".into(),
            resource_id: "44444444-4444-4444-8444-444444444444".into(),
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@example.com".into(),
            title: "Launch".into(),
            page_count: 3,
            permission: "edit".into(),
        },
        crate::sync::InvitationRecord {
            id: 22,
            owner_user_id: 8,
            kind: "page".into(),
            resource_id: "55555555-5555-4555-8555-555555555555".into(),
            owner_name: "Sam Rivera".into(),
            owner_email: "sam@example.com".into(),
            title: "Roadmap notes".into(),
            page_count: 1,
            permission: "read".into(),
        },
    ];
    s.toast = None;
}

fn scene_arrange(s: &mut State) {
    scene_groups(s);
    let work = s.store.groups.first().map(|group| group.id);
    if let Some(work) = work
        && let Some(first) = s.store.notes_in_group(Some(work)).first()
    {
        let page = first.id;
        s.sidebar_arrange = Some(crate::app::ArrangeItem::Page(page));
    }
}

fn scene_shared_page(s: &mut State) {
    page(s, Section::Notes);
    seed_demo_account(s);
    let now = s.now_ms();
    const OWNER_ID: i64 = 7;
    const GROUP_ID: &str = "44444444-4444-4444-8444-444444444444";
    const PAGE_ID: &str = "55555555-5555-4555-8555-555555555555";
    const SECOND_ID: &str = "66666666-6666-4666-8666-666666666666";
    let title = "Launch checklist".to_string();
    let body = "Everything we need to do before launch.

- Confirm **Ocean** sign-in
- Share the *Launch* group
- Review notes together

This page updates live while we work."
        .to_string();
    let cursor = body.find("Review notes").unwrap_or(0) as i64;
    let selection_end = cursor + "Review notes".len() as i64;
    let second_title = "Release notes".to_string();
    let second_body = "Draft the release announcement together.".to_string();
    s.selected_note = None;
    s.selected_shared = Some(crate::sharing::SharedKey {
        owner_user_id: OWNER_ID,
        page_id: PAGE_ID.into(),
    });
    s.note_preview = true;
    s.shared.workspace_loaded = true;
    s.shared.next_workspace_fetch = Some(9999.0);
    s.shared.workspace.with_me.groups = vec![crate::sync::SharedGroup {
        owner_user_id: OWNER_ID,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@ocean.dev".into(),
        group_id: GROUP_ID.into(),
        name: "Launch".into(),
        collapsed: false,
        created_ms: now - 86_400_000,
        permission: "edit".into(),
    }];
    s.shared.workspace.with_me.pages = vec![
        crate::sync::SharedPage {
            owner_user_id: OWNER_ID,
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@ocean.dev".into(),
            page_id: PAGE_ID.into(),
            group_id: Some(GROUP_ID.into()),
            shared_via_group: true,
            title: title.clone(),
            body: body.clone(),
            pinned: false,
            created_ms: now - 86_400_000,
            updated_ms: now - 42_000,
            order: 0,
            permission: "edit".into(),
        },
        crate::sync::SharedPage {
            owner_user_id: OWNER_ID,
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@ocean.dev".into(),
            page_id: SECOND_ID.into(),
            group_id: Some(GROUP_ID.into()),
            shared_via_group: true,
            title: second_title,
            body: second_body,
            pinned: false,
            created_ms: now - 86_400_000,
            updated_ms: now - 360_000,
            order: 1,
            permission: "edit".into(),
        },
    ];
    s.shared.draft = Some(crate::sharing::SharedDraft {
        title: rune::TextEdit::new(title.clone()),
        body: rune::TextEdit::new(body.clone()),
    });
    s.shared.collab = Some(crate::sharing::CollabSession {
        key: crate::sharing::SharedKey {
            owner_user_id: OWNER_ID,
            page_id: PAGE_ID.into(),
        },
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@ocean.dev".into(),
        local_note: None,
        shared_via_group: true,
        can_delete: false,
        can_edit: true,
        permission: "edit".into(),
        rev: 4,
        title_base: title.clone(),
        body_base: body.clone(),
        opened_title: title.clone(),
        opened_body: body.clone(),
        presence: vec![
            crate::sync::CollabPresence {
                user_id: OWNER_ID,
                name: "Alex Morgan".into(),
                email: "alex@ocean.dev".into(),
                device_id: "alex-laptop".into(),
                field: Some("body".into()),
                typing: true,
                cursor: Some(cursor),
                selection_end: Some(selection_end),
            },
            crate::sync::CollabPresence {
                user_id: 9,
                name: "Sam Rivera".into(),
                email: "sam@ocean.dev".into(),
                device_id: "sam-desktop".into(),
                field: Some("title".into()),
                typing: false,
                cursor: Some(title.len() as i64),
                selection_end: Some(title.len() as i64),
            },
        ],
        status: crate::sharing::CollabStatus::Live,
        error: None,
        last_activity_clock: 0.0,
        last_title_seen: title,
        last_body_seen: body,
        last_field: Some("body".into()),
        needs_base: false,
        in_flight: false,
        next_poll_at: 9999.0,
        generation: 0,
        rx: None,
        pending_ws: None,
        force_http_once: false,
    });
    s.toast = None;
}

fn scene_format_shortcuts(s: &mut State) {
    scene_notes_edit(s);
    s.format_shortcuts_open = true;
}

fn scene_shared_readonly(s: &mut State) {
    scene_shared_page(s);
    if let Some(group) = s.shared.workspace.with_me.groups.first_mut() {
        group.permission = "read".into();
    }
    for page in &mut s.shared.workspace.with_me.pages {
        page.permission = "read".into();
    }
    if let Some(session) = s.shared.collab.as_mut() {
        session.can_edit = false;
        session.can_delete = false;
        session.permission = "read".into();
        session.last_field = None;
    }
    s.toast = None;
}

fn scene_shared_people(s: &mut State) {
    scene_shared_page(s);
    s.shared.people_open = true;
}

fn scene_shared_edit(s: &mut State) {
    scene_shared_page(s);
    s.note_preview = false;
}

fn scene_drag_reorder(s: &mut State) {
    scene_groups(s);
    let work = s.store.groups.first().map(|group| group.id);
    if let Some(work) = work {
        let pages: Vec<u64> = s
            .store
            .notes_in_group(Some(work))
            .iter()
            .map(|note| note.id)
            .collect();
        if let (Some(&dragged), Some(&target)) = (pages.first(), pages.get(1)) {
            let drag = crate::app::SidebarDrag::Page(dragged);
            s.sidebar_dragging = Some(drag);
            s.sidebar_drop = Some(crate::app::SidebarDrop {
                drag,
                target: crate::app::SidebarDrag::Page(target),
                after: true,
            });
        }
    }
    s.toast = None;
}

fn scene_trash(s: &mut State) {
    page(s, Section::Notes);
    s.selected_note = Some(2);
    s.delete_note(2);
    s.selected_note = Some(1);
    s.open_trash();
    s.toast = None;
}

fn scene_history(s: &mut State) {
    page(s, Section::Notes);
    s.selected_note = Some(1);
    s.note_preview = true;
    let now = s.now_ms();
    let key = "1".to_string();
    s.history.record(
        &key,
        "Welcome to Sol",
        "Sol is a quiet place to think, plan and remember.\n\n## Why Sol\n- Notes that open as a clean formatted page.",
        now - 3 * 86_400_000,
        "import",
        true,
    );
    s.history.record(
        &key,
        "Welcome to Sol",
        "Sol is a quiet place to think, plan and remember.\n\n## Why Sol\n- **Notes** that open as a clean formatted page, with **Edit** one click away\n- A tiny checklist",
        now - 2 * 3_600_000,
        "auto",
        true,
    );
    s.history.record(
        &key,
        "Welcome to Sol",
        "Sol is a quiet place to think, plan and remember.\n\n## Why Sol\n- **Notes** that open as a clean formatted page, with **Edit** one click away\n- A tiny checklist\n- Alarms with their own sounds",
        now - 20 * 60_000,
        "auto",
        true,
    );
    s.history_open = true;
    s.history_selected = 0;
    s.toast = None;
}

fn scene_todo_due(s: &mut State) {
    page(s, Section::Todos);
    let now = s.now_ms();
    let hour = 3_600_000i64;
    let active: Vec<u64> = s
        .store
        .todos
        .iter()
        .filter(|t| !t.done)
        .map(|t| t.id)
        .collect();
    if let Some(todo) = active.first().and_then(|id| s.store.todo_mut(*id)) {
        todo.due_ms = Some(now - 2 * 24 * hour);
        todo.reminder_offset_min = Some(60);
        todo.remind_ms = Some(now - 2 * 24 * hour - hour);
        todo.repeat = Some(crate::model::TodoRepeat::Daily);
        todo.series_id = Some("series-launch".into());
        todo.occurrence_due_ms = todo.due_ms;
    }
    if let Some(todo) = active.get(1).and_then(|id| s.store.todo_mut(*id)) {
        todo.due_ms = Some(now + 2 * hour);
        todo.reminder_offset_min = Some(10);
        todo.remind_ms = Some(now + 2 * hour - 10 * 60_000);
    }
    if let Some(todo) = active.get(2).and_then(|id| s.store.todo_mut(*id)) {
        todo.due_ms = Some(now + 26 * hour);
        todo.repeat = Some(crate::model::TodoRepeat::Weekdays);
        todo.series_id = Some("series-review".into());
        todo.occurrence_due_ms = todo.due_ms;
    }
    s.toast = None;
}

fn scene_todo_schedule(s: &mut State) {
    page(s, Section::Todos);
    let now = s.now_ms();
    let today = crate::app::today_local(now);
    let id = s
        .store
        .todos
        .iter()
        .filter(|t| !t.done)
        .map(|t| t.id)
        .next();
    s.todo_schedule = Some(TodoScheduleEditor {
        target: id
            .map(TodoScheduleTarget::Todo)
            .unwrap_or(TodoScheduleTarget::New),
        due_date: Some(today),
        time_buf: TextEdit::new("14:30"),
        reminder_offset_min: Some(10),
        repeat: Some(crate::model::TodoRepeat::Weekly { days: 0b0001_1111 }),
        weekly_days: 0b0001_1111,
        calendar_year: chrono::Datelike::year(&today),
        calendar_month: chrono::Datelike::month(&today),
        error: None,
    });
    s.toast = None;
}

fn scene_image_preview(s: &mut State) {
    page(s, Section::Notes);
    s.selected_note = Some(1);
    s.note_preview = true;
    let bytes: &[u8] = include_bytes!("../assets/icons/sol-128.png");
    let id = "11111111-2222-4333-8444-555555555555".to_string();
    let sha = crate::attachments::sha256_hex(bytes);
    s.store.attachments.insert(
        id.clone(),
        crate::model::AttachmentMeta {
            id: id.clone(),
            name: "sol-mark.png".into(),
            mime: "image/png".into(),
            size: bytes.len() as u64,
            sha256: sha,
            created_ms: s.now_ms(),
            remote_id: None,
            remote_owner_user_id: None,
            remote_page_id: None,
        },
    );
    s.memory_attachments.insert(id.clone(), bytes.to_vec());
    let mut body =
        "## Sol mark\n\nA local image stays inside the page and exports with it.\n\n".to_string();
    body.push_str(&format!("![Sol mark](sol-attachment://{id})\n\n"));
    body.push_str("Files and screenshots dropped onto a page land right here too.");
    if let Some(note) = s.store.note_mut(1) {
        note.body = body.clone();
    }
    if let Some(draft) = s.note_drafts.get_mut(&1) {
        draft.body.replace_text(body);
    }
    s.toast = None;
}

fn scene_comments(s: &mut State) {
    scene_shared_page(s);
    let now = s.now_ms();
    let key = "7:55555555-5555-4555-8555-555555555555".to_string();
    s.social.comments_key = Some(key);
    s.social.comments_loaded = true;
    s.social.comments = vec![
        crate::sync::CommentRecord {
            id: 1,
            owner_user_id: 7,
            page_id: "55555555-5555-4555-8555-555555555555".into(),
            author_user_id: 7,
            author_name: "Alex Morgan".into(),
            author_email: "alex@ocean.dev".into(),
            body: "Can we move the launch review to Thursday? The checklist needs one more pass."
                .into(),
            quote: Some("Review notes together".into()),
            parent_comment_id: None,
            resolved: false,
            resolved_by: None,
            resolved_by_name: None,
            resolved_at_ms: None,
            mention_user_ids: vec![],
            created_at_ms: now - 12 * 60_000,
            updated_at_ms: now - 12 * 60_000,
        },
        crate::sync::CommentRecord {
            id: 2,
            owner_user_id: 7,
            page_id: "55555555-5555-4555-8555-555555555555".into(),
            author_user_id: 1,
            author_name: "Jane Doe".into(),
            author_email: "jane@example.com".into(),
            body: "Thursday works for me — I'll update the checklist and ping Sam.".into(),
            quote: None,
            parent_comment_id: Some(1),
            resolved: false,
            resolved_by: None,
            resolved_by_name: None,
            resolved_at_ms: None,
            mention_user_ids: vec![],
            created_at_ms: now - 8 * 60_000,
            updated_at_ms: now - 8 * 60_000,
        },
        crate::sync::CommentRecord {
            id: 3,
            owner_user_id: 7,
            page_id: "55555555-5555-4555-8555-555555555555".into(),
            author_user_id: 9,
            author_name: "Sam Rivera".into(),
            author_email: "sam@ocean.dev".into(),
            body: "Final copy checks are done. Ready when you are.".into(),
            quote: None,
            parent_comment_id: None,
            resolved: false,
            resolved_by: None,
            resolved_by_name: None,
            resolved_at_ms: None,
            mention_user_ids: vec![],
            created_at_ms: now - 4 * 60_000,
            updated_at_ms: now - 4 * 60_000,
        },
        crate::sync::CommentRecord {
            id: 4,
            owner_user_id: 7,
            page_id: "55555555-5555-4555-8555-555555555555".into(),
            author_user_id: 7,
            author_name: "Alex Morgan".into(),
            author_email: "alex@ocean.dev".into(),
            body: "Screenshots are attached to the checklist page.".into(),
            quote: None,
            parent_comment_id: None,
            resolved: true,
            resolved_by: Some(7),
            resolved_by_name: Some("Alex Morgan".into()),
            resolved_at_ms: Some(now - 30 * 60_000),
            mention_user_ids: vec![],
            created_at_ms: now - 45 * 60_000,
            updated_at_ms: now - 30 * 60_000,
        },
    ];
    s.social.collaborators = vec![
        crate::sync::Collaborator {
            id: 7,
            name: "Alex Morgan".into(),
            email: "alex@ocean.dev".into(),
            avatar_url: None,
        },
        crate::sync::Collaborator {
            id: 9,
            name: "Sam Rivera".into(),
            email: "sam@ocean.dev".into(),
            avatar_url: None,
        },
        crate::sync::Collaborator {
            id: 1,
            name: "Jane Doe".into(),
            email: "jane@example.com".into(),
            avatar_url: None,
        },
    ];
    s.social.collaborators_key = Some("7:55555555-5555-4555-8555-555555555555".into());
    s.social
        .comment_draft
        .replace_text("Thursday works — I'll share the updated checklist.");
    s.social.comments_open = true;
    s.toast = None;
}

fn scene_notifications(s: &mut State) {
    page(s, Section::Notes);
    seed_demo_account(s);
    let now = s.now_ms();
    s.social.notifications_loaded = true;
    s.social.unread_count = 3;
    s.social.notifications = vec![
        crate::sync::NotificationRecord {
            id: 5,
            kind: "mention".into(),
            actor_name: Some("Alex Morgan".into()),
            title: "Alex Morgan mentioned you".into(),
            body: "Thursday works for me — can you update the checklist?".into(),
            owner_user_id: Some(7),
            page_id: Some("55555555-5555-4555-8555-555555555555".into()),
            comment_id: Some(2),
            share_id: None,
            created_at_ms: now - 3 * 60_000,
            read: false,
        },
        crate::sync::NotificationRecord {
            id: 4,
            kind: "comment".into(),
            actor_name: Some("Sam Rivera".into()),
            title: "Sam Rivera commented on Launch checklist".into(),
            body: "Final copy checks are done. Ready when you are.".into(),
            owner_user_id: Some(1),
            page_id: Some("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb".into()),
            comment_id: Some(7),
            share_id: None,
            created_at_ms: now - 28 * 60_000,
            read: false,
        },
        crate::sync::NotificationRecord {
            id: 3,
            kind: "invitation".into(),
            actor_name: Some("Alex Morgan".into()),
            title: "Alex Morgan invited you to Team Plan".into(),
            body: "Accept or decline in your sidebar invitations.".into(),
            owner_user_id: Some(7),
            page_id: None,
            comment_id: None,
            share_id: Some(12),
            created_at_ms: now - 2 * 3_600_000,
            read: false,
        },
        crate::sync::NotificationRecord {
            id: 2,
            kind: "invite_accepted".into(),
            actor_name: Some("Jordan Lee".into()),
            title: "Jordan Lee accepted your invitation".into(),
            body: "They can now open Roadmap.".into(),
            owner_user_id: Some(1),
            page_id: Some("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb".into()),
            comment_id: None,
            share_id: Some(9),
            created_at_ms: now - 26 * 3_600_000,
            read: true,
        },
        crate::sync::NotificationRecord {
            id: 1,
            kind: "share_revoked".into(),
            actor_name: Some("Alex Morgan".into()),
            title: "Access to Launch checklist was removed".into(),
            body: "You can no longer open this shared page.".into(),
            owner_user_id: Some(7),
            page_id: Some("55555555-5555-4555-8555-555555555555".into()),
            comment_id: None,
            share_id: Some(4),
            created_at_ms: now - 3 * 86_400_000,
            read: true,
        },
    ];
    s.social.last_notification_id = 5;
    s.social.notifications_fetched_once = true;
    s.social.notifications_open = true;
    s.toast = None;
}

fn scene_command_palette(s: &mut State) {
    page(s, Section::Notes);
    seed_calendar_demo(s);
    s.selected_note = Some(1);
    s.command_palette = Some(crate::palette::CommandPalette {
        query: TextEdit::new("review"),
        selected: 0,
    });
    s.toast = None;
}

fn scene_quick_capture(s: &mut State) {
    page(s, Section::Notes);
    s.selected_note = Some(1);
    s.quick_capture = Some(crate::quick_capture::QuickCapture {
        mode: crate::quick_capture::QuickCaptureMode::Event,
        text: TextEdit::new("Dentist appointment tomorrow 3pm"),
        error: None,
    });
    s.toast = None;
}

fn scene_note_find(s: &mut State) {
    page(s, Section::Notes);
    s.selected_note = Some(1);
    s.note_preview = true;
    s.find = Some(crate::find::NoteFind {
        query: TextEdit::new("Sol"),
        current: 0,
    });
    s.toast = None;
}

fn scene_search(s: &mut State) {
    page(s, Section::Notes);
    seed_calendar_demo(s);
    s.selected_note = Some(1);
    s.note_preview = true;
    s.note_search = TextEdit::new("review");
    s.toast = None;
}

fn scene_calendar_drag(s: &mut State) {
    scene_calendar(s);
    let today = crate::app::today_local(s.now_ms());
    if let Some(event) = s
        .store
        .events
        .iter()
        .find(|event| event.title == "Deep work block")
        .cloned()
    {
        s.calendar.dragging = Some(crate::calendar_ui::CalendarDrag {
            event_id: event.id,
            occurrence_ms: event.start_ms,
        });
        s.calendar.drop_date = Some(today + chrono::Duration::days(2));
    }
}

fn scene_calendar_scope(s: &mut State) {
    scene_calendar(s);
    if let Some(event) = s
        .store
        .events
        .iter()
        .find(|event| event.title == "Monthly review")
        .cloned()
    {
        s.show_edit_event_at(event.id, Some(event.start_ms));
        s.calendar.scope_prompt = Some(crate::calendar_ui::EventScopePrompt {
            action: crate::calendar_ui::EventScopeAction::Save,
            event_id: event.id,
            occurrence_ms: event.start_ms,
            target_date: None,
        });
    }
}

fn scene_undo_toast(s: &mut State) {
    page(s, Section::Todos);
    s.todo_filter = crate::model::TodoFilter::Active;
    if let Some(id) = s
        .store
        .todos
        .iter()
        .find(|todo| !todo.done)
        .map(|todo| todo.id)
    {
        s.delete_todo(id);
    }
}

fn scene_empty(s: &mut State) {
    s.store = Store::empty();
    s.note_drafts.clear();
    s.selected_note = None;
    s.section = Section::Notes;
    s.note_preview = true;
    s.todo_filter = crate::model::TodoFilter::Active;
    s.alarm_editor = None;
    s.settings_open = false;
    s.account_open = false;
    s.todo_edit = None;
    s.ring = None;
    s.engine.stop();
    s.toast = None;
    s.dirty = false;
}

fn scene_todos_empty(s: &mut State) {
    page(s, Section::Todos);
    s.store.todos.clear();
}

fn enter_ring(s: &mut State, priority: Priority) {
    if let Some(id) = s
        .store
        .alarms
        .iter()
        .find(|a| a.priority == priority && a.enabled)
        .map(|a| a.id)
    {
        let now = s.now_ms();
        s.ring = Some(Ring {
            alarm_id: id,
            priority,
            since_ms: now,
            shared: None,
        });
        s.engine.start_ring(
            priority,
            s.store.settings.volume,
            s.store.settings.muted,
            true,
        );
    }
    s.section = Section::Alarms;
    s.settings_open = false;
    s.account_open = false;
    s.alarm_editor = None;
    s.todo_edit = None;
    s.toast = None;
}

fn scene_ring_low(s: &mut State) {
    enter_ring(s, Priority::Low);
}
fn scene_ring_medium(s: &mut State) {
    enter_ring(s, Priority::Medium);
}
fn scene_ring_high(s: &mut State) {
    enter_ring(s, Priority::High);
}
fn scene_ring_critical(s: &mut State) {
    enter_ring(s, Priority::Critical);
}

fn seed_calendar_demo(s: &mut State) {
    let now = s.now_ms();
    let today = crate::app::today_local(now);
    let day = chrono::Duration::days(1);
    let specs = [
        (
            "Team planning",
            "Review the week and unblock the launch checklist.",
            local_datetime_ms(today, 10, 0),
            local_datetime_ms(today, 11, 0),
            false,
            CalendarRepeat::Weekly,
            Some(10),
            CalendarColor::Blue,
            "Studio room",
        ),
        (
            "Deep work block",
            "Notifications off — finish the calendar and sync polish.",
            local_datetime_ms(today, 14, 0),
            local_datetime_ms(today, 16, 0),
            false,
            CalendarRepeat::None,
            Some(5),
            CalendarColor::Green,
            "",
        ),
        (
            "Kyoto trip",
            "Ryokan booked. Rail passes and a rain jacket still to go.",
            local_midnight_ms(today + chrono::Duration::days(6)),
            local_midnight_ms(today + chrono::Duration::days(10)),
            true,
            CalendarRepeat::None,
            None,
            CalendarColor::Rose,
            "Kyoto",
        ),
        (
            "Monthly review",
            "Close the month, back up notes and archive finished pages.",
            local_datetime_ms(today + chrono::Duration::days(12), 9, 30),
            local_datetime_ms(today + chrono::Duration::days(12), 10, 30),
            false,
            CalendarRepeat::Monthly,
            Some(30),
            CalendarColor::Violet,
            "",
        ),
        (
            "Coffee with Sam",
            "Catch up before the holiday.",
            local_datetime_ms(today + day, 15, 0),
            local_datetime_ms(today + day, 16, 0),
            false,
            CalendarRepeat::None,
            Some(15),
            CalendarColor::Amber,
            "Corner café",
        ),
    ];
    for (title, notes, start_ms, end_ms, all_day, repeat, reminder, color, location) in specs {
        s.store.add_event(CalendarEvent {
            id: 0,
            title: title.into(),
            notes: notes.into(),
            location: location.into(),
            start_ms,
            end_ms,
            all_day,
            repeat,
            reminder_offset_min: reminder,
            color,
            created_ms: now - 86_400_000,
            updated_ms: now - 3_600_000,
            reminded_for_ms: None,
            excluded_ms: Vec::new(),
        });
    }
    if let Some(todo) = s
        .store
        .todos
        .iter_mut()
        .find(|todo| todo.title == "Review launch checklist for Sol")
    {
        todo.due_ms = Some(local_datetime_ms(today, 16, 30));
    }
    if let Some(todo) = s
        .store
        .todos
        .iter_mut()
        .find(|todo| todo.title == "Book dentist appointment")
    {
        todo.due_ms = Some(local_datetime_ms(today + chrono::Duration::days(2), 9, 30));
    }
    if let Some(alarm) = s
        .store
        .alarms
        .iter_mut()
        .find(|alarm| alarm.label == "Flight check-in opens")
    {
        alarm.once_date = Some(today);
    }
}

fn scene_calendar(s: &mut State) {
    page(s, Section::Calendar);
    seed_calendar_demo(s);
    let today = crate::app::today_local(s.now_ms());
    s.calendar.year = chrono::Datelike::year(&today);
    s.calendar.month = chrono::Datelike::month(&today);
    s.calendar.selected_date = today;
    s.toast = None;
}

fn scene_calendar_upcoming(s: &mut State) {
    scene_calendar(s);
    s.calendar_set_view(crate::calendar_ui::CalendarView::Upcoming);
}

fn scene_calendar_light(s: &mut State) {
    scene_calendar(s);
    s.store.settings.theme = ThemePref::Light;
}

fn scene_calendar_editor(s: &mut State) {
    scene_calendar(s);
    if let Some(event) = s
        .store
        .events
        .iter()
        .find(|event| event.title == "Team planning")
    {
        let id = event.id;
        s.show_edit_event(id);
    }
}

fn scene_alarm_calendar(s: &mut State) {
    page(s, Section::Alarms);
    s.open_new_alarm();
    if let Some(ed) = s.alarm_editor.as_mut() {
        ed.label.replace_text("Dentist appointment");
        ed.time_buf.replace_text("09:30");
        ed.hour = 9;
        ed.minute = 30;
    }
    s.sync_alarm_time_wheel();
    s.alarm_edit_set_priority(Priority::High);
    if let Some(date) = NaiveDate::from_ymd_opt(2026, 12, 28) {
        s.alarm_edit_pick_date(date);
    }
    s.alarm_edit_toggle_calendar();
    s.toast = None;
}

fn scene_update_available(s: &mut State) {
    scene_notes(s);
    let platform = crate::updater::Platform::current();
    let asset_name = match platform {
        crate::updater::Platform::WindowsExe => "Sol-0.7.4-Windows-x64.exe",
        crate::updater::Platform::LinuxAppImage => "Sol-0.7.4-x86_64.AppImage",
        crate::updater::Platform::LinuxBinary => "Sol-0.7.4-x86_64-linux",
    };
    s.update.info = Some(crate::updater::UpdateInfo {
        tag: "v0.7.4".into(),
        version: "0.7.4".into(),
        html_url: "https://github.com/AntlersLabs/sol/releases/tag/v0.7.4".into(),
        asset_name: asset_name.into(),
        asset_url: "https://github.com/AntlersLabs/sol/releases/download/v0.7.4/asset".into(),
        asset_size: 23_000_000,
        asset_digest: None,
        platform,
        install_target: std::path::PathBuf::from("/home/you/.local/bin/sol"),
    });
    s.update.phase = UpdatePhase::Available;
    s.toast = None;
}

fn scene_update_ready(s: &mut State) {
    scene_update_available(s);
    s.update.phase = UpdatePhase::Ready;
    s.update.downloaded = Some(std::path::PathBuf::from(
        "/home/you/.local/share/sol/updates/Sol-0.7.4",
    ));
}

fn scene_settings_update(s: &mut State) {
    scene_update_available(s);
    s.settings_open = true;
}

fn scene_snoozed(s: &mut State) {
    page(s, Section::Alarms);
    let now = s.now_ms();
    if let Some(team) = s
        .store
        .alarms
        .iter_mut()
        .find(|a| a.label == "Team standup")
    {
        team.snooze_until_ms = Some(now + 5 * 60_000);
    }
    if let Some(alarm) = s.store.alarms.iter().find(|a| a.label == "Team standup") {
        let id = alarm.id;
        s.handled.insert(id, now);
    }
    s.toast = None;
}

fn scene_weekdays(s: &mut State) {
    // Editor with a weekly repeat pattern picked, to exercise weekday chips.
    page(s, Section::Alarms);
    s.open_new_alarm();
    s.alarm_editor
        .as_mut()
        .unwrap()
        .label
        .replace_text("Gym session");
    s.alarm_editor
        .as_mut()
        .unwrap()
        .time_buf
        .replace_text("06:45");
    s.alarm_editor.as_mut().unwrap().hour = 6;
    s.alarm_editor.as_mut().unwrap().minute = 45;
    s.sync_alarm_time_wheel();
    s.alarm_edit_set_priority(Priority::Critical);
    for day in [Weekday::Mon, Weekday::Wed, Weekday::Fri] {
        s.alarm_edit_toggle_day(day);
    }
    s.toast = None;
}

pub type SceneFn = fn(&mut State);

pub const SCENES: &[(&str, SceneFn)] = &[
    ("notes", scene_notes),
    ("notes-edit", scene_notes_edit),
    ("format-shortcuts", scene_format_shortcuts),
    ("links", scene_links),
    ("markdown", scene_markdown),
    ("markdown-light", scene_markdown_light),
    ("preview", scene_preview),
    ("light", scene_light),
    ("todos", scene_todos),
    ("todo-groups", scene_todo_groups),
    ("todos-light", scene_todos_light),
    ("todos-empty", scene_todos_empty),
    ("todos-shared", scene_todos_shared),
    ("calendar", scene_calendar),
    ("calendar-upcoming", scene_calendar_upcoming),
    ("calendar-light", scene_calendar_light),
    ("calendar-editor", scene_calendar_editor),
    ("alarms", scene_alarms),
    ("alarm-groups", scene_alarm_groups),
    ("alarms-light", scene_alarms_light),
    ("alarm-editor", scene_alarm_editor),
    ("alarm-monthly", scene_alarm_monthly),
    ("new-alarm", scene_new_alarm),
    ("weekdays", scene_weekdays),
    ("alarm-calendar", scene_alarm_calendar),
    ("alarms-shared", scene_alarms_shared),
    ("snoozed", scene_snoozed),
    ("ring-low", scene_ring_low),
    ("ring-medium", scene_ring_medium),
    ("ring-high", scene_ring_high),
    ("ring-critical", scene_ring_critical),
    ("ring-shared", scene_ring_shared),
    ("settings", scene_settings),
    ("settings-light", scene_settings_light),
    ("settings-account", scene_settings_account),
    ("settings-mcp", scene_settings_mcp),
    ("account", scene_account),
    ("account-signin", scene_account_signin),
    ("account-browser", scene_account_browser),
    ("sharing", scene_sharing),
    ("sharing-search", scene_sharing_search),
    ("invitations", scene_invitations),
    ("arrange", scene_arrange),
    ("drag-reorder", scene_drag_reorder),
    ("shared-page", scene_shared_page),
    ("shared-readonly", scene_shared_readonly),
    ("shared-people", scene_shared_people),
    ("shared-edit", scene_shared_edit),
    ("share-todo", scene_share_todo),
    ("share-alarm", scene_share_alarm),
    ("update-available", scene_update_available),
    ("update-ready", scene_update_ready),
    ("settings-update", scene_settings_update),
    ("releases", scene_releases),
    ("groups", scene_groups),
    ("trash", scene_trash),
    ("history", scene_history),
    ("todo-due", scene_todo_due),
    ("todo-schedule", scene_todo_schedule),
    ("image-preview", scene_image_preview),
    ("comments", scene_comments),
    ("notifications", scene_notifications),
    ("command-palette", scene_command_palette),
    ("quick-capture", scene_quick_capture),
    ("note-find", scene_note_find),
    ("search", scene_search),
    ("calendar-drag", scene_calendar_drag),
    ("calendar-scope", scene_calendar_scope),
    ("undo-toast", scene_undo_toast),
    ("empty", scene_empty),
];

pub fn spec() -> AppSpec<State> {
    AppSpec {
        scenes: SCENES,
        min_size: Some((960.0, 640.0)),
        setup: Some(|s: &mut State, waker| s.setup_images(waker)),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Sol", (1240.0, 800.0), State::init, views::view)
    }
}

pub fn app() -> App<State> {
    // Give every window the SOL logo (Windows title bar/taskbar/Alt+Tab and Linux window icon).
    let _ = rune::set_app_icon(include_bytes!("../assets/icons/sol-256.png"));
    let app = App::new(spec())
        .app_id("sol")
        .strict_keys(true)
        .on_close(flush_on_close)
        .on_quit(on_quit)
        .on_close_request(on_close_request)
        .on_reopen(on_reopen)
        .on_open_url(on_open_url);
    // Windows uses Rune's own title bar (drawn in the view) instead of the native frame, so there
    // is no generic exe icon or duplicate window title in the top-left corner.
    #[cfg(target_os = "windows")]
    let app = app.titlebar(rune::Titlebar::new(crate::theme::WINDOWS_TITLEBAR_H));
    let handle = app.handle();
    app.init(move || {
        let mut state = State::init();
        state.app_handle = Some(handle.clone());
        state
    })
}

pub fn run() {
    // Register `sol://` links (used by Windows toast actions) before single-instance handoff, so
    // only links on our scheme are treated as notification activations.
    rune::url_schemes(["sol"]);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dev_cli = args.iter().any(|a| a.starts_with("--"));
    // A normal or link launch is single-instance: launching Sol again (or clicking a toast while
    // Sol runs) hands the launch to the running process. Headless CLI runs
    // (--scene/--snap/--tree/--script...) always run on their own.
    if !dev_cli && !rune::single_instance("com.antlerslabs.sol") {
        return;
    }
    // A previous session may have downloaded an automatic update without finishing the install.
    // Spawn the helper, exit, and let it replace this binary and relaunch the new version.
    if !dev_cli && crate::updater::apply_pending_on_launch() {
        return;
    }
    if !dev_cli {
        let _ = crate::tray::init_notifications();
    }
    app().run();
}

/// Render one frame through the headless runtime (used by integration tests).
pub fn headless_state(state: State) -> App<State> {
    App::new(spec()).strict_keys(true).with_state(state)
}
