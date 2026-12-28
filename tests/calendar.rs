//! Headless integration tests for the native Calendar: views, event editor, ICS, reminders and shared events.

use rune::rune_json::Value;
use rune::{Env, Key, KeyEvent, Runtime, TextEdit};
use sol::app::{Section, State};
use sol::calendar;
use sol::calendar_ui::CalendarView;
use sol::entry;
use sol::model::{
    CalendarColor, CalendarEvent, CalendarRepeat, Repeat, local_date_of, local_datetime_ms,
    local_midnight_ms,
};
use sol::sharing::{ShareDialog, ShareKind};
use sol::sync::{AccountProfile, Session, ShareRecord, SharedEvent};

const DT: f64 = 1.0 / 60.0;
const SIZE: (f32, f32) = (1240.0, 800.0);

fn start(state: State) -> Runtime<State> {
    entry::headless_state(state).headless_runtime(SIZE, Env::new(true, 1.0))
}

fn local_ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
    local_datetime_ms(
        chrono::NaiveDate::from_ymd_opt(y, mo, d).unwrap(),
        h as u8,
        mi as u8,
    )
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for ch in text.chars() {
        rt.key(KeyEvent::from(Key::Text(ch.to_string())));
        rt.frame(DT);
    }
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

fn signed_in_fixture(mut state: State) -> State {
    state.sync.data.session = Some(Session {
        token: "test-token".into(),
        expires_at: "2099-01-01T00:00:00Z".into(),
        user: AccountProfile {
            id: 1,
            name: "Riley Reader".into(),
            email: "riley@example.com".into(),
            avatar_url: None,
        },
    });
    state
}

