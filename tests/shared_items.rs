//! Headless tests for shared to-dos and alarms (ringing, reminders, views and share dialogs).

use rune::rune_json::Value;
use rune::{Env, Runtime};
use sol::app::{Section, State};
use sol::entry;
use sol::model::GroupKind;
use sol::model::{Priority, TodoFilter};
use sol::sharing::ShareKind;
use sol::sync::{
    AccountProfile, Session, SharedAlarm, SharedAlarmGroup, SharedAlarmKey, SharedTodo,
    SharedTodoGroup,
};

const DT: f64 = 0.05;
const SIZE: (f32, f32) = (1240.0, 800.0);
const OWNER_ID: i64 = 9;
const TODO_GROUP: &str = "11111111-1111-4111-8111-111111111111";
const TODO_ONE: &str = "22222222-2222-4222-8222-222222222222";
const TODO_STANDALONE: &str = "33333333-3333-4333-8333-333333333333";
const ALARM_GROUP: &str = "44444444-4444-4444-8444-444444444444";
const ALARM_ONE: &str = "55555555-5555-4555-8555-555555555555";
const ALARM_STANDALONE: &str = "66666666-6666-4666-8666-666666666666";

fn start(state: State) -> Runtime<State> {
    entry::headless_state(state).headless_runtime(SIZE, Env::new(true, 1.0))
}

fn name_of(node: &Value) -> &str {
    node.get("name").and_then(Value::as_str).unwrap_or("")
}

fn contains_text(node: &Value, needle: &str) -> bool {
    if name_of(node).contains(needle)
        || node
            .get("value")
            .and_then(Value::as_str)
            .is_some_and(|value| value.contains(needle))
    {
        return true;
    }
    node.get("children")
        .and_then(Value::as_array)
        .is_some_and(|children| children.iter().any(|child| contains_text(child, needle)))
}

fn has_text(rt: &mut Runtime<State>, needle: &str) -> bool {
    let tree = rt.accessibility_json();
    contains_text(&tree, needle)
}