#[test]
fn calendar_month_upcoming_views_create_edit_delete_and_dated_items() {
    let mut state = State::demo();
    let today = sol::app::today_local(state.now_ms());
    let todo_id = state
        .store
        .todos
        .iter()
        .find(|todo| !todo.done)
        .map(|todo| todo.id)
        .unwrap();
    let todo_due = local_datetime_ms(today + chrono::Duration::days(2), 15, 0);
    state.store.todo_mut(todo_id).unwrap().due_ms = Some(todo_due);
    let alarm_id = state
        .store
        .alarms
        .iter()
        .find(|alarm| alarm.label == "Flight check-in opens")
        .map(|alarm| alarm.id)
        .unwrap();
    let alarm_date = today + chrono::Duration::days(3);
    let alarm_at = local_datetime_ms(alarm_date, 13, 0);
    {
        let alarm = state.store.alarm_mut(alarm_id).unwrap();
        alarm.once_date = Some(alarm_date);
        alarm.repeat = Repeat::NONE;
        alarm.hour = 13;
        alarm.minute = 0;
    }
    let mut rt = start(state);
    rt.frame(DT);

    rt.click("nav-calendar");
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Calendar);
    assert!(rt.find("calendar-view").is_some());
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "calendar-month-title").unwrap()),
        "Dec 2026"
    );
    assert!(by_key(&tree, "calendar-day-2026-12-25").is_some());

    let todo_key = format!(
        "calendar-chip-{}-todo-{todo_id}",
        local_date_of(todo_due).format("%Y-%m-%d")
    );
    let alarm_key = format!(
        "calendar-chip-{}-alarm-{alarm_id}-{alarm_at}",
        alarm_date.format("%Y-%m-%d")
    );
    assert!(
        rt.find(&todo_key).is_some(),
        "dated to-do chip should appear"
    );
    assert!(
        rt.find(&alarm_key).is_some(),
        "one-shot alarm chip should appear"
    );
    rt.click(&todo_key);
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Todos);
    assert_eq!(
        rt.state.todo_edit.as_ref().map(|(id, _)| *id),
        Some(todo_id)
    );
    rt.click("nav-calendar");
    rt.frame(DT);

    // New event validation, then a valid save.
    rt.click("calendar-new-event");
    rt.frame(DT);
    assert!(rt.find("event-editor").is_some());
    rt.click("event-save");
    rt.frame(DT);
    assert!(rt.find("event-editor-error").is_some());
    assert!(rt.state.calendar.editor.is_some());
    rt.click("event-title");
    rt.frame(DT);
    type_text(&mut rt, "Design review");
    rt.frame(DT);
    rt.state
        .calendar
        .editor
        .as_mut()
        .unwrap()
        .end_time
        .replace_text("08:30");
    rt.frame(DT);
    rt.click("event-save");
    rt.frame(DT);
    assert!(rt.state.calendar.editor.is_some());
    rt.state
        .calendar
        .editor
        .as_mut()
        .unwrap()
        .end_time
        .replace_text("10:30");
    rt.frame(DT);
    rt.click("event-save");
    rt.frame(DT);
    assert!(rt.state.calendar.editor.is_none());
    let event = rt
        .state
        .store
        .events
        .iter()
        .find(|event| event.title == "Design review")
        .cloned()
        .expect("event saved");
    assert_eq!(event.start_ms, local_ms(2026, 12, 25, 9, 0));
    assert_eq!(event.end_ms, local_ms(2026, 12, 25, 10, 30));
    assert!(!event.all_day);

    // Edit via the month chip: multi-day all-day event using date pickers, repeat + color.
    let chip_key = format!(
        "calendar-chip-2026-12-25-event-{}-{}",
        event.id, event.start_ms
    );
    assert!(rt.find(&chip_key).is_some(), "new event chip in month grid");
    rt.click(&chip_key);
    rt.frame(DT);
    assert!(rt.find("event-editor").is_some());
    rt.click("event-all-day");
    rt.frame(DT);
    rt.click("event-start-date");
    rt.frame(DT);
    assert!(rt.find("event-date-picker").is_some());
    rt.click("event-date-next");
    rt.frame(DT);
    assert_eq!(rt.state.calendar.date_picker.as_ref().unwrap().month, 1);
    rt.click("event-date-2026-12-31");
    rt.frame(DT);
    assert!(rt.find("event-date-picker").is_none());
    rt.click("event-end-date");
    rt.frame(DT);
    rt.click("event-date-2027-01-01");
    rt.frame(DT);
    rt.click("event-repeat");
    rt.frame(DT);
    rt.click("event-color-rose");
    rt.frame(DT);
    rt.click("event-save");
    rt.frame(DT);
    let event = rt.state.store.event(event.id).cloned().unwrap();
    assert!(event.all_day);
    assert_eq!(
        local_date_of(event.start_ms),
        chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
    );
    assert_eq!(
        local_date_of(event.end_ms),
        chrono::NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
    );
    assert_eq!(event.repeat, CalendarRepeat::Daily);
    assert_eq!(event.color, CalendarColor::Rose);
    let dec31_key = format!(
        "calendar-chip-2026-12-31-event-{}-{}",
        event.id, event.start_ms
    );
    assert!(
        rt.find(&dec31_key).is_some(),
        "all-day event appears on its start day"
    );
    rt.click("calendar-next");
    rt.frame(DT);
    assert_eq!(
        name_of(by_key(&rt.accessibility_json(), "calendar-month-title").unwrap()),
        "Jan 2027"
    );
    let jan1 = local_midnight_ms(chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
    let jan1_key = format!("calendar-chip-2027-01-01-event-{}-{jan1}", event.id);
    assert!(
        rt.find(&jan1_key).is_some(),
        "repeating event chips into January"
    );
    rt.click(&jan1_key);
    rt.frame(DT);
    rt.click("event-delete");
    rt.frame(DT);
    assert!(rt.find("event-scope").is_some());
    assert!(rt.state.store.event(event.id).is_some());
    rt.click("event-scope-all");
    rt.frame(DT);
    assert!(rt.state.store.event(event.id).is_none());

    // Create from a day cell plus button, then Upcoming view.
    rt.click("calendar-today");
    rt.frame(DT);
    rt.click("calendar-day-add-2026-12-26");
    rt.frame(DT);
    assert_eq!(
        rt.state.calendar.editor.as_ref().unwrap().start_date,
        chrono::NaiveDate::from_ymd_opt(2026, 12, 26).unwrap()
    );
    rt.click("event-title");
    rt.frame(DT);
    type_text(&mut rt, "Coffee with Sam");
    rt.click("event-save");
    rt.frame(DT);
    assert!(
        rt.state
            .store
            .events
            .iter()
            .any(|event| event.title == "Coffee with Sam")
    );
    rt.click("calendar-view-upcoming");
    rt.frame(DT);
    assert_eq!(rt.state.calendar.view, CalendarView::Upcoming);
    assert!(rt.find("calendar-upcoming").is_some());
    assert!(has_text(&mut rt, "Coffee with Sam"));
    assert!(has_text(&mut rt, "Tomorrow · Saturday, December 26, 2026"));
    assert!(has_text(&mut rt, "Flight check-in opens"));
    assert!(has_text(&mut rt, "priority"));

    rt.click("calendar-view-month");
    rt.frame(DT);
    rt.click("calendar-day-open-2026-12-27");
    rt.frame(DT);
    assert!(rt.find("calendar-day-overlay").is_some());
    assert!(rt.find("calendar-day-add").is_some());
    rt.click("calendar-day-close");
    rt.frame(DT);
    assert!(rt.find("calendar-day-overlay").is_none());
}

#[test]
fn calendar_ics_roundtrip_and_reminders_fire_once() {
    let now = local_ms(2026, 12, 28, 9, 50);
    let ics = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:test-1@example\r\nDTSTART:20261230T130000Z\r\nDTEND:20261230T140000Z\r\nSUMMARY:Imported planning\r\nDESCRIPTION:Line one\\nLine two\r\nLOCATION:Room 4\r\nRRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let mut state = State::demo_at(now);
    let imported = state.import_calendar_text(ics, now).expect("ics imports");
    assert_eq!(imported, 1);
    let event = state
        .store
        .events
        .iter()
        .find(|event| event.title == "Imported planning")
        .cloned()
        .unwrap();
    assert_eq!(event.notes, "Line one\nLine two");
    assert_eq!(event.location, "Room 4");
    assert_eq!(event.repeat, CalendarRepeat::Weekly);
    let exported = calendar::export_ics(&[event], now);
    assert!(exported.contains("SUMMARY:Imported planning"));
    assert!(exported.contains("RRULE:FREQ=WEEKLY"));
    assert!(exported.contains("CATEGORIES:Blue"));

    let event_start = local_ms(2026, 12, 28, 10, 0);
    let reminder_id = state.store.add_event(CalendarEvent {
        id: 0,
        title: "Reminder check".into(),
        notes: String::new(),
        location: String::new(),
        start_ms: event_start,
        end_ms: event_start + 3_600_000,
        all_day: false,
        repeat: CalendarRepeat::None,
        reminder_offset_min: Some(10),
        color: CalendarColor::Amber,
        created_ms: now,
        updated_ms: now,
        reminded_for_ms: None,
        excluded_ms: Vec::new(),
    });
    state.toast = None;
    let mut rt = start(state);
    rt.frame(DT);
    assert_eq!(
        rt.state.store.event(reminder_id).unwrap().reminded_for_ms,
        Some(event_start)
    );
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(message, _)| message.contains("Reminder check"))
    );
    rt.state.toast = None;
    rt.frame(DT);
    assert!(
        rt.state.toast.is_none(),
        "same occurrence must not remind twice"
    );
}