fn shared_workspace(state: &mut State, now: i64) {
    state.shared.workspace_loaded = true;
    state.shared.next_workspace_fetch = Some(9999.0);
    state.shared.workspace.with_me.todo_groups = vec![SharedTodoGroup {
        owner_user_id: OWNER_ID,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@example.com".into(),
        group_id: TODO_GROUP.into(),
        name: "Errands".into(),
        collapsed: false,
        created_ms: now - 100_000,
        permission: "edit".into(),
    }];
    state.shared.workspace.with_me.todos = vec![
        SharedTodo {
            owner_user_id: OWNER_ID,
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@example.com".into(),
            todo_id: TODO_ONE.into(),
            group_id: Some(TODO_GROUP.into()),
            shared_via_group: true,
            title: "Buy milk".into(),
            done: false,
            priority: "high".into(),
            created_ms: now - 90_000,
            completed_ms: None,
            due_ms: Some(now + 3_600_000),
            remind_ms: None,
            reminder_offset_min: None,
            repeat: None,
            series_id: None,
            occurrence_due_ms: None,
            order: 0,
            permission: "edit".into(),
        },
        SharedTodo {
            owner_user_id: OWNER_ID,
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@example.com".into(),
            todo_id: TODO_STANDALONE.into(),
            group_id: None,
            shared_via_group: false,
            title: "Book flights".into(),
            done: false,
            priority: "medium".into(),
            created_ms: now - 80_000,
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
    state.shared.workspace.with_me.alarm_groups = vec![SharedAlarmGroup {
        owner_user_id: OWNER_ID,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@example.com".into(),
        group_id: ALARM_GROUP.into(),
        name: "Morning".into(),
        collapsed: false,
        created_ms: now - 100_000,
        permission: "edit".into(),
    }];
    state.shared.workspace.with_me.alarms = vec![
        SharedAlarm {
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
            repeat: 0,
            once_date: Some("2099-01-01".into()),
            monthly_day: None,
            enabled: true,
            snooze_until_ms: None,
            created_ms: now - 70_000,
            order: 0,
            permission: "edit".into(),
        },
        SharedAlarm {
            owner_user_id: OWNER_ID,
            owner_name: "Alex Morgan".into(),
            owner_email: "alex@example.com".into(),
            alarm_id: ALARM_STANDALONE.into(),
            group_id: None,
            shared_via_group: false,
            label: "Standup".into(),
            hour: 9,
            minute: 30,
            priority: "medium".into(),
            repeat: 0,
            once_date: Some("2099-01-01".into()),
            monthly_day: None,
            enabled: false,
            snooze_until_ms: None,
            created_ms: now - 60_000,
            order: 1,
            permission: "edit".into(),
        },
    ];
}

#[test]
fn shared_alarm_rings_on_recipient_and_can_snooze_and_dismiss() {
    let now = sol::model::demo_now_ms();
    let mut state = State::demo_at(now);
    state.store.alarms.clear();
    state.store.todos.clear();
    state.session_start_ms = now - 60_000;
    state.shared.workspace_loaded = true;
    state.shared.next_workspace_fetch = Some(9999.0);
    state.shared.workspace.with_me.alarms = vec![SharedAlarm {
        owner_user_id: OWNER_ID,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@example.com".into(),
        alarm_id: ALARM_ONE.into(),
        group_id: None,
        shared_via_group: false,
        label: "Team standup".into(),
        hour: 8,
        minute: 30,
        priority: "critical".into(),
        repeat: 0,
        once_date: Some("2026-12-25".into()),
        monthly_day: None,
        enabled: true,
        snooze_until_ms: None,
        created_ms: now - 60_000,
        order: 0,
        permission: "edit".into(),
    }];
    let mut rt = start(state);
    rt.frame(DT);
    let ring = rt.state.ring.as_ref().expect("shared alarm rings");
    assert_eq!(ring.priority, Priority::Critical);
    let shared = ring.shared.as_ref().expect("ring carries shared source");
    assert_eq!(shared.key.alarm_id, ALARM_ONE);
    assert_eq!(shared.owner_name, "Alex Morgan");
    assert!(rt.find("ring-overlay").is_some());
    assert!(has_text(&mut rt, "Shared by Alex Morgan"));

    // Snooze stops the ring and schedules five minutes later.
    rt.click("ring-snooze");
    rt.frame(DT);
    assert!(rt.state.ring.is_none());
    let snoozed = &rt.state.shared.workspace.with_me.alarms[0];
    assert_eq!(snoozed.snooze_until_ms, Some(now + 5 * 60 * 1000));
    assert!(
        rt.state
            .shared
            .shared_handled
            .contains_key(&SharedAlarmKey {
                owner_user_id: OWNER_ID,
                alarm_id: ALARM_ONE.into(),
            })
    );

    // When the snooze elapses the shared alarm rings again; dismiss turns a one-shot off.
    rt.state.fixture_now_ms = Some(now + 5 * 60 * 1000 + 100);
    rt.frame(DT);
    assert!(
        rt.state
            .ring
            .as_ref()
            .and_then(|ring| ring.shared.as_ref())
            .is_some()
    );
    rt.click("ring-dismiss");
    rt.frame(DT);
    assert!(rt.state.ring.is_none());
    let alarm = &rt.state.shared.workspace.with_me.alarms[0];
    assert!(!alarm.enabled);
    assert_eq!(alarm.snooze_until_ms, None);
    rt.frame(DT);
    assert!(rt.state.ring.is_none(), "dismissed one-shot stays quiet");
}

#[test]
fn shared_todos_and_alarms_render_in_their_views_with_owner_badges() {
    let now = sol::model::demo_now_ms();
    let mut state = State::demo_at(now);
    shared_workspace(&mut state, now);
    state.section = Section::Todos;
    state.todo_filter = TodoFilter::Active;
    let mut rt = start(state);
    rt.frame(DT);
    assert!(rt.find("shared-todo-section").is_some());
    assert!(
        rt.find(&format!("shared-todo-group-{OWNER_ID}-{TODO_GROUP}"))
            .is_some()
    );
    assert!(
        rt.find(&format!("shared-todo-row-{OWNER_ID}-{TODO_ONE}"))
            .is_some()
    );
    assert!(
        rt.find(&format!("shared-todo-row-{OWNER_ID}-{TODO_STANDALONE}"))
            .is_some()
    );
    assert!(has_text(&mut rt, "From Alex Morgan"));
    assert!(has_text(&mut rt, "Buy milk"));
    assert!(has_text(&mut rt, "Book flights"));
    // Toggle an editable shared to-do.
    rt.click(&format!("shared-todo-check-{OWNER_ID}-{TODO_ONE}"));
    rt.frame(DT);
    let todo = rt
        .state
        .shared_todo(OWNER_ID, TODO_ONE)
        .expect("shared todo")
        .clone();
    assert!(todo.done);
    assert!(todo.completed_ms.is_some());
    // Read-only shared to-do cannot be marked done.
    rt.click(&format!("shared-todo-check-{OWNER_ID}-{TODO_STANDALONE}"));
    rt.frame(DT);
    assert!(
        !rt.state
            .shared_todo(OWNER_ID, TODO_STANDALONE)
            .unwrap()
            .done
    );

    // Shared alarms appear under their own section with switches and owner badges.
    rt.click("nav-alarms");
    rt.frame(DT);
    assert!(rt.find("shared-alarm-section").is_some());
    assert!(
        rt.find(&format!("shared-alarm-group-{OWNER_ID}-{ALARM_GROUP}"))
            .is_some()
    );
    assert!(
        rt.find(&format!("shared-alarm-row-{OWNER_ID}-{ALARM_ONE}"))
            .is_some()
    );
    assert!(
        rt.find(&format!("shared-alarm-row-{OWNER_ID}-{ALARM_STANDALONE}"))
            .is_some()
    );
    assert!(has_text(&mut rt, "From Alex Morgan"));
    rt.click(&format!("shared-alarm-switch-{OWNER_ID}-{ALARM_ONE}"));
    rt.frame(DT);
    assert!(!rt.state.shared_alarm(OWNER_ID, ALARM_ONE).unwrap().enabled);
    rt.update(|s, _tx| {
        s.toggle_shared_alarm(
            &sol::sync::SharedAlarmKey {
                owner_user_id: OWNER_ID,
                alarm_id: ALARM_STANDALONE.into(),
            },
            true,
        )
    });
    rt.frame(DT);
    assert!(
        rt.state
            .shared_alarm(OWNER_ID, ALARM_STANDALONE)
            .unwrap()
            .enabled
    );
}

#[test]
fn shared_todo_reminders_fire_once_per_instant() {
    let now = sol::model::demo_now_ms();
    let mut state = State::demo_at(now);
    state.store.todos.clear();
    state.store.settings.todo_reminders = true;
    shared_workspace(&mut state, now);
    if let Some(todo) = state
        .shared
        .workspace
        .with_me
        .todos
        .iter_mut()
        .find(|todo| todo.todo_id == TODO_ONE)
    {
        todo.remind_ms = Some(now - 1_000);
    }
    let mut rt = start(state);
    rt.frame(DT);
    let key = sol::sync::SharedTodoKey {
        owner_user_id: OWNER_ID,
        todo_id: TODO_ONE.into(),
    };
    assert_eq!(
        rt.state.shared.shared_reminded.get(&key),
        Some(&(now - 1_000))
    );
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(message, _)| message.contains("Reminder: Buy milk"))
    );
    // Clear the toast; a second poll must not repeat the same reminder.
    rt.state.toast = None;
    rt.frame(DT);
    assert!(rt.state.toast.is_none());
}

#[test]
fn share_dialogs_open_for_todos_and_alarms_with_alarm_permissions_fixed() {
    let now = sol::model::demo_now_ms();
    let mut state = State::demo_at(now);
    state.sync.backend_override = Some("http://127.0.0.1:9".into());
    state.sync.data.session = Some(Session {
        token: "test-token".into(),
        expires_at: "2099-01-01T00:00:00Z".into(),
        user: AccountProfile {
            id: 2,
            name: "Riley Reader".into(),
            email: "riley@example.com".into(),
            avatar_url: None,
        },
    });
    let todo_id = state.store.todos.first().map(|todo| todo.id).unwrap();
    let alarm_id = state.store.alarms.first().map(|alarm| alarm.id).unwrap();
    state.section = Section::Todos;
    let mut rt = start(state);
    rt.frame(DT);
    rt.update(|s, tx| s.open_share_for_todo(todo_id, tx));
    rt.frame(DT);
    let dialog = rt.state.shared.dialog.as_ref().expect("to-do share dialog");
    assert_eq!(dialog.kind, ShareKind::Todo);
    assert_eq!(dialog.kind.as_str(), "todo");
    rt.click("share-close");
    rt.frame(DT);
    assert!(rt.state.shared.dialog.is_none());

    rt.update(|s, tx| s.open_share_for_alarm(alarm_id, tx));
    rt.frame(DT);
    let dialog = rt.state.shared.dialog.as_ref().expect("alarm share dialog");
    assert_eq!(dialog.kind, ShareKind::Alarm);
    assert_eq!(dialog.permission, "edit");
    assert!(rt.find("share-permission-alarm").is_some());
    assert!(rt.find("share-permission-picker").is_none());
    assert!(has_text(&mut rt, "Collaborative"));
    rt.click("share-close");
    rt.frame(DT);

    // Group share dialogs also open from their group Share buttons.
    let todo_group = rt.state.store.add_group(GroupKind::Todos, now, "Errands");
    rt.update(|s, tx| s.open_share_for_todo_group(todo_group, tx));
    rt.frame(DT);
    assert_eq!(
        rt.state.shared.dialog.as_ref().map(|dialog| dialog.kind),
        Some(ShareKind::TodoGroup)
    );
    rt.click("share-close");
    rt.frame(DT);
    let alarm_group = rt.state.store.add_group(GroupKind::Alarms, now, "Morning");
    rt.update(|s, tx| s.open_share_for_alarm_group(alarm_group, tx));
    rt.frame(DT);
    assert_eq!(
        rt.state.shared.dialog.as_ref().map(|dialog| dialog.kind),
        Some(ShareKind::AlarmGroup)
    );
    assert!(rt.find("share-permission-alarm").is_some());
}