#[test]
fn calendar_shared_event_viewer_and_event_share_dialog_are_read_only() {
    let mut state = signed_in_fixture(State::demo());
    state.shared.workspace_loaded = true;
    state.shared.next_workspace_fetch = Some(9999.0);
    let shared_start = local_ms(2026, 12, 25, 11, 0);
    let shared = SharedEvent {
        owner_user_id: 9,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@example.com".into(),
        event_id: "remote-shared-event".into(),
        title: "Alex planning".into(),
        notes: "Bring the launch notes.".into(),
        location: "Studio room".into(),
        start_ms: shared_start,
        end_ms: shared_start + 3_600_000,
        all_day: false,
        repeat: "none".into(),
        color: "rose".into(),
        reminder_offset_min: Some(10),
        permission: "read".into(),
    };
    state.shared.workspace.with_me.events.push(shared.clone());
    let own_id = state.store.add_event(CalendarEvent {
        id: 0,
        title: "Design review".into(),
        notes: String::new(),
        location: String::new(),
        start_ms: local_ms(2026, 12, 25, 15, 0),
        end_ms: local_ms(2026, 12, 25, 16, 0),
        all_day: false,
        repeat: CalendarRepeat::None,
        reminder_offset_min: Some(10),
        color: CalendarColor::Blue,
        created_ms: 1,
        updated_ms: 1,
        reminded_for_ms: None,
        excluded_ms: Vec::new(),
    });
    state
        .sync
        .data
        .workspace
        .mappings
        .insert("calendar_event:remote-own-event".into(), own_id);
    let mut rt = start(state);
    rt.frame(DT);
    rt.click("nav-calendar");
    rt.frame(DT);
    let shared_key = format!(
        "calendar-chip-2026-12-25-shared-{}-{}",
        shared.event_id, shared.start_ms
    );
    assert!(
        rt.find(&shared_key).is_some(),
        "shared event appears on the month grid"
    );
    rt.click("shared-event-9-remote-shared-event");
    rt.frame(DT);
    assert!(rt.find("shared-event-view").is_some());
    assert!(has_text(&mut rt, "Alex planning"));
    assert!(has_text(&mut rt, "Shared by Alex Morgan"));
    assert!(has_text(&mut rt, "View only on your calendar"));
    rt.click("shared-event-close");
    rt.frame(DT);
    assert!(rt.find("shared-event-view").is_none());

    // Event owner Share dialog is view-only: no edit/delete permission choices.
    let share = ShareRecord {
        id: 42,
        kind: "event".into(),
        resource_id: "remote-own-event".into(),
        email: "sam@example.com".into(),
        name: Some("Sam Rivera".into()),
        linked: true,
        status: "accepted".into(),
        permission: "read".into(),
    };
    rt.update(|s, tx| {
        s.shared.dialog = Some(ShareDialog {
            kind: ShareKind::Event,
            local_id: own_id,
            resource_id: "remote-own-event".into(),
            title: "Design review".into(),
            query: TextEdit::default(),
            selected_user: None,
            suggestions: Vec::new(),
            searching: false,
            search_error: None,
            shares: vec![share],
            permission: "read".into(),
            loading: false,
            loaded: true,
            submitting: false,
            removing: None,
            permission_pending: None,
            error: None,
            notice: None,
        });
        tx.instant();
    });
    rt.frame(DT);
    assert!(rt.find("share-dialog").is_some());
    assert!(has_text(&mut rt, "Shared calendar events are view only"));
    assert!(rt.find("share-permission-event").is_some());
    assert!(rt.find("share-perm-edit").is_none());
    rt.click("share-permission-42");
    rt.frame(DT);
    assert_eq!(
        rt.state.shared.dialog.as_ref().unwrap().shares[0].permission,
        "read"
    );
    rt.click("share-done");
    rt.frame(DT);
    assert!(rt.find("share-dialog").is_none());
}

#[test]
fn calendar_time_inputs_shape_and_validate_like_alarm_and_todo_fields() {
    let mut rt = start(State::demo());
    rt.frame(DT);
    rt.click("nav-calendar");
    rt.frame(DT);
    rt.click("calendar-new-event");
    rt.frame(DT);
    rt.click("event-title");
    rt.frame(DT);
    type_text(&mut rt, "Guardrails");
    rt.click("event-start-time");
    rt.frame(DT);

    let clear_start = |rt: &mut Runtime<State>| {
        rt.update(|s, tx| {
            s.calendar
                .editor
                .as_mut()
                .unwrap()
                .start_time
                .replace_text("");
            tx.instant();
        });
        rt.frame(DT);
    };
    let start_text = |rt: &Runtime<State>| {
        rt.state
            .calendar
            .editor
            .as_ref()
            .unwrap()
            .start_time
            .text
            .clone()
    };

    // Overlong digits become a shaped 24-hour time, letters/symbols are ignored.
    clear_start(&mut rt);
    type_text(&mut rt, "11564");
    rt.frame(DT);
    assert_eq!(start_text(&rt), "11:56");
    clear_start(&mut rt);
    type_text(&mut rt, "90000");
    rt.frame(DT);
    assert_eq!(start_text(&rt), "9:00");
    clear_start(&mut rt);
    type_text(&mut rt, "ab12cd:3x0!");
    rt.frame(DT);
    assert_eq!(start_text(&rt), "12:30");

    // Out-of-range minute digits are rejected live and saving explains what to fix.
    clear_start(&mut rt);
    type_text(&mut rt, "09:7");
    rt.frame(DT);
    assert_eq!(start_text(&rt), "09:");
    assert!(sol::app::parse_time_hm(&start_text(&rt)).is_none());
    rt.click("event-save");
    rt.frame(DT);
    assert!(rt.state.calendar.editor.is_some());
    assert!(has_text(
        &mut rt,
        "Enter a start time between 00:00 and 23:59."
    ));
    // Completing the minutes clears the error.
    rt.click("event-start-time");
    rt.frame(DT);
    type_text(&mut rt, "45");
    rt.frame(DT);
    assert_eq!(start_text(&rt), "09:45");
    assert!(rt.state.calendar.editor.as_ref().unwrap().error.is_none());

    // End time gets the same shaping and validation.
    rt.click("event-end-time");
    rt.frame(DT);
    let clear_end = |rt: &mut Runtime<State>| {
        rt.update(|s, tx| {
            s.calendar
                .editor
                .as_mut()
                .unwrap()
                .end_time
                .replace_text("");
            tx.instant();
        });
        rt.frame(DT);
    };
    clear_end(&mut rt);
    type_text(&mut rt, "10:7");
    rt.frame(DT);
    let end_text = rt
        .state
        .calendar
        .editor
        .as_ref()
        .unwrap()
        .end_time
        .text
        .clone();
    assert_eq!(end_text, "10:");
    rt.click("event-save");
    rt.frame(DT);
    assert!(rt.state.calendar.editor.is_some());
    assert!(has_text(
        &mut rt,
        "Enter an end time between 00:00 and 23:59."
    ));
    rt.click("event-end-time");
    rt.frame(DT);
    type_text(&mut rt, "30");
    rt.frame(DT);
    rt.click("event-save");
    rt.frame(DT);
    assert!(rt.state.calendar.editor.is_none());
    let event = rt
        .state
        .store
        .events
        .iter()
        .find(|event| event.title == "Guardrails")
        .cloned()
        .expect("event saved after guarded time entry");
    assert_eq!(event.start_ms, local_ms(2026, 12, 25, 9, 45));
    assert_eq!(event.end_ms, local_ms(2026, 12, 25, 10, 30));
}

#[test]
fn calendar_drag_drop_and_repeat_scope_edit_move_delete() {
    let now = local_ms(2026, 12, 25, 8, 0);
    let mut state = State::demo_at(now);
    for alarm in &mut state.store.alarms {
        alarm.enabled = false;
    }
    let dec25 = chrono::NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
    let dec26 = chrono::NaiveDate::from_ymd_opt(2026, 12, 26).unwrap();
    let dec27 = chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
    let dec28 = chrono::NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let dec29 = chrono::NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
    let single_start = local_ms(2026, 12, 25, 10, 0);
    let single_end = local_ms(2026, 12, 25, 11, 0);
    let single_id = state.store.add_event(CalendarEvent {
        id: 0,
        title: "One-off".into(),
        notes: String::new(),
        location: String::new(),
        start_ms: single_start,
        end_ms: single_end,
        all_day: false,
        repeat: CalendarRepeat::None,
        reminder_offset_min: None,
        color: CalendarColor::Blue,
        created_ms: now,
        updated_ms: now,
        reminded_for_ms: None,
        excluded_ms: Vec::new(),
    });
    let all_day_start = local_midnight_ms(dec25);
    let all_day_end = local_midnight_ms(dec26);
    let all_day_id = state.store.add_event(CalendarEvent {
        id: 0,
        title: "Offsite".into(),
        notes: String::new(),
        location: String::new(),
        start_ms: all_day_start,
        end_ms: all_day_end,
        all_day: true,
        repeat: CalendarRepeat::None,
        reminder_offset_min: None,
        color: CalendarColor::Green,
        created_ms: now,
        updated_ms: now,
        reminded_for_ms: None,
        excluded_ms: Vec::new(),
    });
    let weekly_start = local_ms(2026, 12, 25, 14, 0);
    let weekly_end = local_ms(2026, 12, 25, 15, 0);
    let weekly_id = state.store.add_event(CalendarEvent {
        id: 0,
        title: "Weekly sync".into(),
        notes: String::new(),
        location: String::new(),
        start_ms: weekly_start,
        end_ms: weekly_end,
        all_day: false,
        repeat: CalendarRepeat::Weekly,
        reminder_offset_min: None,
        color: CalendarColor::Violet,
        created_ms: now,
        updated_ms: now,
        reminded_for_ms: None,
        excluded_ms: Vec::new(),
    });

    let mut rt = start(state);
    rt.frame(DT);
    rt.click("nav-calendar");
    rt.frame(DT);

    let drag = |rt: &mut Runtime<State>, from: &str, to: &str| {
        let (sx, sy) = rt
            .find(from)
            .unwrap_or_else(|| panic!("missing drag source {from}"));
        rt.pointer_down(sx, sy);
        rt.pointer_move(sx + 14.0, sy + 14.0);
        rt.frame(DT);
        assert!(rt.is_app_dragging(), "drag from {from} should start");
        let (tx, ty) = rt
            .find(to)
            .unwrap_or_else(|| panic!("missing drop target {to}"));
        rt.pointer_move(tx, ty + 16.0);
        rt.frame(DT);
        rt.pointer_up(tx, ty + 16.0);
        rt.frame(DT);
        for _ in 0..12 {
            rt.frame(DT);
        }
        assert!(!rt.is_app_dragging());
        assert!(rt.state.calendar.dragging.is_none());
        assert!(rt.state.calendar.drop_date.is_none());
    };

    let single_chip = format!("calendar-chip-2026-12-25-event-{single_id}-{single_start}");
    let all_day_chip = format!("calendar-chip-2026-12-25-event-{all_day_id}-{all_day_start}");
    let weekly_chip = format!("calendar-chip-2026-12-25-event-{weekly_id}-{weekly_start}");

    // Drag a one-off event two days later: local time is kept and hover highlights the day.
    let (sx, sy) = rt.find(&single_chip).expect("single chip");
    rt.pointer_down(sx, sy);
    rt.pointer_move(sx + 14.0, sy + 14.0);
    rt.frame(DT);
    assert!(rt.is_app_dragging());
    let (tx, ty) = rt.find("calendar-day-2026-12-27").expect("target day");
    rt.pointer_move(tx, ty + 16.0);
    rt.frame(DT);
    assert_eq!(rt.state.calendar.drop_date, Some(dec27));
    rt.pointer_up(tx, ty + 16.0);
    rt.frame(DT);
    let moved = rt.state.store.event(single_id).cloned().unwrap();
    assert_eq!(local_date_of(moved.start_ms), dec27);
    assert_eq!(moved.start_ms, local_ms(2026, 12, 27, 10, 0));
    assert_eq!(moved.end_ms, local_ms(2026, 12, 27, 11, 0));
    assert!(rt.find("toast-undo").is_some());
    rt.click("toast-undo");
    rt.frame(DT);
    assert_eq!(
        rt.state.store.event(single_id).unwrap().start_ms,
        single_start
    );

    // Drag an all-day event, keeping it all-day.
    drag(&mut rt, &all_day_chip, "calendar-day-2026-12-28");
    let moved = rt.state.store.event(all_day_id).cloned().unwrap();
    assert!(moved.all_day);
    assert_eq!(local_date_of(moved.start_ms), dec28);
    assert_eq!(local_date_of(moved.end_ms), dec29);

    // Dragging a repeating occurrence asks for scope; cancel leaves the series alone.
    drag(&mut rt, &weekly_chip, "calendar-day-2026-12-26");
    assert!(rt.find("event-scope").is_some());
    assert_eq!(
        rt.state.calendar.scope_prompt.map(|prompt| prompt.action),
        Some(sol::calendar_ui::EventScopeAction::Move)
    );
    rt.click("event-scope-cancel");
    rt.frame(DT);
    assert_eq!(
        rt.state.store.event(weekly_id).unwrap().excluded_ms,
        Vec::<i64>::new()
    );
    assert_eq!(
        rt.state
            .store
            .events
            .iter()
            .filter(|e| e.title == "Weekly sync")
            .count(),
        1
    );

    // Choosing "This occurrence" splits the dragged occurrence into a standalone event.
    drag(&mut rt, &weekly_chip, "calendar-day-2026-12-26");
    rt.click("event-scope-occurrence");
    rt.frame(DT);
    let series = rt.state.store.event(weekly_id).cloned().unwrap();
    assert_eq!(series.excluded_ms, vec![weekly_start]);
    assert_eq!(series.repeat, CalendarRepeat::Weekly);
    let standalone: Vec<_> = rt
        .state
        .store
        .events
        .iter()
        .filter(|event| event.title == "Weekly sync")
        .collect();
    assert_eq!(standalone.len(), 2);
    let moved_once = standalone
        .iter()
        .find(|event| event.id != weekly_id)
        .expect("standalone occurrence event");
    assert_eq!(moved_once.repeat, CalendarRepeat::None);
    assert_eq!(moved_once.start_ms, local_ms(2026, 12, 26, 14, 0));
    assert!(
        rt.find(&format!(
            "calendar-chip-2026-12-26-event-{}-{}",
            moved_once.id, moved_once.start_ms
        ))
        .is_some()
    );
    // Undo restores the untouched series and removes the split event.
    rt.click("toast-undo");
    rt.frame(DT);
    assert_eq!(
        rt.state
            .store
            .events
            .iter()
            .filter(|e| e.title == "Weekly sync")
            .count(),
        1
    );
    assert!(
        rt.state
            .store
            .event(weekly_id)
            .unwrap()
            .excluded_ms
            .is_empty()
    );

    // Saving an edit to the series updates every occurrence.
    rt.click(&weekly_chip);
    rt.frame(DT);
    rt.state
        .calendar
        .editor
        .as_mut()
        .unwrap()
        .title
        .replace_text("Weekly sync edited");
    rt.frame(DT);
    rt.click("event-save");
    rt.frame(DT);
    assert!(rt.find("event-scope").is_some());
    rt.click("event-scope-all");
    rt.frame(DT);
    assert_eq!(
        rt.state.store.event(weekly_id).unwrap().title,
        "Weekly sync edited"
    );

    // Saving an edit to one occurrence keeps the series and creates a one-off.
    let edited_chip = format!("calendar-chip-2026-12-25-event-{weekly_id}-{weekly_start}");
    rt.click(&edited_chip);
    rt.frame(DT);
    rt.state
        .calendar
        .editor
        .as_mut()
        .unwrap()
        .title
        .replace_text("Weekly one-off");
    rt.frame(DT);
    rt.click("event-save");
    rt.frame(DT);
    rt.click("event-scope-occurrence");
    rt.frame(DT);
    let series = rt.state.store.event(weekly_id).cloned().unwrap();
    assert_eq!(series.title, "Weekly sync edited");
    assert_eq!(series.excluded_ms, vec![weekly_start]);
    let one_off = rt
        .state
        .store
        .events
        .iter()
        .find(|event| event.title == "Weekly one-off")
        .cloned()
        .expect("edited occurrence saved standalone");
    assert_eq!(one_off.repeat, CalendarRepeat::None);
    assert_eq!(one_off.start_ms, weekly_start);

    // Deleting one occurrence adds an exclusion; undo clears it again.
    let daily_start = local_ms(2026, 12, 25, 16, 0);
    let daily_end = local_ms(2026, 12, 25, 16, 30);
    rt.update(|s, tx| {
        s.store.add_event(CalendarEvent {
            id: 0,
            title: "Daily standup".into(),
            notes: String::new(),
            location: String::new(),
            start_ms: daily_start,
            end_ms: daily_end,
            all_day: false,
            repeat: CalendarRepeat::Daily,
            reminder_offset_min: None,
            color: CalendarColor::Amber,
            created_ms: now,
            updated_ms: now,
            reminded_for_ms: None,
            excluded_ms: Vec::new(),
        });
        tx.instant();
    });
    rt.frame(DT);
    let daily_id = rt
        .state
        .store
        .events
        .iter()
        .find(|event| event.title == "Daily standup")
        .map(|event| event.id)
        .unwrap();
    let daily_chip = format!("calendar-chip-2026-12-25-event-{daily_id}-{daily_start}");
    rt.click(&daily_chip);
    rt.frame(DT);
    rt.click("event-delete");
    rt.frame(DT);
    assert!(rt.find("event-scope").is_some());
    rt.click("event-scope-occurrence");
    rt.frame(DT);
    let daily = rt.state.store.event(daily_id).cloned().unwrap();
    assert_eq!(daily.excluded_ms, vec![daily_start]);
    assert!(rt.find("toast-undo").is_some());
    rt.click("toast-undo");
    rt.frame(DT);
    assert!(
        rt.state
            .store
            .event(daily_id)
            .unwrap()
            .excluded_ms
            .is_empty()
    );

    // Reopen that occurrence and delete the whole series.
    rt.click(&daily_chip);
    rt.frame(DT);
    rt.click("event-delete");
    rt.frame(DT);
    rt.click("event-scope-all");
    rt.frame(DT);
    assert!(rt.state.store.event(daily_id).is_none());
}