#[test]
fn shared_alarm_editor_opens_with_shared_group_context() {
    let now = sol::model::demo_now_ms();
    let mut state = State::demo_at(now);
    shared_workspace(&mut state, now);
    state.section = Section::Alarms;
    let mut rt = start(state);
    rt.frame(DT);
    rt.click(&format!("shared-alarm-edit-{OWNER_ID}-{ALARM_ONE}"));
    rt.frame(DT);
    let editor = rt.state.alarm_editor.as_ref().expect("shared alarm editor");
    let shared = editor.shared.as_ref().expect("shared target");
    assert_eq!(shared.owner_user_id, OWNER_ID);
    assert_eq!(shared.alarm_id.as_deref(), Some(ALARM_ONE));
    assert_eq!(shared.group_id, ALARM_GROUP);
    assert_eq!(editor.label.text, "Wake up");
    assert!(rt.find("alarm-shared-group").is_some());
    assert!(has_text(&mut rt, "Morning · shared by Alex Morgan"));
    rt.click("alarm-cancel");
    rt.frame(DT);
    assert!(rt.state.alarm_editor.is_none());

    rt.update(|s, _tx| {
        let group = s
            .shared
            .workspace
            .with_me
            .alarm_groups
            .first()
            .cloned()
            .unwrap();
        s.open_new_alarm_in_shared_group(
            group.owner_user_id,
            group.owner_label(),
            group.group_id.clone(),
            group.name.clone(),
        );
    });
    rt.frame(DT);
    let editor = rt
        .state
        .alarm_editor
        .as_ref()
        .expect("new shared alarm editor");
    assert!(
        editor
            .shared
            .as_ref()
            .is_some_and(|shared| shared.alarm_id.is_none())
    );
    assert!(rt.find("alarm-shared-group").is_some());
}

#[test]
fn stale_shared_alarm_snooze_does_not_rerring_after_local_dismiss() {
    use chrono::Local;
    let now = sol::model::demo_now_ms();
    let mut state = State::demo_at(now);
    state.store.alarms.clear();
    state.shared.workspace_loaded = true;
    state.shared.next_workspace_fetch = Some(9999.0);
    state.shared.workspace.with_me.alarms = vec![SharedAlarm {
        owner_user_id: OWNER_ID,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@example.com".into(),
        alarm_id: ALARM_ONE.into(),
        group_id: None,
        shared_via_group: false,
        label: "Wake up".into(),
        hour: 7,
        minute: 0,
        priority: "high".into(),
        repeat: 127,
        once_date: None,
        monthly_day: None,
        enabled: true,
        snooze_until_ms: Some(now - 1_000),
        created_ms: now - 60_000,
        order: 0,
        permission: "edit".into(),
    }];
    let key = SharedAlarmKey {
        owner_user_id: OWNER_ID,
        alarm_id: ALARM_ONE.into(),
    };
    // Without a handled mark a stale past snooze would ring; after dismissal it must stay quiet.
    assert_eq!(state.shared_due_alarms(now, &Local).len(), 1);
    state.shared.shared_handled.insert(key.clone(), now);
    assert!(state.shared_due_alarms(now, &Local).is_empty());
    // A fresh snooze after the handled mark still rings when its time arrives.
    let later = now + 5 * 60 * 1000;
    state.shared.workspace.with_me.alarms[0].snooze_until_ms = Some(later);
    assert!(state.shared_due_alarms(now, &Local).is_empty());
    assert_eq!(state.shared_due_alarms(later, &Local).len(), 1);
}
