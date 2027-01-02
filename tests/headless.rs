//! End-to-end headless tests for Sol: real Rune runtime, real clicks and typing, real poll ticks.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use chrono::{Local, TimeZone};
use rune::rune_json::Value;
use rune::{CloseResponse, Env, Key, KeyEvent, Mods, Runtime, TrayItem};
use rune_notify::Click;
use sol::app::{ArrangeItem, GroupPick, Section, State, UpdatePhase};
use sol::entry;
use sol::model::{GroupKind, Priority, ThemePref, TodoFilter, TodoSort};
use sol::storage::Storage;
use sol::tray::TrayCommand;
use sol::updater;

const DT: f64 = 1.0 / 60.0;
const SIZE: (f32, f32) = (1240.0, 800.0);

fn start(state: State) -> Runtime<State> {
    entry::headless_state(state).headless_runtime(SIZE, Env::new(true, 1.0))
}

fn demo() -> Runtime<State> {
    start(State::demo())
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for ch in text.chars() {
        if ch == '\n' {
            rt.key(KeyEvent::from(Key::Enter));
        } else {
            rt.key(KeyEvent::from(Key::Text(ch.to_string())));
        }
        rt.frame(DT);
    }
}

fn press_enter(rt: &mut Runtime<State>) {
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(DT);
}

fn command(rt: &mut Runtime<State>, ch: char) {
    rt.key(KeyEvent {
        key: Key::Command(ch),
        mods: Mods::CMD,
    });
    rt.frame(DT);
}

fn command_shift(rt: &mut Runtime<State>, ch: char) {
    rt.key(KeyEvent {
        key: Key::Command(ch),
        mods: Mods::CMD | Mods::SHIFT,
    });
    rt.frame(DT);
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
    find_node(tree, &|n| n.get("key").and_then(Value::as_str) == Some(key))
}

fn has_state(node: &Value, state: &str) -> bool {
    node.get("states")
        .and_then(Value::as_array)
        .is_some_and(|states| states.iter().any(|s| s.as_str() == Some(state)))
}

fn name_of(node: &Value) -> &str {
    node.get("name").and_then(Value::as_str).unwrap_or("")
}

fn contains_text(node: &Value, needle: &str) -> bool {
    if name_of(node).contains(needle) {
        return true;
    }
    node.get("children")
        .and_then(Value::as_array)
        .is_some_and(|kids| kids.iter().any(|k| contains_text(k, needle)))
}

fn local_ms(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> i64 {
    Local
        .with_ymd_and_hms(y, mo, d, h, mi, s)
        .single()
        .expect("unambiguous local time")
        .timestamp_millis()
}

fn set_clock(rt: &mut Runtime<State>, ms: i64) {
    rt.update(|s, tx| {
        s.fixture_now_ms = Some(ms);
        tx.instant();
    });
    let _ = rt.frame(DT);
}

#[test]
fn navigation_shortcuts_and_accessible_names() {
    let mut rt = demo();
    rt.frame(0.0);
    assert_eq!(rt.state.section, Section::Notes);
    assert!(rt.find("note-title").is_some());

    let tree = rt.accessibility_json();
    let nav = by_key(&tree, "nav-notes").expect("nav-notes in a11y tree");
    assert_eq!(nav.get("role").and_then(Value::as_str), Some("button"));
    assert_eq!(name_of(nav), "Notes (5)");
    assert!(
        has_state(nav, "selected"),
        "active section should be selected"
    );
    assert_eq!(name_of(by_key(&tree, "note-title").unwrap()), "Page title");

    rt.click("nav-todos");
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Todos);
    assert!(rt.find("todo-input").is_some());
    assert!(rt.find("note-title").is_none());

    rt.click("nav-calendar");
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Calendar);
    assert!(rt.find("calendar-view").is_some());

    rt.click("nav-alarms");
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Alarms);
    assert!(rt.find("alarms-clock").is_some());

    command(&mut rt, '1');
    assert_eq!(rt.state.section, Section::Notes);
    command(&mut rt, '2');
    assert_eq!(rt.state.section, Section::Todos);
    command(&mut rt, '3');
    assert_eq!(rt.state.section, Section::Calendar);
    command(&mut rt, '4');
    assert_eq!(rt.state.section, Section::Alarms);
    command(&mut rt, '5');
    assert_eq!(rt.state.section, Section::Releases);

    // Cmd/Ctrl+N in Notes creates a page and focuses its title.
    command(&mut rt, '1');
    let before = rt.state.store.notes.len();
    command(&mut rt, 'n');
    rt.frame(DT);
    assert_eq!(rt.state.store.notes.len(), before + 1);
    assert_eq!(rt.state.section, Section::Notes);
    let new_id = rt.state.store.notes.last().unwrap().id;
    assert_eq!(rt.state.selected_note, Some(new_id));
    assert!(rt.find("note-title").is_some());
    type_text(&mut rt, "Fresh page");
    rt.frame(DT);
    assert_eq!(rt.state.store.note(new_id).unwrap().title, "Fresh page");
}

#[test]
fn notes_create_type_preview_pin_delete_search_and_edit() {
    let mut rt = demo();
    rt.frame(0.0);

    // Notes open in the formatted Preview by default; the raw editor is hidden until Edit.
    assert!(rt.state.note_preview, "notes open in Preview by default");
    assert!(rt.find("note-preview").is_some());
    assert!(rt.find("note-body").is_none());
    let tree = rt.accessibility_json();
    assert_eq!(name_of(by_key(&tree, "mode-preview").unwrap()), "Preview");
    assert!(has_state(
        by_key(&tree, "mode-preview").unwrap(),
        "selected"
    ));
    assert_eq!(name_of(by_key(&tree, "mode-write").unwrap()), "Edit");
    assert!(by_key(&tree, "preview-edit-hint").is_some());

    // Create a new page and type into it (focus lands on the title automatically; a brand-new
    // empty page opens in Edit so writing starts right away).
    let before = rt.state.store.notes.len();
    rt.click("new-note");
    rt.frame(DT);
    let id = rt.state.selected_note.expect("new note selected");
    assert!(!rt.state.note_preview, "a new empty page opens in Edit");
    assert!(rt.find("note-body").is_some());
    assert!(rt.find("note-format-bar").is_some());
    assert_eq!(rt.state.store.notes.len(), before + 1);
    assert_eq!(id, rt.state.store.notes.last().unwrap().id);

    type_text(&mut rt, "Grocery list");
    rt.frame(DT);
    assert_eq!(rt.state.store.note(id).unwrap().title, "Grocery list");

    rt.click("note-body");
    rt.frame(DT);
    type_text(&mut rt, "## Produce\n- [ ] apples\n- **fresh** bread");
    rt.frame(DT);
    let note = rt.state.store.note(id).unwrap().clone();
    assert_eq!(note.title, "Grocery list");
    assert_eq!(note.body, "## Produce\n- [ ] apples\n- **fresh** bread");

    // Preview renders the Markdown and hides the raw editor and formatting bar.
    rt.click("mode-preview");
    rt.frame(DT);
    assert!(rt.state.note_preview);
    assert!(rt.find("note-preview").is_some());
    assert!(rt.find("note-body").is_none());
    assert!(rt.find("note-format-bar").is_none());
    let tree = rt.accessibility_json();
    assert!(
        contains_text(&tree, "Produce"),
        "preview should show heading text"
    );
    assert!(
        contains_text(&tree, "fresh"),
        "preview should show inline bold text"
    );

    rt.click("mode-write");
    rt.frame(DT);
    assert!(!rt.state.note_preview);
    assert!(rt.find("note-body").is_some());

    // Pin puts the page at the top of the sidebar.
    rt.click("note-pin");
    rt.frame(DT);
    assert!(rt.state.store.note(id).unwrap().pinned);
    assert_eq!(rt.state.visible_notes()[0].id, id);

    // Delete the selected page: selection falls back to another page and its draft is gone.
    rt.click("note-delete");
    rt.frame(DT);
    assert!(rt.state.store.note(id).unwrap().is_trashed());
    assert!(!rt.state.note_drafts.contains_key(&id));
    assert!(rt.state.selected_note.is_some());
    assert_ne!(rt.state.selected_note, Some(id));

    // Search filters the sidebar by title and body.
    rt.click("note-search");
    rt.frame(DT);
    type_text(&mut rt, "kyoto");
    rt.frame(DT);
    assert_eq!(rt.state.visible_notes().len(), 1);
    assert_eq!(rt.state.visible_notes()[0].title, "Kyoto trip");
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "page-4").is_some());
    assert!(by_key(&tree, "page-1").is_none());

    // Clicking the filtered page opens it with its own draft loaded — in Preview by default.
    rt.click("page-4");
    rt.frame(DT);
    assert_eq!(rt.state.selected_note, Some(4));
    assert_eq!(rt.state.note_draft(4).unwrap().title.text, "Kyoto trip");
    assert!(rt.state.note_preview, "existing pages reopen in Preview");
    assert!(rt.find("note-preview").is_some());
    assert!(rt.find("note-body").is_none());

    // Editing an existing page updates the store, timestamp and word count.
    rt.click("mode-write");
    rt.frame(DT);
    assert!(rt.find("note-body").is_some());
    let old_updated = rt.state.store.note(4).unwrap().updated_ms;
    rt.update(|s, _| s.fixture_now_ms = Some(s.fixture_now_ms.unwrap() + 60_000));
    // Switching to Edit focused the body at the end, so typing lands there without another click.
    type_text(&mut rt, "Plan ");
    rt.frame(DT);
    let edited = rt.state.store.note(4).unwrap();
    assert!(
        edited.body.ends_with("Plan "),
        "typed text lands at the caret: {:?}",
        edited.body
    );
    assert_eq!(
        rt.state.note_search.text, "kyoto",
        "typing went to the body field, not the search box"
    );
    assert!(edited.updated_ms > old_updated);

    // Clearing the search brings all pages back.
    rt.update(|s, tx| {
        s.note_search.replace_text("");
        tx.instant();
    });
    rt.frame(DT);
    assert_eq!(rt.state.visible_notes().len(), rt.state.active_note_count());
}

#[test]
fn todos_priorities_sort_reorder_and_vanish_when_completed() {
    let mut rt = demo();
    rt.frame(0.0);
    rt.click("nav-todos");
    rt.frame(DT);

    let ids = |rt: &Runtime<State>| {
        rt.state
            .visible_todos()
            .iter()
            .map(|t| t.id)
            .collect::<Vec<_>>()
    };
    // Default view: Active tab, Priority sort. Completed seeds 8 and 11 are not shown.
    assert_eq!(rt.state.todo_filter, TodoFilter::Active);
    assert_eq!(rt.state.store.settings.todo_sort, TodoSort::Priority);
    assert_eq!(
        ids(&rt),
        vec![6, 7, 10, 12, 9],
        "Critical, High, Medium, Medium, Low"
    );
    assert!(
        rt.find("todo-row-8").is_none(),
        "completed to-dos are hidden from Active"
    );
    assert!(rt.find("todo-row-11").is_none());
    assert!(
        rt.find("todo-up-6").is_none(),
        "reorder buttons appear in Manual sort only"
    );

    let tree = rt.accessibility_json();
    let active_chip = by_key(&tree, "filter-active").expect("Active tab");
    assert_eq!(name_of(active_chip), "Active (5)");
    assert!(has_state(active_chip, "selected"));
    assert_eq!(
        name_of(by_key(&tree, "filter-completed").unwrap()),
        "Completed (2)"
    );
    assert!(has_state(
        by_key(&tree, "sort-priority").unwrap(),
        "selected"
    ));
    assert!(!has_state(
        by_key(&tree, "sort-manual").unwrap(),
        "selected"
    ));
    assert_eq!(
        name_of(by_key(&tree, "todo-priority-add").unwrap()),
        "New to-do priority: Medium. Click to change"
    );
    assert_eq!(
        name_of(by_key(&tree, "todo-priority-6").unwrap()),
        "Priority: Critical. Click to change"
    );
    assert_eq!(
        name_of(by_key(&tree, "todo-priority-9").unwrap()),
        "Priority: Low. Click to change"
    );
    assert!(
        by_key(&tree, "todo-check-8").is_none(),
        "completed rows are absent from the a11y tree"
    );

    // Add with a chosen priority: cycle the add-row pill Medium → High, then add "Water the plants".
    let before = rt.state.store.todos.len();
    rt.click("todo-priority-add");
    rt.frame(DT);
    assert_eq!(rt.state.todo_new_priority, Priority::High);
    rt.click("todo-input");
    rt.frame(DT);
    type_text(&mut rt, "Water the plants");
    rt.frame(DT);
    assert_eq!(rt.state.todo_new.text, "Water the plants");
    press_enter(&mut rt);
    assert_eq!(rt.state.store.todos.len(), before + 1);
    let added = rt.state.store.todos.last().unwrap();
    assert_eq!(added.title, "Water the plants");
    assert_eq!(added.priority, Priority::High);
    assert_eq!(added.id, 18);
    assert!(
        rt.state.todo_new.text.is_empty(),
        "input clears after adding"
    );
    assert_eq!(
        ids(&rt),
        vec![6, 7, 18, 10, 12, 9],
        "High task slots in after Critical, in store order"
    );

    // Next priority is Critical: focus returns to the input after adding, so type the next task.
    rt.click("todo-priority-add");
    rt.frame(DT);
    assert_eq!(rt.state.todo_new_priority, Priority::Critical);
    type_text(&mut rt, "Second task");
    press_enter(&mut rt);
    assert_eq!(rt.state.store.todos.len(), before + 2);
    assert_eq!(
        ids(&rt),
        vec![6, 19, 7, 18, 10, 12, 9],
        "Critical ties keep store order"
    );

    // Empty submits do nothing.
    rt.click("todo-input");
    press_enter(&mut rt);
    assert_eq!(rt.state.store.todos.len(), before + 2);

    // Clicking complete fades the row out of Active and moves it to Completed.
    rt.click("todo-check-18");
    rt.frame(DT);
    assert!(rt.state.store.todo(18).unwrap().done);
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "filter-active").unwrap()),
        "Active (6)"
    );
    assert_eq!(
        name_of(by_key(&tree, "filter-completed").unwrap()),
        "Completed (3)"
    );
    assert!(
        !ids(&rt).contains(&18),
        "completed to-do vanishes from Active immediately"
    );
    for _ in 0..30 {
        rt.frame(DT);
    }
    assert!(
        rt.find("todo-row-18").is_none(),
        "row unmounts after its fade-out"
    );
    assert!(by_key(&rt.accessibility_json(), "todo-check-18").is_none());

    // Completed tab holds all done items, sorted by priority (High, Medium, Low).
    rt.click("filter-completed");
    rt.frame(DT);
    assert_eq!(rt.state.todo_filter, TodoFilter::Completed);
    assert_eq!(ids(&rt), vec![18, 8, 11]);
    for _ in 0..30 {
        rt.frame(DT);
    }
    let tree = rt.accessibility_json();
    let check18 = by_key(&tree, "todo-check-18").expect("completed to-do appears under Completed");
    assert_eq!(name_of(check18), "Mark \"Water the plants\" as not done");
    assert!(has_state(check18, "checked"));
    assert!(rt.find("todo-row-18").is_some());

    // Un-ticking in Completed sends it back to Active (row vanishes from Completed).
    rt.click("todo-check-18");
    rt.frame(DT);
    assert!(!rt.state.store.todo(18).unwrap().done);
    for _ in 0..30 {
        rt.frame(DT);
    }
    assert!(!ids(&rt).contains(&18));
    assert!(rt.find("todo-row-18").is_none());

    // Back to Active: changing a row's priority with its pill re-sorts immediately.
    rt.click("filter-active");
    rt.frame(DT);
    assert_eq!(ids(&rt), vec![6, 19, 7, 18, 10, 12, 9]);
    rt.click("todo-priority-7"); // Book dentist appointment: High → Critical
    rt.frame(DT);
    assert_eq!(rt.state.store.todo(7).unwrap().priority, Priority::Critical);
    assert_eq!(
        ids(&rt),
        vec![6, 7, 19, 18, 10, 12, 9],
        "Critical tie keeps store order"
    );
    assert_eq!(
        name_of(by_key(&rt.accessibility_json(), "todo-priority-7").unwrap()),
        "Priority: Critical. Click to change"
    );

    // Manual sort follows the store order and shows up/down buttons.
    rt.click("sort-manual");
    rt.frame(DT);
    assert_eq!(rt.state.store.settings.todo_sort, TodoSort::Manual);
    assert_eq!(ids(&rt), vec![6, 7, 9, 10, 12, 18, 19]);
    assert!(rt.find("todo-up-6").is_some());
    assert!(rt.find("todo-down-6").is_some());
    rt.click("todo-down-6");
    rt.frame(DT);
    assert_eq!(ids(&rt), vec![7, 6, 9, 10, 12, 18, 19]);
    rt.click("todo-up-18");
    rt.frame(DT);
    assert_eq!(ids(&rt), vec![7, 6, 9, 10, 18, 12, 19]);
    let tree = rt.accessibility_json();
    assert!(has_state(by_key(&tree, "sort-manual").unwrap(), "selected"));
    assert!(!has_state(
        by_key(&tree, "sort-priority").unwrap(),
        "selected"
    ));

    // Inline edit: type into the draft, poll syncs it, Return commits and closes the editor.
    rt.click("todo-edit-btn-19");
    rt.frame(DT);
    assert!(
        rt.state
            .todo_edit
            .as_ref()
            .is_some_and(|(eid, _)| *eid == 19)
    );
    rt.update(|s, _| {
        s.todo_edit
            .as_mut()
            .unwrap()
            .1
            .replace_text("Edited second task");
    });
    rt.frame(DT);
    assert_eq!(rt.state.store.todo(19).unwrap().title, "Edited second task");
    press_enter(&mut rt);
    assert!(rt.state.todo_edit.is_none());
    assert_eq!(rt.state.store.todo(19).unwrap().title, "Edited second task");

    // Delete one row.
    rt.click("todo-delete-19");
    rt.frame(DT);
    assert!(rt.state.store.todo(19).is_none());

    // Clear completed removes the remaining done items; the Completed tab shows its empty state.
    assert_eq!(rt.state.store.completed_todo_count(), 2);
    rt.click("clear-completed");
    rt.frame(DT);
    assert_eq!(rt.state.store.completed_todo_count(), 0);
    assert_eq!(
        rt.state.store.active_todo_count(),
        rt.state.store.todos.len()
    );
    rt.click("filter-completed");
    rt.frame(DT);
    assert!(rt.state.visible_todos().is_empty());
    for _ in 0..30 {
        rt.frame(DT);
    }
    assert!(
        rt.find("todo-empty-filter").is_some(),
        "empty Completed state should render"
    );
}

#[test]
fn time_fields_guard_typed_input_against_overlong_and_invalid_times() {
    let mut rt = demo();
    rt.frame(0.0);
    rt.click("nav-alarms");
    rt.frame(DT);
    rt.click("new-alarm");
    rt.frame(DT);
    rt.click("alarm-time");
    rt.frame(DT);
    let clear_alarm_time = |rt: &mut Runtime<State>| {
        rt.update(|s, tx| {
            s.alarm_editor.as_mut().unwrap().time_buf.replace_text("");
            tx.instant();
        });
        rt.frame(DT);
    };

    // Overlong digits are shaped into a valid 24-hour time instead of overflowing the field.
    clear_alarm_time(&mut rt);
    type_text(&mut rt, "11564");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().time_buf.text,
        "11:56"
    );
    let tree = rt.accessibility_json();
    assert_eq!(
        by_key(&tree, "alarm-time-wheel-hour")
            .and_then(|n| n.get("value"))
            .and_then(Value::as_str),
        Some("11")
    );
    assert_eq!(
        by_key(&tree, "alarm-time-wheel-minute")
            .and_then(|n| n.get("value"))
            .and_then(Value::as_str),
        Some("56")
    );
    clear_alarm_time(&mut rt);
    type_text(&mut rt, "90000");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().time_buf.text,
        "9:00"
    );

    // Letters, spaces and symbols are ignored; digits and the colon survive.
    clear_alarm_time(&mut rt);
    type_text(&mut rt, "ab12cd:3x0!");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().time_buf.text,
        "12:30"
    );

    // Out-of-range minute tens are ignored while typing, leaving a visibly incomplete `09:`.
    clear_alarm_time(&mut rt);
    type_text(&mut rt, "09:7");
    rt.frame(DT);
    let text = rt
        .state
        .alarm_editor
        .as_ref()
        .unwrap()
        .time_buf
        .text
        .clone();
    assert_eq!(text, "09:");
    assert!(sol::app::parse_time_hm(&text).is_none());
    rt.click("alarm-save");
    rt.frame(DT);
    assert!(rt.state.alarm_editor.is_some());
    assert!(contains_text(
        &rt.accessibility_json(),
        "Enter a time between 00:00 and 23:59."
    ));
    // Completing the minutes clears the error and allows saving.
    rt.click("alarm-time");
    rt.frame(DT);
    type_text(&mut rt, "45");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().time_buf.text,
        "09:45"
    );
    assert!(rt.state.alarm_editor.as_ref().unwrap().error.is_none());
    rt.click("alarm-cancel");
    rt.frame(DT);

    // Schedule time: extra digits are shaped, invalid digit rejected, live hint explains the format.
    rt.click("nav-todos");
    rt.frame(DT);
    rt.click("todo-schedule-add");
    rt.frame(DT);
    rt.click("schedule-time");
    rt.frame(DT);
    let clear_schedule_time = |rt: &mut Runtime<State>| {
        rt.update(|s, tx| {
            s.todo_schedule.as_mut().unwrap().time_buf.replace_text("");
            tx.instant();
        });
        rt.frame(DT);
    };
    clear_schedule_time(&mut rt);
    type_text(&mut rt, "90000");
    rt.frame(DT);
    assert_eq!(
        sol::app::parse_time_hm(&rt.state.todo_schedule.as_ref().unwrap().time_buf.text),
        Some((9, 0))
    );
    clear_schedule_time(&mut rt);
    type_text(&mut rt, "09:7");
    rt.frame(DT);
    assert_eq!(
        rt.state.todo_schedule.as_ref().unwrap().time_buf.text,
        "09:"
    );
    assert!(contains_text(
        &rt.accessibility_json(),
        "Use 24-hour HH:MM, like 09:30."
    ));
    type_text(&mut rt, "45");
    rt.frame(DT);
    assert_eq!(
        rt.state.todo_schedule.as_ref().unwrap().time_buf.text,
        "09:45"
    );
    assert!(contains_text(
        &rt.accessibility_json(),
        "Optional — leave blank for 09:00. A reminder needs a time."
    ));
    rt.click("schedule-cancel");
    rt.frame(DT);
}

#[test]
fn monthly_alarm_editor_sets_steppers_and_saves() {
    let mut rt = demo();
    rt.frame(0.0);
    rt.click("nav-alarms");
    rt.frame(DT);
    rt.click("new-alarm");
    rt.frame(DT);

    rt.click("repeat-monthly");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().monthly_day,
        Some(25)
    );
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "alarm-monthly").is_some());
    assert!(
        by_key(&tree, "day-mon").is_none(),
        "day chips hide in monthly mode"
    );
    assert!(contains_text(&tree, "Repeats monthly on the 25th"));
    assert!(has_state(
        by_key(&tree, "repeat-monthly").unwrap(),
        "selected"
    ));

    // Changing the date while Monthly is active follows that date's day-of-month.
    rt.click("alarm-date");
    rt.frame(DT);
    rt.click("calendar-day-2026-12-28");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().monthly_day,
        Some(28)
    );
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().date,
        chrono::NaiveDate::from_ymd_opt(2026, 12, 28).unwrap()
    );
    rt.click("repeat-last-day");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().monthly_day,
        Some(31)
    );
    assert!(contains_text(
        &rt.accessibility_json(),
        "shorter months ring on their last day"
    ));
    rt.click("alarm-monthly-prev");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().monthly_day,
        Some(30)
    );
    rt.click("alarm-monthly-next");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().monthly_day,
        Some(31)
    );

    rt.update(|s, tx| {
        let ed = s.alarm_editor.as_mut().unwrap();
        ed.time_buf.replace_text("09:00");
        ed.label.replace_text("Pay rent");
        tx.instant();
    });
    rt.click("priority-high");
    rt.frame(DT);
    rt.click("alarm-save");
    rt.frame(DT);
    assert!(rt.state.alarm_editor.is_none());
    let saved = rt.state.store.alarms.last().unwrap().clone();
    assert_eq!(saved.label, "Pay rent");
    assert_eq!(saved.monthly_day, Some(31));
    assert!(saved.repeat.once() && saved.is_monthly() && !saved.is_once());
    assert_eq!(
        saved.once_date,
        Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 28).unwrap())
    );
    assert!(contains_text(
        &rt.accessibility_json(),
        "Monthly on the 31st"
    ));

    // Editing shows the monthly controls; switching to Once hides them, and Monthly returns.
    rt.click(&format!("alarm-edit-{}", saved.id));
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().monthly_day,
        Some(31)
    );
    rt.click("repeat-once");
    rt.frame(DT);
    assert_eq!(rt.state.alarm_editor.as_ref().unwrap().monthly_day, None);
    assert!(rt.find("day-mon").is_none(), "Once hides weekday chips");
    rt.click("repeat-weekly");
    rt.frame(DT);
    assert!(
        rt.state
            .alarm_editor
            .as_ref()
            .unwrap()
            .repeat
            .has(chrono::Weekday::Mon)
    );
    assert!(rt.find("day-mon").is_some());
    rt.click("repeat-monthly");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().monthly_day,
        Some(28)
    );
    rt.click("repeat-last-day");
    rt.frame(DT);
    rt.click("alarm-save");
    rt.frame(DT);
    assert_eq!(
        rt.state.store.alarm(saved.id).unwrap().monthly_day,
        Some(31)
    );
}

#[test]
fn alarm_editor_creates_edits_validates_and_lists_alarms() {
    let mut rt = demo();
    rt.frame(0.0);
    rt.click("nav-alarms");
    rt.frame(DT);
    let before = rt.state.store.alarms.len();

    rt.click("new-alarm");
    rt.frame(DT);
    let ed = rt.state.alarm_editor.as_ref().expect("editor open");
    assert!(ed.id.is_none());
    assert_eq!(
        ed.time_buf.text, "08:35",
        "default is +5 min rounded up to 5 minutes"
    );
    let tree = rt.accessibility_json();
    let dialog = by_key(&tree, "alarm-editor").expect("editor dialog in a11y tree");
    assert!(has_state(dialog, "modal"));
    assert_eq!(
        name_of(by_key(&tree, "alarm-time").unwrap()),
        "Alarm time, 24-hour HH:MM"
    );

    // Tactile Hour / Minute dials: keyboard Down steps forward, Up steps back, and both stay
    // mirrored with the typed field.
    rt.click("alarm-time-wheel-hour");
    rt.frame(DT);
    rt.key(KeyEvent::from(Key::Down));
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().time_buf.text,
        "09:35"
    );
    rt.click("alarm-time-wheel-minute");
    rt.frame(DT);
    rt.key(KeyEvent::from(Key::Up));
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().time_buf.text,
        "09:34"
    );
    rt.key(KeyEvent::from(Key::Down));
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().time_buf.text,
        "09:35"
    );

    // Invalid typed time keeps the modal open with an error and creates nothing.
    rt.update(|s, _| {
        s.alarm_editor
            .as_mut()
            .unwrap()
            .time_buf
            .replace_text("25:00")
    });
    rt.click("alarm-save");
    rt.frame(DT);
    assert!(rt.state.alarm_editor.is_some());
    assert!(rt.state.alarm_editor.as_ref().unwrap().error.is_some());
    assert_eq!(rt.state.store.alarms.len(), before);
    assert!(rt.find("alarm-time-error").is_some());

    // Fill in the form: time, label, priority, weekdays, test sound, save.
    rt.update(|s, tx| {
        s.alarm_editor
            .as_mut()
            .unwrap()
            .time_buf
            .replace_text("06:45");
        tx.instant();
    });
    rt.click("alarm-label");
    rt.frame(DT);
    type_text(&mut rt, "Sunrise run");
    rt.click("priority-high");
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().priority,
        Priority::High
    );
    rt.click("repeat-weekly");
    rt.click("day-mon");
    rt.click("day-wed");
    rt.click("day-fri");
    rt.frame(DT);
    rt.click("test-sound");
    rt.frame(DT);
    assert!(
        rt.state.engine.ringing().is_none(),
        "test sound must not start a ring loop"
    );
    rt.click("alarm-save");
    rt.frame(DT);

    assert!(rt.state.alarm_editor.is_none());
    assert_eq!(rt.state.store.alarms.len(), before + 1);
    let new = rt.state.store.alarms.last().unwrap().clone();
    assert_eq!(new.label, "Sunrise run");
    assert_eq!((new.hour, new.minute), (6, 45));
    assert_eq!(new.priority, Priority::High);
    assert!(new.enabled && new.snooze_until_ms.is_none());
    assert_eq!(new.repeat.days().len(), 2);
    assert!(new.repeat.has(chrono::Weekday::Mon) && new.repeat.has(chrono::Weekday::Wed));
    assert!(rt.find(&format!("alarm-row-{}", new.id)).is_some());
    assert!(rt.find(&format!("alarm-label-{}", new.id)).is_some());

    // Toggle an existing weekly alarm off and on through its switch.
    let standup = rt
        .state
        .store
        .alarms
        .iter()
        .find(|a| a.label == "Team standup")
        .unwrap()
        .id;
    rt.click(&format!("alarm-switch-{standup}"));
    rt.frame(DT);
    assert!(!rt.state.store.alarm(standup).unwrap().enabled);
    let tree = rt.accessibility_json();
    let sw = by_key(&tree, &format!("alarm-switch-{standup}")).expect("switch in a11y tree");
    assert!(!has_state(sw, "checked"));
    assert_eq!(name_of(sw), "Enable alarm Team standup");
    rt.click(&format!("alarm-switch-{standup}"));
    rt.frame(DT);
    assert!(rt.state.store.alarm(standup).unwrap().enabled);
    let tree = rt.accessibility_json();
    assert!(has_state(
        by_key(&tree, &format!("alarm-switch-{standup}")).unwrap(),
        "checked"
    ));

    // Edit the existing alarm's label.
    rt.click(&format!("alarm-edit-{standup}"));
    rt.frame(DT);
    let ed = rt.state.alarm_editor.as_ref().unwrap();
    assert_eq!(ed.id, Some(standup));
    assert_eq!(ed.label.text, "Team standup");
    assert_eq!(ed.time_buf.text, "09:30");
    // Editing a weekly alarm still shows the DATE row, and its calendar opens (the date is the
    // start date for the weekly schedule).
    assert!(
        rt.find("alarm-date").is_some(),
        "calendar date row must be visible when editing any alarm"
    );
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "alarm-date").expect("alarm date button")),
        "Alarm start date: Friday, December 25, 2026. Open calendar"
    );
    rt.click("alarm-date");
    rt.frame(DT);
    assert!(
        by_key(&rt.accessibility_json(), "alarm-calendar").is_some(),
        "calendar popup must open while editing a weekly alarm"
    );
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert!(rt.state.alarm_editor.is_some());
    assert!(!rt.state.alarm_editor.as_ref().unwrap().calendar_open);
    rt.update(|s, _| {
        s.alarm_editor
            .as_mut()
            .unwrap()
            .label
            .replace_text("Daily standup")
    });
    rt.click("alarm-save");
    rt.frame(DT);
    assert!(rt.state.alarm_editor.is_none());
    assert_eq!(
        rt.state.store.alarm(standup).unwrap().label,
        "Daily standup"
    );

    // Cancel discards a draft.
    rt.click("new-alarm");
    rt.frame(DT);
    rt.update(|s, _| {
        s.alarm_editor
            .as_mut()
            .unwrap()
            .label
            .replace_text("Never saved")
    });
    rt.click("alarm-cancel");
    rt.frame(DT);
    assert!(rt.state.alarm_editor.is_none());
    assert_eq!(rt.state.store.alarms.len(), before + 1);

    // Delete the created alarm.
    rt.click(&format!("alarm-delete-{}", new.id));
    rt.frame(DT);
    assert!(rt.state.store.alarm(new.id).is_none());
    assert_eq!(rt.state.store.alarms.len(), before);
}

#[test]
fn calendar_picks_a_date_for_one_shot_alarms_and_validates() {
    let mut rt = demo();
    rt.frame(0.0);
    rt.click("nav-alarms");
    rt.frame(DT);
    let before = rt.state.store.alarms.len();
    rt.click("new-alarm");
    rt.frame(DT);
    let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
    let picked = chrono::NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    let later = chrono::NaiveDate::from_ymd_opt(2027, 1, 5).unwrap();
    assert_eq!(rt.state.alarm_editor.as_ref().unwrap().date, today);
    assert!(rt.find("alarm-date").is_some());
    let tree = rt.accessibility_json();
    let date_button = by_key(&tree, "alarm-date").expect("date button");
    assert_eq!(
        name_of(date_button),
        "Alarm date: Friday, December 25, 2026. Open calendar"
    );

    // Opening the calendar is a nested modal: only the calendar is in the a11y tree.
    rt.click("alarm-date");
    rt.frame(DT);
    assert!(rt.state.alarm_editor.as_ref().unwrap().calendar_open);
    let tree = rt.accessibility_json();
    let cal = by_key(&tree, "alarm-calendar").expect("calendar dialog");
    assert_eq!(cal.get("role").and_then(Value::as_str), Some("dialog"));
    assert!(has_state(cal, "modal"));
    assert!(name_of(cal).contains("Choose alarm date. Showing December 2026."));
    assert!(
        by_key(&tree, "alarm-date").is_none(),
        "editor is inert behind the calendar"
    );
    assert_eq!(
        name_of(by_key(&tree, "calendar-month").expect("month label")),
        "December 2026"
    );
    for key in [
        "calendar-prev",
        "calendar-next",
        "calendar-close",
        "calendar-today",
        "calendar-day-2026-12-25",
        "calendar-day-2026-12-28",
    ] {
        assert!(rt.find(key).is_some(), "missing {key}");
    }
    assert!(
        rt.find("calendar-day-2026-12-24").is_none(),
        "past days are not pickable"
    );
    assert!(
        rt.find("calendar-day-2027-01-01").is_none(),
        "other months are not shown"
    );

    // The default date is today (Dec 25), so today's cell starts out selected.
    let today_cell = by_key(&tree, "calendar-day-2026-12-25").expect("today cell");
    assert_eq!(name_of(today_cell), "Pick Friday, December 25, 2026");
    assert!(has_state(today_cell, "selected"));
    let picked_cell = by_key(&tree, "calendar-day-2026-12-28").expect("picked cell");
    assert_eq!(name_of(picked_cell), "Pick Monday, December 28, 2026");
    assert!(!has_state(picked_cell, "selected"));

    // Month navigation wraps across years and back.
    rt.click("calendar-next");
    rt.frame(DT);
    let ed = rt.state.alarm_editor.as_ref().unwrap();
    assert_eq!((ed.calendar_year, ed.calendar_month), (2027, 1));
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "calendar-month").unwrap()),
        "January 2027"
    );
    assert!(rt.find("calendar-day-2027-01-01").is_some());
    rt.click("calendar-prev");
    rt.click("calendar-prev");
    rt.frame(DT);
    let ed = rt.state.alarm_editor.as_ref().unwrap();
    assert_eq!((ed.calendar_year, ed.calendar_month), (2026, 11));
    rt.click("calendar-next");
    rt.frame(DT);
    assert_eq!(rt.state.alarm_editor.as_ref().unwrap().calendar_month, 12);

    // Escape closes only the calendar, not the editor.
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert!(
        rt.state.alarm_editor.is_some(),
        "Escape on the calendar keeps the editor open"
    );
    assert!(!rt.state.alarm_editor.as_ref().unwrap().calendar_open);
    assert!(rt.find("alarm-date").is_some());

    // Pick Monday the 28th from the calendar.
    rt.click("alarm-date");
    rt.frame(DT);
    rt.click("calendar-day-2026-12-28");
    rt.frame(DT);
    let ed = rt.state.alarm_editor.as_ref().unwrap();
    assert_eq!(ed.date, picked);
    assert!(!ed.calendar_open);
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "alarm-date").expect("date button back")),
        "Alarm date: Monday, December 28, 2026. Open calendar"
    );

    // A past date/time is rejected: pick Today and a time earlier than the fixture's 08:30.
    rt.click("alarm-date");
    rt.frame(DT);
    rt.click("calendar-today");
    rt.frame(DT);
    assert_eq!(rt.state.alarm_editor.as_ref().unwrap().date, today);
    rt.update(|s, _| {
        s.alarm_editor
            .as_mut()
            .unwrap()
            .time_buf
            .replace_text("07:00");
    });
    rt.click("alarm-save");
    rt.frame(DT);
    assert!(
        rt.state.alarm_editor.is_some(),
        "past date/time keeps the editor open"
    );
    assert!(
        rt.state
            .alarm_editor
            .as_ref()
            .unwrap()
            .error
            .as_deref()
            .unwrap_or("")
            .contains("future")
    );
    assert_eq!(rt.state.store.alarms.len(), before);
    assert!(rt.find("alarm-time-error").is_some());

    // Fix the time to 09:30, label it, re-pick Monday the 28th and save.
    rt.update(|s, tx| {
        let ed = s.alarm_editor.as_mut().unwrap();
        ed.time_buf.replace_text("09:30");
        ed.hour = 9;
        ed.minute = 30;
        tx.instant();
    });
    rt.click("alarm-label");
    rt.frame(DT);
    type_text(&mut rt, "Dentist");
    rt.click("alarm-date");
    rt.frame(DT);
    rt.click("calendar-day-2026-12-28");
    rt.frame(DT);
    rt.click("alarm-save");
    rt.frame(DT);
    assert!(rt.state.alarm_editor.is_none());
    assert_eq!(rt.state.store.alarms.len(), before + 1);
    let new = rt.state.store.alarms.last().unwrap().clone();
    assert_eq!(new.once_date, Some(picked));
    assert!(new.repeat.once());
    assert_eq!(new.label, "Dentist");
    assert_eq!((new.hour, new.minute), (9, 30));
    let tree = rt.accessibility_json();
    assert!(
        contains_text(&tree, "Mon, 09:30"),
        "alarm row should show the picked date"
    );
    assert!(rt.find(&format!("alarm-row-{}", new.id)).is_some());

    // Editing pre-fills the date. Switching to a weekly repeat keeps the date row: it becomes the
    // start date of the repeating schedule.
    rt.click(&format!("alarm-edit-{}", new.id));
    rt.frame(DT);
    assert_eq!(rt.state.alarm_editor.as_ref().unwrap().date, picked);
    assert!(rt.find("alarm-date").is_some());
    rt.click("repeat-weekly");
    rt.frame(DT);
    rt.click("day-tue");
    rt.click("day-mon"); // deselect the default Monday, leaving Tuesday only
    rt.frame(DT);
    assert!(
        rt.find("alarm-date").is_some(),
        "date row stays visible for repeating alarms (start date)"
    );
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "alarm-date").expect("alarm date button")),
        "Alarm start date: Monday, December 28, 2026. Open calendar"
    );
    assert!(contains_text(&tree, "Repeats weekly."));
    assert!(
        contains_text(&tree, "Tue · Dec 29"),
        "preview should show the next Tuesday ring"
    );

    // Pick a future start date through the calendar: Tuesday Jan 5 2027 is the first ring.
    rt.click("alarm-date");
    rt.frame(DT);
    rt.click("calendar-next");
    rt.frame(DT);
    assert_eq!(
        name_of(by_key(&rt.accessibility_json(), "calendar-month").unwrap()),
        "January 2027"
    );
    rt.click("calendar-day-2027-01-05");
    rt.frame(DT);
    assert_eq!(rt.state.alarm_editor.as_ref().unwrap().date, later);
    rt.click("alarm-save");
    rt.frame(DT);
    assert!(rt.state.alarm_editor.is_none());
    let edited = rt.state.store.alarm(new.id).unwrap().clone();
    assert_eq!(
        edited.once_date,
        Some(later),
        "weekly alarms store the start date"
    );
    assert!(edited.repeat.has(chrono::Weekday::Tue));
    assert_eq!(edited.label, "Dentist");
    for _ in 0..30 {
        rt.frame(DT);
    }
    assert!(
        contains_text(&rt.accessibility_json(), "Jan 5, 2027, 09:30"),
        "card shows the first weekly ring on/after the start date"
    );
}

#[test]
fn alarm_rings_snoozes_re_rings_and_dismisses() {
    let mut rt = demo();
    // Keep only Team standup enabled so clock jumps do not trip other alarms.
    rt.update(|s, _| {
        for alarm in &mut s.store.alarms {
            alarm.enabled = alarm.label == "Team standup";
        }
    });
    rt.frame(0.0);
    let standup = rt
        .state
        .store
        .alarms
        .iter()
        .find(|a| a.label == "Team standup")
        .unwrap()
        .id;
    assert!(rt.state.ring.is_none());
    assert!(rt.find("ring-overlay").is_none());

    // 09:29:59 — still nothing.
    set_clock(&mut rt, local_ms(2026, 12, 25, 9, 29, 59));
    assert!(rt.state.ring.is_none());

    // 09:30:00 — Team standup (High) rings.
    let nine_thirty = local_ms(2026, 12, 25, 9, 30, 0);
    set_clock(&mut rt, nine_thirty);
    assert!(
        rt.state.ring.is_some(),
        "alarm should ring at its scheduled minute"
    );
    let ring = rt.state.ring.as_ref().unwrap();
    assert_eq!(ring.alarm_id, standup);
    assert_eq!(ring.priority, Priority::High);
    assert_eq!(
        rt.state.engine.ringing(),
        Some(Priority::High),
        "silent engine mirrors the ring"
    );
    assert!(rt.find("ring-overlay").is_some());
    assert!(rt.find("ring-snooze").is_some());
    assert!(rt.find("ring-dismiss").is_some());

    let tree = rt.accessibility_json();
    let overlay = by_key(&tree, "ring-overlay").expect("ring overlay in a11y tree");
    assert!(has_state(overlay, "modal"));
    assert!(name_of(overlay).contains("Alarm ringing"));
    assert!(contains_text(&tree, "Team standup"));
    assert!(contains_text(&tree, "High"));

    // Ringing blocks navigation shortcuts and Escape does not dismiss it.
    let section_before = rt.state.section;
    command(&mut rt, '2');
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert!(rt.state.ring.is_some());
    assert_eq!(
        rt.state.section, section_before,
        "navigation is blocked while ringing"
    );
    assert!(!rt.state.settings_open && rt.state.alarm_editor.is_none());

    // Snooze 5 minutes: ring closes, alarm stays enabled with snooze_until = ring + 5 min.
    rt.click("ring-snooze");
    rt.frame(DT);
    assert!(rt.state.ring.is_none());
    assert_eq!(rt.state.engine.ringing(), None);
    let alarm = rt.state.store.alarm(standup).unwrap();
    assert!(alarm.enabled);
    assert_eq!(alarm.snooze_until_ms, Some(nine_thirty + 5 * 60_000));
    assert!(rt.find("ring-overlay").is_none());

    // 09:34:59 — not yet. 09:35:00 — the snoozed alarm rings again.
    set_clock(&mut rt, nine_thirty + 5 * 60_000 - 1000);
    assert!(rt.state.ring.is_none());
    let nine_thirty_five = nine_thirty + 5 * 60_000;
    set_clock(&mut rt, nine_thirty_five);
    assert_eq!(rt.state.ring.as_ref().map(|r| r.alarm_id), Some(standup));
    assert_eq!(rt.state.engine.ringing(), Some(Priority::High));

    // Dismiss: weekly alarm stays enabled, snooze clears, and it does not immediately re-ring.
    rt.click("ring-dismiss");
    rt.frame(DT);
    assert!(rt.state.ring.is_none());
    let alarm = rt.state.store.alarm(standup).unwrap();
    assert!(alarm.enabled, "weekly alarm stays enabled after dismissal");
    assert_eq!(alarm.snooze_until_ms, None);
    set_clock(&mut rt, nine_thirty_five + 2000);
    assert!(
        rt.state.ring.is_none(),
        "dismissed occurrence must not ring again"
    );

    // Next weekday occurrence: Monday Dec 28 2026 at 09:30.
    set_clock(&mut rt, local_ms(2026, 12, 28, 9, 29, 59));
    assert!(
        rt.state.ring.is_none(),
        "next occurrence is still in the future"
    );
    set_clock(&mut rt, local_ms(2026, 12, 28, 9, 30, 0));
    assert_eq!(rt.state.ring.as_ref().map(|r| r.alarm_id), Some(standup));
    rt.click("ring-dismiss");
    rt.frame(DT);
    assert!(rt.state.ring.is_none());
}

#[test]
fn countdown_ticks_live_every_second_and_schedules_per_second_wakes() {
    let mut rt = demo();
    rt.frame(0.0);
    rt.click("nav-alarms");
    rt.frame(DT);
    // Fixture: 08:30:30; next alarm is Team standup (High) at 09:30:00, 59m30s away.
    assert!(
        contains_text(&rt.accessibility_json(), "in 59m 30s"),
        "banner should show minutes and seconds"
    );
    // One second later the displayed countdown advances with no user input.
    let base = rt.state.now_ms();
    set_clock(&mut rt, base + 1_000);
    let tree = rt.accessibility_json();
    assert!(
        contains_text(&tree, "in 59m 29s"),
        "countdown should tick down every second"
    );
    assert!(!contains_text(&tree, "in 59m 30s"));

    // Last minute: seconds tick down just before the alarm fires.
    let nine_thirty = local_ms(2026, 12, 25, 9, 30, 0);
    set_clock(&mut rt, nine_thirty - 45_000);
    assert!(contains_text(
        &rt.accessibility_json(),
        "in 45s · High priority"
    ));
    set_clock(&mut rt, nine_thirty - 44_000);
    assert!(contains_text(
        &rt.accessibility_json(),
        "in 44s · High priority"
    ));
    assert!(
        rt.state.ring.is_none(),
        "an alarm 44s away must not ring early"
    );
    // Reaching the ring time still fires the alarm even though the display is live-ticking.
    set_clock(&mut rt, nine_thirty);
    assert!(rt.state.ring.is_some());

    // Real-time sessions arm a wake at the next second boundary while a countdown is on screen.
    let mut state = State::demo();
    state.fixture_now_ms = None; // wall-clock polling path (realtime() is true in tests)
    let now_real = chrono::Utc::now().timestamp_millis();
    state.session_start_ms = now_real;
    state.last_second = now_real.div_euclid(1000);
    state.last_minute = now_real.div_euclid(60_000);
    for alarm in &mut state.store.alarms {
        alarm.enabled = false;
        alarm.snooze_until_ms = None;
    }
    // Snooze the first alarm 90 seconds ahead so a live countdown is on screen.
    let first = state.store.alarms[0].id;
    {
        let alarm = state.store.alarm_mut(first).unwrap();
        alarm.enabled = true;
        alarm.snooze_until_ms = Some(now_real + 90_000);
    }
    let mut rt = start(state);
    rt.frame(0.0);
    let wake = rt
        .next_wake()
        .expect("a wake should be armed for the countdown");
    assert!(
        wake <= Duration::from_millis(1_100),
        "countdown should arm a per-second wake, got {wake:?}"
    );
    assert!(rt.state.ring.is_none());
}

#[test]
fn one_shot_alarm_rings_then_disables_itself() {
    let mut rt = demo();
    rt.update(|s, _| {
        for alarm in &mut s.store.alarms {
            alarm.enabled = alarm.label == "Flight check-in opens";
        }
    });
    rt.frame(0.0);
    let flight = rt
        .state
        .store
        .alarms
        .iter()
        .find(|a| a.label == "Flight check-in opens")
        .unwrap()
        .id;
    assert_eq!(
        rt.state.store.alarm(flight).unwrap().priority,
        Priority::Critical
    );

    set_clock(&mut rt, local_ms(2026, 12, 25, 14, 14, 59));
    assert!(rt.state.ring.is_none());
    set_clock(&mut rt, local_ms(2026, 12, 25, 14, 15, 0));
    assert_eq!(rt.state.ring.as_ref().map(|r| r.alarm_id), Some(flight));
    assert_eq!(rt.state.engine.ringing(), Some(Priority::Critical));
    assert!(contains_text(&rt.accessibility_json(), "Critical"));

    rt.click("ring-dismiss");
    rt.frame(DT);
    assert!(rt.state.ring.is_none());
    assert!(
        !rt.state.store.alarm(flight).unwrap().enabled,
        "one-shot disables itself"
    );
    set_clock(&mut rt, local_ms(2026, 12, 26, 14, 15, 0));
    assert!(
        rt.state.ring.is_none(),
        "disabled one-shot never rings again"
    );
}

#[test]
fn due_alarms_ring_one_at_a_time_in_priority_order() {
    let mut state = State::demo_at(local_ms(2026, 12, 25, 8, 0, 0));
    for alarm in &mut state.store.alarms {
        alarm.enabled = false;
    }
    let now = state.now_ms();
    let request = |s: &mut State, label: &str, priority: Priority, hour: u8, minute: u8| {
        s.store.add_alarm(
            now,
            sol::model::Alarm {
                id: 0,
                label: label.into(),
                hour,
                minute,
                priority,
                repeat: sol::model::Repeat(sol::model::Repeat::WEEKDAYS),
                once_date: None,
                monthly_day: None,
                enabled: true,
                snooze_until_ms: None,
                created_ms: now,
                group_id: None,
            },
        )
    };
    let low = request(&mut state, "Low task", Priority::Low, 10, 0);
    let critical = request(&mut state, "Critical task", Priority::Critical, 10, 0);
    let high = request(&mut state, "High task", Priority::High, 10, 0);
    let mut rt = start(state);
    rt.frame(0.0);

    set_clock(&mut rt, local_ms(2026, 12, 25, 10, 0, 0));
    assert_eq!(rt.state.ring.as_ref().map(|r| r.alarm_id), Some(critical));
    rt.click("ring-dismiss");
    rt.frame(DT);
    // Dismissing processes the next due alarm on the following poll/frame.
    rt.frame(DT);
    assert_eq!(rt.state.ring.as_ref().map(|r| r.alarm_id), Some(high));
    rt.click("ring-dismiss");
    rt.frame(DT);
    rt.frame(DT);
    assert_eq!(rt.state.ring.as_ref().map(|r| r.alarm_id), Some(low));
    rt.click("ring-dismiss");
    rt.frame(DT);
    rt.frame(DT);
    assert!(rt.state.ring.is_none(), "all due alarms handled");
}

#[test]
fn theme_toggle_and_settings_dialog_update_persisted_preferences() {
    let mut rt = demo();
    rt.frame(0.0);

    // Sidebar theme toggle cycles Dark → Light → System → Dark.
    assert_eq!(rt.state.store.settings.theme, ThemePref::Dark);
    rt.click("theme-toggle");
    rt.settle_all();
    rt.frame(DT);
    assert_eq!(rt.state.store.settings.theme, ThemePref::Light);
    assert!(rt.state.dirty);
    let tree = rt.accessibility_json();
    assert!(name_of(by_key(&tree, "theme-toggle").unwrap()).starts_with("Theme: Light"));

    // The visual theme actually changes: canvas fill becomes light.
    let page_bg = rt.presented("root").map(|(_, _)| ()).is_some();
    assert!(page_bg);
    let root_fill = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("root"))
        .map(|e| e.fill.hex())
        .unwrap_or_default();
    assert!(
        root_fill.starts_with("#ffff"),
        "light canvas should be near-white, got {root_fill}"
    );

    rt.click("theme-toggle");
    rt.frame(DT);
    assert_eq!(rt.state.store.settings.theme, ThemePref::System);
    rt.click("theme-toggle");
    rt.frame(DT);
    assert_eq!(rt.state.store.settings.theme, ThemePref::Dark);

    // Settings dialog.
    rt.click("open-settings");
    rt.frame(DT);
    assert!(rt.state.settings_open);
    let tree = rt.accessibility_json();
    let dialog = by_key(&tree, "settings-dialog").expect("settings dialog");
    assert!(has_state(dialog, "modal"));

    rt.click("volume-down");
    rt.frame(DT);
    assert_eq!(rt.state.store.settings.volume, 60);
    rt.click("volume-up");
    rt.click("volume-up");
    rt.frame(DT);
    assert_eq!(rt.state.store.settings.volume, 80);
    rt.click("mute-switch");
    rt.frame(DT);
    assert!(rt.state.store.settings.muted);
    let tree = rt.accessibility_json();
    assert!(has_state(by_key(&tree, "mute-switch").unwrap(), "checked"));
    rt.click("mute-switch");
    rt.frame(DT);
    assert!(!rt.state.store.settings.muted);

    // "Open Sol at startup" is on by default and can be toggled (headless never touches the OS).
    assert!(rt.state.store.settings.open_at_startup);
    let tree = rt.accessibility_json();
    let startup_switch = by_key(&tree, "autostart-switch").expect("autostart switch in settings");
    assert_eq!(
        startup_switch.get("role").and_then(Value::as_str),
        Some("switch")
    );
    assert_eq!(name_of(startup_switch), "Open Sol at startup");
    assert!(has_state(startup_switch, "checked"));
    rt.click("autostart-switch");
    rt.frame(DT);
    assert!(!rt.state.store.settings.open_at_startup);
    assert!(rt.state.autostart_error.is_none());
    let tree = rt.accessibility_json();
    assert!(!has_state(
        by_key(&tree, "autostart-switch").unwrap(),
        "checked"
    ));
    rt.click("autostart-switch");
    rt.frame(DT);
    assert!(rt.state.store.settings.open_at_startup);
    let tree = rt.accessibility_json();
    assert!(has_state(
        by_key(&tree, "autostart-switch").unwrap(),
        "checked"
    ));

    // "Keep alarms running when closed" defaults on and toggles in memory (no tray in headless).
    assert!(rt.state.store.settings.close_to_tray);
    let tree = rt.accessibility_json();
    let tray_switch = by_key(&tree, "tray-switch").expect("tray switch in settings");
    assert_eq!(
        tray_switch.get("role").and_then(Value::as_str),
        Some("switch")
    );
    assert_eq!(name_of(tray_switch), "Keep alarms running when closed");
    assert!(has_state(tray_switch, "checked"));
    rt.click("tray-switch");
    rt.frame(DT);
    assert!(!rt.state.store.settings.close_to_tray);
    let tree = rt.accessibility_json();
    assert!(!has_state(by_key(&tree, "tray-switch").unwrap(), "checked"));
    rt.click("tray-switch");
    rt.frame(DT);
    assert!(rt.state.store.settings.close_to_tray);

    // Automatic update installation defaults on and is exposed as a switch in Updates.
    assert!(rt.state.store.settings.auto_update);
    let tree = rt.accessibility_json();
    let auto_switch = by_key(&tree, "auto-update-switch").expect("auto-update switch");
    assert_eq!(
        auto_switch.get("role").and_then(Value::as_str),
        Some("switch")
    );
    assert_eq!(name_of(auto_switch), "Install updates automatically");
    assert!(has_state(auto_switch, "checked"));

    rt.click("theme-light");
    rt.frame(DT);
    assert_eq!(rt.state.store.settings.theme, ThemePref::Light);

    // Escape closes the dialog (and the backdrop modal returns focus).
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert!(!rt.state.settings_open);
    assert!(rt.find("settings-dialog").is_none());

    rt.click("open-settings");
    rt.frame(DT);
    rt.click("settings-done");
    rt.frame(DT);
    assert!(!rt.state.settings_open);
    assert_eq!(rt.state.store.settings.theme, ThemePref::Light);
}

#[test]
fn autosave_writes_to_disk_after_debounce_and_reloads() {
    let dir = std::env::temp_dir().join(format!("sol-it-{}-{}", std::process::id(), line!()));
    let _ = std::fs::remove_dir_all(&dir);
    let storage = Storage::in_dir(&dir);
    let now = local_ms(2026, 12, 25, 8, 30, 0);
    let state = State::with_storage_and_clock(storage.clone(), now);
    assert!(state.storage.is_some());
    assert!(
        !storage.file().exists(),
        "nothing written before the first edit"
    );
    let mut rt = start(state);
    rt.frame(0.0);

    // Structural edit: dirty, but debounced (not written on the first poll).
    rt.click("new-note");
    rt.frame(0.05);
    assert!(rt.state.dirty);
    assert!(
        !storage.file().exists(),
        "autosave waits for the debounce window"
    );

    // Advance the logical clock past the debounce; the next poll writes the file.
    rt.frame(0.6);
    assert!(!rt.state.dirty, "autosave clears the dirty flag");
    assert!(
        storage.file().exists(),
        "store.json should exist after the debounce"
    );
    let first = storage.load(now);
    assert!(first.notice.is_none());
    assert_eq!(
        first.store.notes.len(),
        2,
        "one welcome page plus the new page"
    );
    let new_id = rt.state.store.notes.last().unwrap().id;
    assert_eq!(first.store, rt.state.store);

    // Typing into the new note also autosaves after the debounce.
    rt.update(|s, tx| {
        s.note_drafts
            .get_mut(&new_id)
            .unwrap()
            .title
            .replace_text("Persisted page");
        tx.instant();
    });
    rt.frame(0.05);
    assert_eq!(rt.state.store.note(new_id).unwrap().title, "Persisted page");
    rt.frame(0.6);
    let second = storage.load(now);
    assert_eq!(second.store.note(new_id).unwrap().title, "Persisted page");

    // A fresh State loaded from the same folder restores everything.
    let reloaded = State::with_storage_and_clock(storage.clone(), now + 5_000);
    assert_eq!(reloaded.store, second.store);
    assert!(reloaded.note_draft(new_id).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fresh_install_has_one_welcome_page_no_demo_todos_or_alarms_and_new_tagline() {
    let dir = std::env::temp_dir().join(format!("sol-it-fresh-{}-{}", std::process::id(), line!()));
    let _ = std::fs::remove_dir_all(&dir);
    let storage = Storage::in_dir(&dir);
    let state = State::with_storage_and_clock(storage.clone(), local_ms(2026, 12, 25, 8, 30, 0));
    assert_eq!(
        state.store.notes.len(),
        1,
        "fresh install: one welcome page only"
    );
    assert_eq!(state.store.notes[0].title, "Welcome to Sol");
    assert!(
        state.store.todos.is_empty(),
        "no demo to-dos on a fresh install"
    );
    assert!(
        state.store.alarms.is_empty(),
        "no demo alarms on a fresh install"
    );
    assert_eq!(state.selected_note, Some(1));
    assert!(state.store.settings.close_to_tray);

    let mut rt = start(state);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "nav-notes").expect("nav-notes")),
        "Notes (1)"
    );
    assert_eq!(
        name_of(by_key(&tree, "nav-todos").expect("nav-todos")),
        "To-dos (0)"
    );
    assert_eq!(
        name_of(by_key(&tree, "nav-alarms").expect("nav-alarms")),
        "Alarms (0)"
    );
    assert!(by_key(&tree, "page-1").is_some());
    assert!(by_key(&tree, "page-2").is_none(), "no extra seeded pages");
    assert!(
        contains_text(&tree, "Project of Lab's rat division"),
        "sidebar tagline should be the Lab's rat division credit"
    );
    assert!(!contains_text(&tree, "Notes · To-dos · Alarms"));
    assert!(
        contains_text(&tree, "Start here") && contains_text(&tree, "Good to know"),
        "welcome page should guide a fresh install"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_store_recovers_with_a_visible_notice() {
    let dir =
        std::env::temp_dir().join(format!("sol-it-corrupt-{}-{}", std::process::id(), line!()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Storage::in_dir(&dir);
    std::fs::write(storage.file(), b"not json at all").unwrap();
    let state = State::with_storage_and_clock(storage.clone(), local_ms(2026, 12, 25, 8, 30, 0));
    assert!(state.notice.is_some());
    assert!(dir.join("store.json.bak").exists());
    assert!(!state.store.notes.is_empty(), "falls back to seed content");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Minimal local HTTP server for exercising the updater against GitHub-shaped responses.
struct MockHttp {
    base: String,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl MockHttp {
    fn start(build: impl FnOnce(&str) -> Vec<(String, Vec<u8>, &'static str)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let routes: HashMap<String, (Vec<u8>, &'static str)> = build(&base)
            .into_iter()
            .map(|(path, body, content_type)| (path, (body, content_type)))
            .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let handle = std::thread::spawn(move || {
            while !stop_thread.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // Accepted sockets inherit non-blocking mode on Windows; switch back to
                        // blocking so the request can arrive after accept().
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = Vec::new();
                        let mut chunk = [0u8; 4096];
                        while !buf.windows(4).any(|window| window == b"\r\n\r\n")
                            && buf.len() < 64 * 1024
                        {
                            match stream.read(&mut chunk) {
                                Ok(0) => break,
                                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
                                Err(_) => break,
                            }
                        }
                        let request = String::from_utf8_lossy(&buf);
                        let path = request
                            .lines()
                            .next()
                            .and_then(|line| line.split_whitespace().nth(1))
                            .unwrap_or("/");
                        let (status, body, content_type) = match routes.get(path) {
                            Some((body, content_type)) => ("200 OK", body.clone(), *content_type),
                            None => ("404 Not Found", b"not found".to_vec(), "text/plain"),
                        };
                        let head = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(head.as_bytes());
                        let _ = stream.write_all(&body);
                        let _ = stream.flush();
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        MockHttp {
            base,
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for MockHttp {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn wait_for_update(rt: &mut Runtime<State>, done: impl Fn(UpdatePhase) -> bool) -> UpdatePhase {
    for _ in 0..800 {
        let phase = rt.state.update.phase;
        if done(phase) {
            return phase;
        }
        std::thread::sleep(Duration::from_millis(5));
        rt.frame(DT);
    }
    panic!(
        "update operation timed out (phase {:?}, error {:?})",
        rt.state.update.phase, rt.state.update.error
    );
}

fn scroll_settings_down(rt: &mut Runtime<State>) {
    let rect = rt.presented("settings-body").expect("settings body").0;
    let x = rect[0] + rect[2] * 0.5;
    let y = rect[1] + rect[3] * 0.5;
    rt.pointer_move(x, y);
    rt.wheel(x, y, -900.0);
    rt.frame(DT);
}

#[test]
fn update_banner_downloads_release_asset_and_offers_restart() {
    let (asset_name, payload) = if cfg!(target_os = "windows") {
        (
            "Sol-0.7.4-Windows-x64.exe",
            b"MZ-sol-update-payload".to_vec(),
        )
    } else {
        (
            "Sol-0.7.4-x86_64-linux",
            b"\x7fELF-sol-update-payload".to_vec(),
        )
    };
    let digest = updater::sha256_hex(&payload);
    let server = MockHttp::start(|base| {
        let release = serde_json::json!({
            "tag_name": "v0.7.4",
            "html_url": "https://github.com/test/sol/releases/tag/v0.7.4",
            "assets": [{
                "name": asset_name,
                "browser_download_url": format!("{base}/download/{asset_name}"),
                "size": payload.len(),
                "digest": format!("sha256:{digest}"),
            }]
        })
        .to_string()
        .into_bytes();
        vec![
            (
                "/repos/test/sol/releases/latest".to_string(),
                release,
                "application/json",
            ),
            (
                format!("/download/{asset_name}"),
                payload.clone(),
                "application/octet-stream",
            ),
        ]
    });
    let dir =
        std::env::temp_dir().join(format!("sol-update-it-{}-{}", std::process::id(), line!()));
    let _ = fs::remove_dir_all(&dir);

    let mut rt = demo();
    rt.frame(0.0);
    let api_base = server.base.clone();
    let download_dir = dir.clone();
    rt.update(|s, tx| {
        s.store.settings.auto_update = false;
        s.update.api_base = Some(api_base);
        s.update.repo = Some("test/sol".into());
        s.update.download_dir = Some(download_dir);
        s.start_update_check();
        tx.instant();
    });
    rt.frame(DT);
    assert_eq!(rt.state.update.phase, UpdatePhase::Checking);
    let phase = wait_for_update(&mut rt, |p| p != UpdatePhase::Checking);
    assert_eq!(
        phase,
        UpdatePhase::Available,
        "error: {:?}",
        rt.state.update.error
    );
    let info = rt.state.update.info.clone().expect("update info");
    assert_eq!(info.tag, "v0.7.4");
    assert_eq!(info.version, "0.7.4");
    assert_eq!(info.asset_name, asset_name);
    assert_eq!(info.asset_size, payload.len() as u64);

    // A visible Update button appears in the sidebar.
    assert!(rt.find("update-banner").is_some());
    assert!(rt.find("update-install").is_some());
    let tree = rt.accessibility_json();
    let button = by_key(&tree, "update-install").expect("Update button in a11y tree");
    assert_eq!(button.get("role").and_then(Value::as_str), Some("button"));
    assert_eq!(name_of(button), "Update to v0.7.4");
    assert!(contains_text(&tree, "Update v0.7.4 available"));

    // Settings shows the update section with the same status and its own action button.
    rt.click("open-settings");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "update-status").expect("update status")),
        "Sol v0.7.4 is available."
    );
    let settings_button = by_key(&tree, "update-install-settings").expect("settings update button");
    assert_eq!(
        settings_button.get("role").and_then(Value::as_str),
        Some("button")
    );
    assert_eq!(name_of(settings_button), "Update now");
    rt.click("settings-done");
    rt.frame(DT);

    // Clicking Update downloads the asset in the background; the button becomes Restart & update.
    rt.click("update-install");
    rt.frame(DT);
    assert!(matches!(
        rt.state.update.phase,
        UpdatePhase::Downloading | UpdatePhase::Ready
    ));
    let phase = wait_for_update(&mut rt, |p| p != UpdatePhase::Downloading);
    assert_eq!(
        phase,
        UpdatePhase::Ready,
        "error: {:?}",
        rt.state.update.error
    );
    let downloaded = rt.state.update.downloaded.clone().expect("downloaded path");
    assert_eq!(downloaded, dir.join(asset_name));
    assert_eq!(fs::read(&downloaded).unwrap(), payload);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(
            fs::metadata(&downloaded).unwrap().permissions().mode() & 0o111,
            0
        );
    }
    rt.frame(DT);
    assert!(rt.find("update-restart-banner").is_some());
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "update-restart-banner").unwrap()),
        "Restart & update"
    );
    // Demo/headless sessions refuse to actually replace binaries.
    rt.click("update-restart-banner");
    rt.frame(DT);
    assert!(
        rt.state.update.error.is_none(),
        "demo-mode restart is a no-op, not an error"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn automatic_updates_download_stage_on_quit_and_obey_settings() {
    let (asset_name, payload) = if cfg!(target_os = "windows") {
        (
            "Sol-0.7.4-Windows-x64.exe",
            b"MZ-sol-update-payload".to_vec(),
        )
    } else {
        (
            "Sol-0.7.4-x86_64-linux",
            b"\x7fELF-sol-update-payload".to_vec(),
        )
    };
    let digest = updater::sha256_hex(&payload);
    let server = MockHttp::start(|base| {
        let release = serde_json::json!({
            "tag_name": "v0.7.4",
            "html_url": "https://github.com/test/sol/releases/tag/v0.7.4",
            "assets": [{
                "name": asset_name,
                "browser_download_url": format!("{base}/download/{asset_name}"),
                "size": payload.len(),
                "digest": format!("sha256:{digest}"),
            }]
        })
        .to_string()
        .into_bytes();
        vec![
            (
                "/repos/test/sol/releases/latest".to_string(),
                release,
                "application/json",
            ),
            (
                format!("/download/{asset_name}"),
                payload.clone(),
                "application/octet-stream",
            ),
        ]
    });
    let dir = std::env::temp_dir().join(format!(
        "sol-auto-update-it-{}-{}",
        std::process::id(),
        line!()
    ));
    let _ = fs::remove_dir_all(&dir);

    let mut rt = demo();
    rt.frame(0.0);
    assert!(
        rt.state.store.settings.auto_update,
        "automatic updates should be on by default"
    );
    let api_base = server.base.clone();
    let download_dir = dir.clone();
    rt.update(|s, tx| {
        s.update.api_base = Some(api_base);
        s.update.repo = Some("test/sol".into());
        s.update.download_dir = Some(download_dir);
        s.start_update_check();
        tx.instant();
    });
    rt.frame(DT);
    let phase = wait_for_update(&mut rt, |p| {
        matches!(p, UpdatePhase::Ready | UpdatePhase::Failed)
    });
    assert_eq!(
        phase,
        UpdatePhase::Ready,
        "error: {:?}",
        rt.state.update.error
    );
    let downloaded = dir.join(asset_name);
    assert_eq!(fs::read(&downloaded).unwrap(), payload);
    let pending = updater::read_pending(&dir).expect("pending install marker should be written");
    assert_eq!(pending.info.tag, "v0.7.4");
    assert_eq!(pending.source, downloaded);
    assert!(
        pending
            .info
            .asset_digest
            .as_deref()
            .is_some_and(|d| d.starts_with("sha256:"))
    );

    // With automatic updates on, the sidebar shows a quiet ready state and an optional Restart now.
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "Update v0.7.4 ready"));
    assert!(contains_text(&tree, "Installs when Sol quits or restarts."));
    assert_eq!(
        name_of(by_key(&tree, "update-restart-banner").expect("quiet restart button")),
        "Restart now"
    );
    // Demo/headless sessions never spawn helpers, even from the quit hook.
    rt.state.install_ready_update_on_quit();
    assert_eq!(fs::read(&downloaded).unwrap(), payload);

    // The Settings switch defaults on; turning it off removes the pending marker and returns to
    // the explicit Restart & update state. Turning it on again restages the pending marker.
    rt.click("open-settings");
    rt.frame(DT);
    scroll_settings_down(&mut rt);
    let tree = rt.accessibility_json();
    assert!(has_state(
        by_key(&tree, "auto-update-switch").expect("auto update switch"),
        "checked"
    ));
    assert!(contains_text(
        &tree,
        "Sol v0.7.4 is ready — installs when Sol quits or restarts."
    ));
    rt.click("auto-update-switch");
    rt.frame(DT);
    assert!(!rt.state.store.settings.auto_update);
    assert!(
        updater::read_pending(&dir).is_none(),
        "turning automatic updates off clears the pending install"
    );
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "update-restart-settings").expect("manual restart button")),
        "Restart & update"
    );
    assert!(contains_text(
        &tree,
        "Sol v0.7.4 is downloaded — restart to finish updating."
    ));
    scroll_settings_down(&mut rt);
    rt.click("auto-update-switch");
    rt.frame(DT);
    assert!(rt.state.store.settings.auto_update);
    assert!(
        updater::read_pending(&dir).is_some(),
        "turning automatic updates back on restages the pending install"
    );
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "update-restart-settings").expect("quiet restart button")),
        "Restart now"
    );

    // Enabling automatic updates while a release is merely available starts the download itself.
    rt.update(|s, tx| {
        s.store.settings.auto_update = false;
        s.update.downloaded = None;
        s.update.phase = UpdatePhase::Available;
        updater::remove_pending(&dir);
        tx.instant();
    });
    rt.frame(DT);
    scroll_settings_down(&mut rt);
    rt.click("auto-update-switch");
    rt.frame(DT);
    assert!(rt.state.store.settings.auto_update);
    assert!(matches!(
        rt.state.update.phase,
        UpdatePhase::Downloading | UpdatePhase::Ready
    ));
    let phase = wait_for_update(&mut rt, |p| p != UpdatePhase::Downloading);
    assert_eq!(
        phase,
        UpdatePhase::Ready,
        "error: {:?}",
        rt.state.update.error
    );
    assert!(updater::read_pending(&dir).is_some());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn update_check_reports_up_to_date_and_errors_without_banner() {
    let current = format!("v{}", updater::CURRENT_VERSION);
    let server = MockHttp::start(move |base| {
        let release = serde_json::json!({
            "tag_name": current.clone(),
            "html_url": format!("{base}/test/sol/releases/tag/{current}"),
            "assets": []
        })
        .to_string()
        .into_bytes();
        vec![(
            "/repos/test/sol/releases/latest".to_string(),
            release,
            "application/json",
        )]
    });
    let mut rt = demo();
    rt.frame(0.0);
    let api_base = server.base.clone();
    rt.update(|s, tx| {
        s.update.api_base = Some(api_base);
        s.update.repo = Some("test/sol".into());
        s.start_update_check();
        tx.instant();
    });
    rt.frame(DT);
    let phase = wait_for_update(&mut rt, |p| p != UpdatePhase::Checking);
    assert_eq!(
        phase,
        UpdatePhase::UpToDate,
        "error: {:?}",
        rt.state.update.error
    );
    assert!(rt.state.update.info.is_none());
    assert!(rt.state.update.error.is_none());
    assert!(
        rt.find("update-banner").is_none(),
        "no Update button when already up to date"
    );
    rt.click("open-settings");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "update-status").expect("update status")),
        "You're on the latest version."
    );
    let check = by_key(&tree, "update-check").expect("Check for updates button");
    assert_eq!(check.get("role").and_then(Value::as_str), Some("button"));
    assert_eq!(name_of(check), "Check for updates");
    rt.click("settings-done");
    rt.frame(DT);

    // Missing repository (404) is reported quietly in Settings and shows no banner.
    rt.update(|s, tx| {
        s.update.repo = Some("missing/sol".into());
        s.start_update_check();
        tx.instant();
    });
    rt.frame(DT);
    assert_eq!(
        wait_for_update(&mut rt, |p| p != UpdatePhase::Checking),
        UpdatePhase::Failed
    );
    assert!(
        rt.state
            .update
            .error
            .as_deref()
            .unwrap_or("")
            .contains("No GitHub releases found for missing/sol")
    );
    assert!(rt.find("update-banner").is_none());
}

#[test]
fn notes_formatting_toolbar_kbd_hints_and_shortcuts() {
    let mut rt = demo();
    rt.frame(0.0);

    // Default view: formatted Preview, visible kbd hint, no raw Markdown.
    assert!(rt.state.note_preview);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "note-preview").is_some());
    assert!(by_key(&tree, "preview-edit-hint").is_some());
    assert!(
        contains_text(&tree, "Ctrl+Shift+P"),
        "preview shows the shortcut to switch to Edit"
    );
    assert!(
        contains_text(&tree, "Why Sol") && contains_text(&tree, "A tiny checklist"),
        "preview renders heading text without raw Markdown markers"
    );
    assert!(!contains_text(&tree, "## Why Sol"));

    // Ctrl+Shift+P switches to Edit and focuses the body.
    command_shift(&mut rt, 'p');
    rt.frame(DT);
    assert!(!rt.state.note_preview);
    assert!(rt.find("note-body").is_some());
    assert!(rt.find("note-format-bar").is_some());

    // The compact toolbar exposes one labelled icon button per style. Shortcuts live in
    // accessible descriptions/tooltips and the on-demand Formatting shortcuts sheet, not as a
    // wall of permanent kbd chips.
    let tree = rt.accessibility_json();
    assert!(
        !contains_text(&tree, "Ctrl+B") && !contains_text(&tree, "Ctrl+Shift+8"),
        "shortcut chips should not be printed on the toolbar buttons"
    );
    for (key, label, shortcut) in [
        ("fmt-bold", "Bold", "Ctrl+B"),
        ("fmt-italic", "Italic", "Ctrl+I"),
        ("fmt-code", "Inline code", "Ctrl+E"),
        ("fmt-h1", "Heading 1", "Ctrl+Shift+1"),
        ("fmt-h2", "Heading 2", "Ctrl+Shift+2"),
        ("fmt-h3", "Heading 3", "Ctrl+Shift+3"),
        ("fmt-quote", "Quote", "Ctrl+Shift+Q"),
        ("fmt-codeblock", "Code block", "Ctrl+Shift+E"),
        ("fmt-bullet", "Bullet list", "Ctrl+Shift+8"),
        ("fmt-numbered", "Numbered list", "Ctrl+Shift+7"),
        ("fmt-checklist", "Checklist", "Ctrl+Shift+9"),
    ] {
        let node = by_key(&tree, key).unwrap_or_else(|| panic!("missing {key}"));
        assert_eq!(node.get("role").and_then(Value::as_str), Some("button"));
        assert_eq!(name_of(node), label, "{key} accessible name");
        assert_eq!(
            node.get("shortcut").and_then(Value::as_str),
            Some(shortcut),
            "{key} exposes its shortcut hint"
        );
        assert_eq!(
            node.get("description").and_then(Value::as_str),
            Some(format!("{label} ({shortcut})").as_str()),
            "{key} describes its shortcut"
        );
    }

    // The Shortcuts button opens an anchored cheat sheet with every style and shortcut.
    assert!(by_key(&tree, "fmt-shortcuts").is_some());
    rt.click("fmt-shortcuts");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "format-shortcuts-panel").is_some());
    assert!(contains_text(&tree, "Formatting shortcuts"));
    assert!(contains_text(&tree, "Ctrl+B"));
    assert!(contains_text(&tree, "Ctrl+Shift+8"));
    assert!(contains_text(&tree, "Heading 3"));
    rt.click("format-shortcuts-close");
    rt.frame(DT);
    assert!(by_key(&rt.accessibility_json(), "format-shortcuts-panel").is_none());

    // Ctrl+B / Ctrl+I on a selected word wrap it; the preview then renders bold italic.
    let body = rt.state.note_draft(1).unwrap().body.text.clone();
    let start = body.find("quiet").expect("welcome body contains quiet");
    rt.update(|s, tx| {
        s.note_drafts
            .get_mut(&1)
            .unwrap()
            .body
            .set_selection(start, start + 5);
        tx.instant();
    });
    rt.frame(DT);
    command(&mut rt, 'b');
    rt.frame(DT);
    let text = rt.state.note_draft(1).unwrap().body.text.clone();
    assert!(
        text.contains("**quiet**"),
        "Ctrl+B wraps the selection: {text:?}"
    );
    assert_eq!(
        rt.state.store.note(1).unwrap().body,
        text,
        "draft syncs to the store"
    );
    command(&mut rt, 'i');
    rt.frame(DT);
    let text = rt.state.note_draft(1).unwrap().body.text.clone();
    assert!(
        text.contains("***quiet***"),
        "Ctrl+I nests italic: {text:?}"
    );
    rt.click("mode-preview");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "quiet"));
    assert!(
        !contains_text(&tree, "***quiet***"),
        "markers are hidden in Preview"
    );

    // Toolbar buttons apply to the selection, toggle off, and return focus to the body.
    rt.click("new-note");
    rt.frame(DT);
    let id = rt.state.selected_note.unwrap();
    assert!(!rt.state.note_preview);

    // An empty page's Preview invites the user to start writing and jumps back into Edit.
    rt.click("mode-preview");
    rt.frame(DT);
    assert!(rt.find("note-preview").is_some());
    assert!(rt.find("preview-start-writing").is_some());
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "This page is empty."));
    rt.click("preview-start-writing");
    rt.frame(DT);
    assert!(!rt.state.note_preview);
    assert!(rt.find("note-body").is_some());

    rt.update(|s, tx| {
        let body = &mut s.note_drafts.get_mut(&id).unwrap().body;
        body.replace_text("alpha\nbeta");
        body.set_selection(0, body.text.len());
        tx.instant();
    });
    rt.frame(DT);

    rt.click("fmt-bullet");
    rt.frame(DT);
    assert_eq!(
        rt.state.note_draft(id).unwrap().body.text,
        "- alpha\n- beta"
    );
    rt.click("fmt-numbered");
    rt.frame(DT);
    assert_eq!(
        rt.state.note_draft(id).unwrap().body.text,
        "1. alpha\n2. beta"
    );
    rt.click("fmt-checklist");
    rt.frame(DT);
    assert_eq!(
        rt.state.note_draft(id).unwrap().body.text,
        "- [ ] alpha\n- [ ] beta"
    );
    rt.click("fmt-quote");
    rt.frame(DT);
    assert_eq!(
        rt.state.note_draft(id).unwrap().body.text,
        "> alpha\n> beta"
    );
    rt.click("fmt-h2");
    rt.frame(DT);
    assert_eq!(
        rt.state.note_draft(id).unwrap().body.text,
        "## alpha\n## beta"
    );
    rt.click("fmt-h2");
    rt.frame(DT);
    assert_eq!(
        rt.state.note_draft(id).unwrap().body.text,
        "alpha\nbeta",
        "pressing the same style again toggles it off"
    );
    rt.click("fmt-codeblock");
    rt.frame(DT);
    assert_eq!(
        rt.state.note_draft(id).unwrap().body.text,
        "```\nalpha\nbeta\n```"
    );
    rt.click("fmt-codeblock");
    rt.frame(DT);
    assert_eq!(
        rt.state.note_draft(id).unwrap().body.text,
        "alpha\nbeta",
        "code block toggles back to plain text"
    );

    // Inline styles from the toolbar work on a sub-selection.
    rt.update(|s, tx| {
        s.note_drafts.get_mut(&id).unwrap().body.set_selection(0, 5);
        tx.instant();
    });
    rt.frame(DT);
    rt.click("fmt-code");
    rt.frame(DT);
    assert_eq!(rt.state.note_draft(id).unwrap().body.text, "`alpha`\nbeta");
    rt.click("fmt-code");
    rt.frame(DT);
    assert_eq!(rt.state.note_draft(id).unwrap().body.text, "alpha\nbeta");

    // Keyboard list shortcut toggles too, and Ctrl+Shift+P goes back to Preview from the body.
    rt.update(|s, tx| {
        let body = &mut s.note_drafts.get_mut(&id).unwrap().body;
        body.replace_text("item");
        body.set_selection(0, body.text.len());
        tx.instant();
    });
    rt.frame(DT);
    command_shift(&mut rt, '8');
    rt.frame(DT);
    assert_eq!(rt.state.note_draft(id).unwrap().body.text, "- item");
    command_shift(&mut rt, '8');
    rt.frame(DT);
    assert_eq!(rt.state.note_draft(id).unwrap().body.text, "item");
    command_shift(&mut rt, 'p');
    rt.frame(DT);
    assert!(rt.state.note_preview);
    assert!(rt.find("note-preview").is_some());
    assert!(rt.find("note-body").is_none());
}

#[test]
fn notes_preview_renders_tables_nested_lists_strike_and_highlighted_code() {
    let mut rt = demo();
    rt.frame(0.0);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    let id = rt.state.selected_note.unwrap();
    let code = "fn main() {\n    let answer = 42; // note\n    println!(\"hi {answer}\");\n}";
    let body = format!(
        "| Name | Score |\n| :--- | ---: |\n| **Sol** | 10 |\n| Rune | 7 |\n\n- parent\n  - child\n\n~~old~~ stays readable\n\n```rust\n{code}\n```"
    );
    rt.update(|s, tx| {
        s.note_drafts.get_mut(&id).unwrap().body.replace_text(&body);
        s.note_preview = true;
        tx.instant();
    });
    rt.frame(DT);
    rt.frame(DT);
    let tree = rt.accessibility_json();
    let table = by_key(&tree, "preview-block-0").expect("GFM table should render");
    assert_eq!(table.get("role").and_then(Value::as_str), Some("table"));
    assert!(by_key(&tree, "table-0-row-0").is_some());
    assert!(by_key(&tree, "table-0-cell-2-1").is_some());
    let code_block = by_key(&tree, "preview-block-3").expect("code block should render");
    assert_eq!(
        code_block.get("role").and_then(Value::as_str),
        Some("group")
    );
    assert_eq!(name_of(code_block), "Rust code snippet");
    assert!(by_key(&tree, "code-lang-3").is_some());
    assert!(contains_text(&tree, "RUST"));
    assert!(
        !contains_text(&tree, "**Sol**"),
        "table cells should render inline styles"
    );
    assert!(contains_text(&tree, "Sol"));
    assert!(
        !contains_text(&tree, "~~old~~"),
        "strikethrough markers should not show"
    );
    assert!(contains_text(&tree, "old stays readable"));

    // Nested list rows are visually indented relative to their parent.
    let parent = rt.presented("list-1-text-0").expect("parent bullet").0;
    let child = rt.presented("list-1-text-1").expect("child bullet").0;
    assert!(
        child[0] > parent[0] + 10.0,
        "nested item should be indented: parent={parent:?} child={child:?}"
    );

    // Copy button copies the raw code without line numbers or syntax markup.
    rt.click("code-copy-3");
    rt.frame(DT);
    let copied = board
        .content()
        .expect("code copy button should write to the clipboard")
        .text()
        .to_owned();
    assert_eq!(copied, code);
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(text, _)| text == "Code copied"),
        "copying code should confirm with a toast"
    );
}

#[test]
fn notes_preview_links_copy_selection_and_scrollable_editor() {
    let mut rt = demo();
    rt.frame(0.0);
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    let id = rt.state.selected_note.unwrap();
    let body = "# SignPath apply\n\nApply at **https://signpath.org/apply** now.\n\n[Docs link](https://example.com/docs)\n\nFirst paragraph for copying.\n\nSecond paragraph for copying.\n\n- [ ] todo item\n- bullet item\n\n`inline code`";
    rt.update(|s, tx| {
        s.note_drafts.get_mut(&id).unwrap().body.replace_text(body);
        s.note_preview = true;
        tx.instant();
    });
    rt.frame(DT);
    rt.frame(DT);

    // Preview exposes both markdown and bare-URL links as accessible link nodes.
    let tree = rt.accessibility_json();
    let bare = by_key(&tree, "https://signpath.org/apply").expect("bare URL link node");
    assert_eq!(bare.get("role").and_then(Value::as_str), Some("link"));
    assert_eq!(
        bare.get("url").and_then(Value::as_str),
        Some("https://signpath.org/apply")
    );
    let docs = by_key(&tree, "https://example.com/docs").expect("markdown link node");
    assert_eq!(docs.get("role").and_then(Value::as_str), Some("link"));
    assert_eq!(name_of(docs), "Docs link");
    assert_eq!(
        docs.get("url").and_then(Value::as_str),
        Some("https://example.com/docs")
    );

    // Clicking a markdown link opens it (click the link node's own center).
    let center = |node: &Value| -> (f32, f32) {
        let b = node
            .get("bounds")
            .and_then(Value::as_array)
            .expect("link bounds");
        (
            b[0].as_f64().unwrap() as f32 + b[2].as_f64().unwrap() as f32 * 0.5,
            b[1].as_f64().unwrap() as f32 + b[3].as_f64().unwrap() as f32 * 0.5,
        )
    };
    let (dx, dy) = center(docs);
    rt.pointer_move(dx, dy);
    rt.pointer_down(dx, dy);
    rt.pointer_up(dx, dy);
    rt.frame(DT);
    assert_eq!(rt.take_url_requests(), vec!["https://example.com/docs"]);

    // Clicking the bold bare URL inside a sentence opens it too.
    let (bx, by) = center(bare);
    rt.pointer_move(bx, by);
    rt.pointer_down(bx, by);
    rt.pointer_up(bx, by);
    rt.frame(DT);
    assert_eq!(rt.take_url_requests(), vec!["https://signpath.org/apply"]);

    // Drag-select across two preview paragraphs (selection group) and copy with Ctrl/Cmd+C.
    let r3 = rt.presented("preview-block-3").expect("paragraph 1").0;
    let r4 = rt.presented("preview-block-4").expect("paragraph 2").0;
    let (sx, sy) = (r3[0] + 2.0, r3[1] + r3[3] * 0.5);
    let (ex, ey) = (r4[0] + r4[2] - 2.0, r4[1] + r4[3] * 0.5);
    rt.pointer_move(sx, sy);
    rt.pointer_down(sx, sy);
    rt.pointer_move(sx + 40.0, sy);
    rt.frame(DT);
    rt.pointer_move(ex, ey);
    rt.frame(DT);
    rt.pointer_up(ex, ey);
    rt.frame(DT);
    let selected = rt.selected_text().expect("drag selection in Preview");
    assert!(
        selected.contains("First paragraph for copying.")
            && selected.contains("Second paragraph for copying."),
        "drag selection should span preview paragraphs: {selected:?}"
    );
    rt.key(KeyEvent {
        key: Key::Command('c'),
        mods: Mods::CMD,
    });
    rt.frame(DT);
    let copied = board
        .content()
        .expect("Ctrl/Cmd+C should copy preview selection")
        .text()
        .to_owned();
    assert!(copied.contains("First paragraph for copying."));
    assert!(copied.contains("Second paragraph for copying."));

    // Ctrl/Cmd+A selects the whole preview selection group and copies list prefixes too.
    rt.key(KeyEvent {
        key: Key::Command('a'),
        mods: Mods::CMD,
    });
    rt.frame(DT);
    let all = rt.selected_text().expect("Cmd+A preview selection");
    for needle in [
        "SignPath apply",
        "https://signpath.org/apply",
        "First paragraph for copying.",
        "Second paragraph for copying.",
        "- [ ] todo item",
        "- bullet item",
    ] {
        assert!(
            all.contains(needle),
            "whole preview selection misses {needle:?}: {all:?}"
        );
    }

    // Edit mode: the body editor grows with its text and the page scrolls by mouse wheel.
    rt.click("mode-write");
    rt.frame(DT);
    let long_body = (0..70)
        .map(|i| format!("Line {i} of the long note with enough words to wrap across the page."))
        .collect::<Vec<_>>()
        .join("\n");
    rt.update(|s, tx| {
        s.note_drafts
            .get_mut(&id)
            .unwrap()
            .body
            .replace_text(&long_body);
        tx.instant();
    });
    rt.frame(DT);
    rt.frame(DT);
    let tree = rt.accessibility_json();
    let scroll_node = by_key(&tree, "notes-scroll").expect("notes-scroll");
    let scroll_vals = scroll_node
        .get("scroll")
        .and_then(Value::as_array)
        .expect("notes-scroll exposes scroll offset and max");
    let max_scroll = scroll_vals[2].as_f64().unwrap();
    assert!(
        max_scroll > 500.0,
        "long edit body should make the page scrollable, max={max_scroll}"
    );

    let scroll_rect = rt.presented("notes-scroll").expect("scroll viewport").0;
    let body_rect = rt.presented("note-body").expect("editor body").0;
    let wheel_y = (body_rect[1] + 30.0).clamp(
        scroll_rect[1] + 30.0,
        scroll_rect[1] + scroll_rect[3] - 30.0,
    );
    let wheel_x = body_rect[0] + body_rect[2] * 0.5;
    rt.pointer_move(wheel_x, wheel_y);
    rt.wheel(wheel_x, wheel_y, -300.0);
    for _ in 0..30 {
        rt.frame(DT);
    }
    let tree = rt.accessibility_json();
    let after_wheel = by_key(&tree, "notes-scroll")
        .unwrap()
        .get("scroll")
        .and_then(Value::as_array)
        .unwrap()[1]
        .as_f64()
        .unwrap();
    assert!(
        after_wheel > 0.0,
        "mouse wheel over the edit body should scroll the page, offset={after_wheel}"
    );

    // Typing at the end keeps the caret (and page scroll) in view.
    rt.update(|s, tx| {
        let body = &mut s.note_drafts.get_mut(&id).unwrap().body;
        let end = body.text.len();
        body.set_caret(end);
        tx.focus("note-body", false);
        tx.instant();
    });
    for _ in 0..10 {
        rt.frame(DT);
    }
    press_enter(&mut rt);
    type_text(&mut rt, "Last line");
    for _ in 0..15 {
        rt.frame(DT);
    }
    assert!(
        rt.state
            .note_draft(id)
            .unwrap()
            .body
            .text
            .ends_with("\nLast line"),
        "typed text lands at the end of the edit body"
    );
    let tree = rt.accessibility_json();
    let after_typing = by_key(&tree, "notes-scroll")
        .unwrap()
        .get("scroll")
        .and_then(Value::as_array)
        .unwrap()[1]
        .as_f64()
        .unwrap();
    assert!(
        after_typing > after_wheel + 100.0,
        "typing at the end should scroll the edit page down: {after_wheel} -> {after_typing}"
    );
}

#[test]
fn sidebar_pages_and_groups_rearrange_after_double_click() {
    let mut rt = demo();
    rt.frame(0.0);
    rt.update(|s, tx| {
        let now = s.now_ms();
        s.store.add_page_group(now, "Work");
        s.store.add_page_group(now, "Personal");
        s.store.add_page_group(now, "Archive");
        let work = s.store.groups[0].id;
        s.store.move_note_to_group(2, Some(work));
        s.store.move_note_to_group(3, Some(work));
        s.store.move_note_to_group(4, Some(work));
        tx.instant();
    });
    rt.frame(DT);
    let work = rt.state.store.groups[0].id;
    let personal = rt.state.store.groups[1].id;
    let archive = rt.state.store.groups[2].id;

    let group_names = |rt: &Runtime<State>| {
        rt.state
            .store
            .groups
            .iter()
            .map(|group| group.name.clone())
            .collect::<Vec<_>>()
    };
    let group_ids = |rt: &Runtime<State>, gid: u64| {
        rt.state
            .store
            .notes_in_group(Some(gid))
            .iter()
            .map(|note| note.id)
            .collect::<Vec<_>>()
    };
    let double_click = |rt: &mut Runtime<State>, key: &str| {
        rt.click(key);
        rt.click(key);
        rt.frame(DT);
    };

    // No reorder arrows are permanently printed in the sidebar.
    assert_eq!(group_names(&rt), vec!["Work", "Personal", "Archive"]);
    assert!(rt.find(&format!("group-up-{work}")).is_none());
    assert!(rt.find(&format!("group-share-{work}")).is_some());
    assert!(rt.find("page-up-2").is_none());
    assert!(rt.find("page-arrange-done-2").is_none());

    // Double-clicking a page turns on its inline up/down/done controls.
    let updated_before = rt.state.store.note(2).unwrap().updated_ms;
    double_click(&mut rt, "page-2");
    assert_eq!(rt.state.sidebar_arrange, Some(ArrangeItem::Page(2)));
    assert_eq!(group_ids(&rt, work), vec![2, 3, 4]);
    let tree = rt.accessibility_json();
    for key in ["page-up-2", "page-down-2", "page-arrange-done-2"] {
        assert!(
            by_key(&tree, key).is_some(),
            "missing arrange control {key}"
        );
    }
    assert!(
        by_key(&tree, "page-up-3").is_none(),
        "only the chosen page shows reorder controls"
    );

    // The inline arrows reorder inside the group without touching updated_ms.
    rt.click("page-down-2");
    rt.frame(DT);
    assert_eq!(group_ids(&rt, work), vec![3, 2, 4]);
    assert!(rt.find("page-up-2").is_some());
    assert_eq!(rt.state.store.note(2).unwrap().updated_ms, updated_before);

    // Arrow keys move the arranged page while the mode stays open.
    rt.key(KeyEvent::from(Key::Down));
    rt.frame(DT);
    assert_eq!(group_ids(&rt, work), vec![3, 4, 2]);
    assert_eq!(rt.state.sidebar_arrange, Some(ArrangeItem::Page(2)));
    rt.key(KeyEvent::from(Key::Up));
    rt.frame(DT);
    assert_eq!(group_ids(&rt, work), vec![3, 2, 4]);
    rt.click("page-up-2"); // click back to the top boundary
    rt.frame(DT);
    assert_eq!(group_ids(&rt, work), vec![2, 3, 4]);
    rt.click("page-up-2"); // already first: stays put
    rt.frame(DT);
    assert_eq!(group_ids(&rt, work), vec![2, 3, 4]);

    // Done exits rearrange mode and hides the inline controls.
    rt.click("page-arrange-done-2");
    rt.frame(DT);
    assert_eq!(rt.state.sidebar_arrange, None);
    assert!(rt.find("page-up-2").is_none());
    assert!(rt.find("page-arrange-done-2").is_none());

    // Escape also exits after double-clicking another page.
    double_click(&mut rt, "page-3");
    assert_eq!(rt.state.sidebar_arrange, Some(ArrangeItem::Page(3)));
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert_eq!(rt.state.sidebar_arrange, None);
    assert!(rt.find("page-up-3").is_none());

    // Double-clicking a group swaps its row actions for up/down/done controls.
    rt.click("page-5");
    rt.frame(DT);
    double_click(&mut rt, &format!("group-row-{work}"));
    assert_eq!(rt.state.sidebar_arrange, Some(ArrangeItem::Group(work)));
    let tree = rt.accessibility_json();
    for key in [
        format!("group-up-{work}"),
        format!("group-down-{work}"),
        format!("group-arrange-done-{work}"),
    ] {
        assert!(
            by_key(&tree, &key).is_some(),
            "missing arrange control {key}"
        );
    }
    assert!(
        by_key(&tree, &format!("group-share-{work}")).is_none(),
        "group row actions are replaced while rearranging"
    );
    rt.click(&format!("group-down-{work}"));
    rt.frame(DT);
    assert_eq!(group_names(&rt), vec!["Personal", "Work", "Archive"]);
    rt.key(KeyEvent::from(Key::Down));
    rt.frame(DT);
    assert_eq!(group_names(&rt), vec!["Personal", "Archive", "Work"]);
    rt.key(KeyEvent::from(Key::Up));
    rt.frame(DT);
    assert_eq!(group_names(&rt), vec!["Personal", "Work", "Archive"]);
    rt.click(&format!("group-up-{work}"));
    rt.frame(DT);
    assert_eq!(group_names(&rt), vec!["Work", "Personal", "Archive"]);
    assert_eq!(archive, rt.state.store.groups[2].id);

    // Done completes group rearrangement too.
    rt.click(&format!("group-arrange-done-{work}"));
    rt.frame(DT);
    assert_eq!(rt.state.sidebar_arrange, None);
    assert!(rt.find(&format!("group-up-{work}")).is_none());
    assert!(rt.find(&format!("group-share-{work}")).is_some());
    assert_eq!(personal, rt.state.store.groups[1].id);

    // Reordering persists in the store JSON.
    double_click(&mut rt, "page-2");
    rt.click("page-down-2");
    rt.frame(DT);
    assert_eq!(group_ids(&rt, work), vec![3, 2, 4]);
    let json = serde_json::to_string(&rt.state.store).unwrap();
    let loaded: sol::model::Store = serde_json::from_str(&json).unwrap();
    assert_eq!(
        loaded
            .notes_in_group(Some(work))
            .iter()
            .map(|note| note.id)
            .collect::<Vec<_>>(),
        vec![3, 2, 4]
    );
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);

    // While searching, results stay flat and cannot enter rearrange mode.
    rt.click("note-search");
    rt.frame(DT);
    type_text(&mut rt, "Kyoto");
    rt.frame(DT);
    assert!(rt.find("page-4").is_some());
    double_click(&mut rt, "page-4");
    assert_eq!(rt.state.sidebar_arrange, None);
    assert!(rt.find("page-up-4").is_none());
}

#[test]
fn sidebar_drag_and_drop_reorders_pages_groups_and_moves_between_groups() {
    let mut rt = demo();
    rt.frame(0.0);
    rt.update(|s, tx| {
        let now = s.now_ms();
        s.store.add_page_group(now, "Work");
        s.store.add_page_group(now, "Personal");
        s.store.add_page_group(now, "Archive");
        let work = s.store.groups[0].id;
        s.store.move_note_to_group(2, Some(work));
        s.store.move_note_to_group(3, Some(work));
        s.store.move_note_to_group(4, Some(work));
        tx.instant();
    });
    rt.frame(DT);
    let work = rt.state.store.groups[0].id;
    let personal = rt.state.store.groups[1].id;
    let archive = rt.state.store.groups[2].id;
    let group_names = |rt: &Runtime<State>| {
        rt.state
            .store
            .groups
            .iter()
            .map(|group| group.name.clone())
            .collect::<Vec<_>>()
    };
    let group_ids = |rt: &Runtime<State>, gid: u64| {
        rt.state
            .store
            .notes_in_group(Some(gid))
            .iter()
            .map(|note| note.id)
            .collect::<Vec<_>>()
    };
    let drag = |rt: &mut Runtime<State>, from: &str, to: &str, offset_y: f32| {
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
        rt.pointer_move(tx, ty + offset_y);
        rt.frame(DT);
        assert_eq!(rt.app_drag_hovered().as_deref(), Some(to));
        assert!(
            rt.state.sidebar_drop.is_some(),
            "hovering {to} should show a drop indicator"
        );
        rt.pointer_up(tx, ty + offset_y);
        rt.frame(DT);
        assert!(!rt.is_app_dragging());
        assert!(rt.state.sidebar_dragging.is_none());
        assert!(rt.state.sidebar_drop.is_none());
        // Let the sidebar's smooth layout settle before the next drag uses its coordinates.
        for _ in 0..30 {
            rt.frame(DT);
        }
    };

    assert_eq!(group_ids(&rt, work), vec![2, 3, 4]);

    // Drop a page on the upper half of another page in the same group: inserted before it.
    drag(&mut rt, "page-4", "page-2", -9.0);
    assert_eq!(group_ids(&rt, work), vec![4, 2, 3]);

    // Drop on the lower half: inserted after the target page.
    drag(&mut rt, "page-2", "page-3", 9.0);
    assert_eq!(group_ids(&rt, work), vec![4, 3, 2]);

    // Drop a page on a group header to move it into that group and expand it.
    rt.click(&format!("group-toggle-{personal}"));
    rt.frame(DT);
    assert!(rt.state.store.page_group(personal).unwrap().collapsed);
    drag(&mut rt, "page-2", &format!("group-row-{personal}"), 0.0);
    assert_eq!(group_ids(&rt, work), vec![4, 3]);
    assert_eq!(group_ids(&rt, personal), vec![2]);
    assert!(
        !rt.state.store.page_group(personal).unwrap().collapsed,
        "dropping a page into a collapsed group should expand it"
    );

    // Drag groups relative to each other.
    drag(
        &mut rt,
        &format!("group-row-{archive}"),
        &format!("group-row-{work}"),
        -9.0,
    );
    assert_eq!(group_names(&rt), vec!["Archive", "Work", "Personal"]);
    drag(
        &mut rt,
        &format!("group-row-{work}"),
        &format!("group-row-{personal}"),
        9.0,
    );
    assert_eq!(group_names(&rt), vec!["Archive", "Personal", "Work"]);

    // A second page dropped on the group header appends after existing pages.
    drag(&mut rt, "page-4", &format!("group-row-{personal}"), 0.0);
    assert_eq!(group_ids(&rt, work), vec![3]);
    assert_eq!(group_ids(&rt, personal), vec![2, 4]);

    // Reordered groups and pages persist in the store JSON.
    let json = serde_json::to_string(&rt.state.store).unwrap();
    let loaded: sol::model::Store = serde_json::from_str(&json).unwrap();
    assert_eq!(
        loaded
            .groups
            .iter()
            .map(|g| g.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Archive", "Personal", "Work"]
    );
    assert_eq!(
        loaded
            .notes_in_group(Some(personal))
            .iter()
            .map(|n| n.id)
            .collect::<Vec<_>>(),
        vec![2, 4]
    );

    // Search results stay flat and do not start a drag.
    rt.click("note-search");
    rt.frame(DT);
    type_text(&mut rt, "Kyoto");
    rt.frame(DT);
    let (sx, sy) = rt.find("page-4").unwrap();
    rt.pointer_down(sx, sy);
    rt.pointer_move(sx + 14.0, sy + 14.0);
    rt.frame(DT);
    assert!(!rt.is_app_dragging());
    rt.pointer_up(sx + 14.0, sy + 14.0);
    rt.frame(DT);
}

#[test]
fn system_notification_actions_snooze_and_dismiss_the_alarm() {
    let click = |action: Option<&str>| Click {
        id: "sol-alarm".into(),
        info: action
            .map(|a| vec![("rune.action".to_string(), a.to_string())])
            .unwrap_or_default(),
    };
    let mut rt = demo();
    rt.update(|s, _| {
        for alarm in &mut s.store.alarms {
            alarm.enabled = alarm.label == "Team standup";
        }
    });
    rt.frame(0.0);
    let standup = rt
        .state
        .store
        .alarms
        .iter()
        .find(|a| a.label == "Team standup")
        .unwrap()
        .id;

    // 09:30 — the High-priority alarm rings.
    set_clock(&mut rt, local_ms(2026, 12, 25, 9, 30, 0));
    assert_eq!(rt.state.ring.as_ref().map(|r| r.alarm_id), Some(standup));
    assert_eq!(rt.state.engine.ringing(), Some(Priority::High));

    // Snooze button on the OS notification: delivered through the queue drained by poll.
    let snooze = click(Some("snooze"));
    assert_eq!(snooze.action(), Some("snooze"));
    assert!(rt.state.handle_notification_click(&snooze));
    rt.frame(DT);
    assert!(
        rt.state.ring.is_none(),
        "Snooze action dismisses the ringing overlay"
    );
    assert_eq!(rt.state.engine.ringing(), None);
    assert!(
        rt.state
            .store
            .alarm(standup)
            .unwrap()
            .snooze_until_ms
            .is_some(),
        "alarm is snoozed for five minutes"
    );

    // 09:35:00 — the snoozed alarm rings again; the Dismiss button on the notification stops it.
    set_clock(&mut rt, local_ms(2026, 12, 25, 9, 35, 0));
    assert_eq!(rt.state.ring.as_ref().map(|r| r.alarm_id), Some(standup));
    let dismiss = click(Some("dismiss"));
    assert_eq!(dismiss.action(), Some("dismiss"));
    assert!(rt.state.handle_notification_click(&dismiss));
    rt.frame(DT);
    assert!(rt.state.ring.is_none(), "Dismiss action ends the alarm");
    assert_eq!(rt.state.engine.ringing(), None);
    assert!(
        rt.state.store.alarm(standup).unwrap().enabled,
        "weekly alarm stays enabled for its next occurrence"
    );

    // Clicking the notification body (no action) brings the hidden window back.
    rt.update(|s, tx| {
        s.tray_available = true;
        s.hidden_to_tray = true;
        tx.instant();
    });
    rt.frame(DT);
    assert!(rt.state.handle_notification_click(&click(None)));
    rt.frame(DT);
    assert!(!rt.state.hidden_to_tray, "body click opens the window");

    // The tray menu also offers Snooze 5 min / Dismiss alarm while ringing.
    set_clock(&mut rt, local_ms(2026, 12, 28, 9, 30, 0));
    assert!(rt.state.ring.is_some());
    assert!(
        rt.state
            .handle_tray_command(sol::tray::TrayCommand::SnoozeAlarm)
    );
    assert!(rt.state.ring.is_none());
    set_clock(&mut rt, local_ms(2026, 12, 28, 9, 35, 0));
    assert!(rt.state.ring.is_some());
    assert!(
        rt.state
            .handle_tray_command(sol::tray::TrayCommand::DismissAlarm)
    );
    assert!(rt.state.ring.is_none());
    assert!(
        !rt.state
            .handle_tray_command(sol::tray::TrayCommand::DismissAlarm),
        "dismissing with no ringing alarm is a harmless no-op"
    );
}

#[test]
fn whats_new_tab_shows_release_notes_author_and_shortcut() {
    let mut rt = demo();
    rt.frame(0.0);

    // Ctrl+5 opens the What's New release-notes tab (twenty-two bundled releases: 0.7.3 … 0.1.0).
    command(&mut rt, '5');
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Releases);
    assert!(rt.find("releases-view").is_some());
    assert!(rt.find("release-0.7.3").is_some());
    assert!(rt.find("release-0.7.2").is_some());
    assert!(rt.find("release-0.7.1").is_some());
    assert!(rt.find("release-0.7.0").is_some());
    assert!(rt.find("release-0.6.9").is_some());
    assert!(rt.find("release-0.6.8").is_some());
    assert!(rt.find("release-0.6.7").is_some());
    assert!(rt.find("release-0.6.6").is_some());
    assert!(rt.find("release-0.6.5").is_some());
    assert!(rt.find("release-0.6.4").is_some());
    assert!(rt.find("release-0.6.3").is_some());
    assert!(rt.find("release-0.6.2").is_some());
    assert!(rt.find("release-0.6.1").is_some());
    assert!(rt.find("release-0.6.0").is_some());
    assert!(rt.find("release-0.5.0").is_some());
    assert!(rt.find("release-0.4.2").is_some());
    assert!(rt.find("release-0.4.1").is_some());
    assert!(rt.find("release-0.4.0").is_some());
    assert!(rt.find("release-0.3.1").is_some());
    assert!(rt.find("release-0.3.0").is_some());
    assert!(rt.find("release-0.2.0").is_some());
    assert!(rt.find("release-0.1.0").is_some());
    let tree = rt.accessibility_json();
    let nav = by_key(&tree, "nav-releases").expect("nav-releases in a11y tree");
    assert_eq!(nav.get("role").and_then(Value::as_str), Some("button"));
    assert_eq!(name_of(nav), "What's New (22)");
    assert!(has_state(nav, "selected"));
    assert!(!has_state(by_key(&tree, "nav-notes").unwrap(), "selected"));

    // Newest release headline, date, version pill, summary, byline and older releases below.
    assert_eq!(
        name_of(by_key(&tree, "releases-title").expect("releases title")),
        "What's New"
    );
    assert!(contains_text(
        by_key(&tree, "release-tag-0.7.3").expect("v0.7.3 version pill"),
        "v0.7.3"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.7.3").expect("v0.7.3 release title")),
        "MCP access & personal keys"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.7.3").expect("v0.7.3 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(&tree, "Latest release · v0.7.3"));
    assert!(contains_text(&tree, "You're running Sol v0.7.3"));
    assert!(contains_text(
        &tree,
        "Connect AI clients like OpenCode or Claude to your Sol account"
    ));
    assert!(contains_text(
        &tree,
        "Turn on Enable MCP in Settings to show your Sol MCP address"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.7.2").expect("v0.7.2 version pill"),
        "v0.7.2"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.7.2").expect("v0.7.2 release title")),
        "Shared to-dos & alarms"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.7.2").expect("v0.7.2 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Share to-dos and to-do groups with permissions"
    ));
    assert!(contains_text(
        &tree,
        "Every to-do and to-do group now has a Share button"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.7.1").expect("v0.7.1 version pill"),
        "v0.7.1"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.7.1").expect("v0.7.1 release title")),
        "Monthly-repeat alarms"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.7.1").expect("v0.7.1 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Alarms can now repeat on a chosen day of every month"
    ));
    assert!(contains_text(&tree, "Choose Monthly in the alarm editor"));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.7.0").expect("v0.7.0 version pill"),
        "v0.7.0"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.7.0").expect("v0.7.0 release title")),
        "Command palette, Quick Capture & calendar polish"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.7.0").expect("v0.7.0 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Sol now has a Ctrl/Cmd+K command palette"
    ));
    assert!(contains_text(
        &tree,
        "Press Ctrl/Cmd+K for a calm command palette"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.9").expect("v0.6.9 version pill"),
        "v0.6.9"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.9").expect("v0.6.9 release title")),
        "Rock-solid Windows CI"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.9").expect("v0.6.9 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Windows CI updater tests no longer flake on fresh connections"
    ));
    assert!(contains_text(
        &tree,
        "The updater mock server now switches accepted sockets back to blocking mode"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.8").expect("v0.6.8 version pill"),
        "v0.6.8"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.8").expect("v0.6.8 release title")),
        "Calm shared-page permissions"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.8").expect("v0.6.8 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Shared-page edit and delete permissions now stay consistent"
    ));
    assert!(contains_text(
        &tree,
        "Pushed collaborative page snapshots now preserve your own effective access"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.7").expect("v0.6.7 version pill"),
        "v0.6.7"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.7").expect("v0.6.7 release title")),
        "Steady shared-page header"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.7").expect("v0.6.7 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Live permission changes on a shared page no longer slide"
    ));
    assert!(contains_text(
        &tree,
        "The shared-page header reserves the Delete button's footprint"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.6").expect("v0.6.6 version pill"),
        "v0.6.6"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.6").expect("v0.6.6 release title")),
        "High-resolution Ocean avatars"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.6").expect("v0.6.6 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Sol now accepts larger Ocean profile photos"
    ));
    assert!(contains_text(
        &tree,
        "Raised the avatar download limit from 2 MiB to 10 MiB"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.5").expect("v0.6.5 version pill"),
        "v0.6.5"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.5").expect("v0.6.5 release title")),
        "Native calendar, realtime push & fresh icons"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.5").expect("v0.6.5 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Sol now has a Month and Upcoming calendar for events"
    ));
    assert!(contains_text(
        &tree,
        "A new Calendar section (Ctrl/Cmd+3) combines personal events"
    ));
    assert!(contains_text(
        &tree,
        "Signed-in Sol clients keep an authenticated WebSocket open"
    ));
    assert!(contains_text(
        &tree,
        "All app icons now use the two-tone Keyline Icons duotone set"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.4").expect("v0.6.4 version pill"),
        "v0.6.4"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.4").expect("v0.6.4 release title")),
        "Guarded time inputs & tactile alarm dials"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.4").expect("v0.6.4 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Alarm and to-do time fields now guard typed input"
    ));
    assert!(contains_text(
        &tree,
        "The alarm editor replaces the old Hour / 5 min steppers"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.3").expect("v0.6.3 version pill"),
        "v0.6.3"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.3").expect("v0.6.3 release title")),
        "Undo, reminders, comments, Markdown & auto-updates"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.3").expect("v0.6.3 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Sol gains undo/redo, Trash and page history"
    ));
    assert!(contains_text(
        &tree,
        "Sol now downloads new releases automatically in the background"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.2").expect("v0.6.2 version pill"),
        "v0.6.2"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.2").expect("v0.6.2 release title")),
        "Drag-and-drop rearranging & sharing permissions"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.2").expect("v0.6.2 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Sidebar pages and groups can be dragged again to rearrange"
    ));
    assert!(contains_text(
        &tree,
        "Drag any sidebar page onto another page to place it before or after"
    ));
    assert!(contains_text(
        &tree,
        "Each invitation now has a permission: View only, Can edit, or Can edit & delete"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.1").expect("v0.6.1 version pill"),
        "v0.6.1"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.1").expect("v0.6.1 release title")),
        "Production sync built in"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.1").expect("v0.6.1 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Official Sol builds now connect to the production Sol backend automatically"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.6.0").expect("v0.6.0 version pill"),
        "v0.6.0"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.6.0").expect("v0.6.0 release title")),
        "Ocean accounts, sync, sharing & invitations"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.6.0").expect("v0.6.0 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Sol now signs in with Ocean to sync across devices"
    ));
    assert!(contains_text(
        &tree,
        "Invitations appear in the recipient's sidebar with Accept and Decline"
    ));
    assert!(contains_text(
        &tree,
        "Double-click any page or group row in the sidebar"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.5.0").expect("v0.5.0 version pill"),
        "v0.5.0"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.5.0").expect("v0.5.0 release title")),
        "Groups for to-dos & alarms, and motion polish"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.5.0").expect("v0.5.0 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "To-dos and alarms can now live in collapsible groups"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.4.2").expect("v0.4.2 version pill"),
        "v0.4.2"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.4.2").expect("v0.4.2 release title")),
        "Clickable links & scrollable editor"
    );
    assert!(contains_text(
        by_key(&tree, "release-tag-0.4.1").expect("v0.4.1 version pill"),
        "v0.4.1"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.4.1").expect("v0.4.1 release title")),
        "Windows update fix & page reordering"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.4.1").expect("v0.4.1 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Fixes the Windows update-check TLS error, and pages and groups can now be reordered"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.4.0").expect("v0.4.0 version pill"),
        "v0.4.0"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.4.0").expect("v0.4.0 release title")),
        "Page groups"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.4.0").expect("v0.4.0 release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Organize pages into collapsible groups"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.3.1").expect("v0.3.1 version pill"),
        "v0.3.1"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.3.1").expect("release title")),
        "SOL icon, clean title bar & alarm notifications"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.3.1").expect("release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        &tree,
        "Sol shows its real SOL logo and a clean Windows title bar"
    ));
    assert!(contains_text(
        by_key(&tree, "release-tag-0.3.0").expect("v0.3.0 version pill"),
        "v0.3.0"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.3.0").expect("v0.3.0 release title")),
        "Windows installer & a cleaner start"
    );
    assert!(contains_text(
        by_key(&tree, "release-tag-0.2.0").expect("previous version pill"),
        "v0.2.0"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.2.0").expect("previous release title")),
        "Background alarms & What's New"
    );
    assert_eq!(
        name_of(by_key(&tree, "release-author-line-0.2.0").expect("previous release byline")),
        "By Fahad Bhuiyan"
    );
    assert!(contains_text(
        by_key(&tree, "release-tag-0.1.0").expect("first version pill"),
        "v0.1.0"
    ));
    assert_eq!(
        name_of(by_key(&tree, "release-title-0.1.0").expect("first release title")),
        "First release"
    );

    // What's new highlights from v0.3.0 and the carried-over v0.2.0 / v0.1.0 notes.
    for needle in [
        "To-dos can be grouped: create groups from the To-dos toolbar",
        "Alarms can be grouped too: create alarm groups from the Alarms toolbar",
        "Dialogs, backdrops and toasts spring in with fade and scale",
        "The ringing alarm pulses with a priority-coloured glow",
        "Bare https:// and http:// URLs plus Markdown [label](url) and mailto: links are now clickable",
        "Preview text is selectable: drag across paragraphs",
        "The Edit body grows with the note and the page scrolls with the mouse wheel",
        "The Windows release pipeline is wired for SignPath Foundation signing",
        "Pages can be reordered up or down inside their group",
        "Groups can be moved up or down among the other groups",
        "Manual order is saved with your data",
        "Windows builds now explicitly attach the native Schannel TLS connector",
        "If you are on v0.3.1 or v0.4.0 on Windows",
        "New group button next to Pages creates a named group",
        "Rename or delete a group from its row",
        "Search finds matching pages across every group",
        "Alarm rings now pop up a system notification with buttons",
        "The tray menu also shows Snooze 5 min and Dismiss alarm at the top while an alarm is ringing.",
        "Sol.exe now embeds the SOL logo",
        "Every window also sets the SOL logo as its live window icon",
        "Windows uses a clean Rune-drawn title bar",
        "Download Sol-0.3.0-Windows-x64-Setup.exe for a proper install",
        "Release builds on Windows are GUI apps now — no terminal window opens behind Sol.",
        "New installations start with a single Welcome page",
        "The sidebar tagline now reads",
        "Closing the window hides Sol in the system tray instead of quitting",
        "New What's New tab in the sidebar (or Ctrl+4)",
        "Author card credits Fahad Bhuiyan (@eXeis-ixt)",
        "Formatted Preview opens by default",
        "Four priorities — Low, Medium, High and Critical",
        "Calendar date picker for one-shot alarms",
    ] {
        assert!(
            contains_text(&tree, needle),
            "release notes should mention {needle:?}"
        );
    }

    // Author card: name, handle, role, organisation and repository.
    let author = by_key(&tree, "release-author").expect("author card");
    assert!(contains_text(author, "Fahad Bhuiyan"));
    assert!(contains_text(author, "FB"), "avatar initials");
    assert!(contains_text(author, "@eXeis-ixt"));
    assert!(contains_text(author, "Author & maintainer"));
    assert!(contains_text(author, "AntlersLabs"));
    assert!(contains_text(author, "github.com/AntlersLabs/sol"));
    assert!(by_key(&tree, "release-credits").is_some());

    // Ctrl+N does nothing on the release-notes tab (it creates no notes/alarms there).
    let notes_before = rt.state.store.notes.len();
    command(&mut rt, 'n');
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Releases);
    assert_eq!(rt.state.store.notes.len(), notes_before);

    // When a newer release is known, the tab points to it above the bundled notes.
    rt.update(|s, tx| {
        s.update.info = Some(sol::updater::UpdateInfo {
            tag: "v0.7.1".into(),
            version: "0.7.1".into(),
            html_url: "https://github.com/AntlersLabs/sol/releases/tag/v0.7.1".into(),
            asset_name: "Sol-0.7.1-x86_64-linux".into(),
            asset_url: "https://example.invalid/Sol".into(),
            asset_size: 10,
            asset_digest: None,
            platform: sol::updater::Platform::LinuxBinary,
            install_target: std::path::PathBuf::from("/tmp/sol"),
        });
        s.update.phase = UpdatePhase::Available;
        tx.instant();
    });
    rt.frame(DT);
    let tree = rt.accessibility_json();
    let notice = by_key(&tree, "release-update-notice").expect("update notice");
    assert!(contains_text(notice, "v0.7.1 is available"));
    assert!(contains_text(notice, "A newer release is ready to install"));
    rt.update(|s, tx| {
        s.update.info = None;
        s.update.phase = UpdatePhase::UpToDate;
        tx.instant();
    });
    rt.frame(DT);
    assert!(rt.find("release-update-notice").is_none());

    // Ctrl+1 returns to Notes.
    command(&mut rt, '1');
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Notes);
}

#[test]
fn page_groups_create_rename_move_collapse_search_and_delete() {
    let mut rt = demo();
    rt.frame(0.0);

    // The Pages header has a New group button; Esc closes the dialog without creating anything.
    assert!(rt.find("new-group").is_some());
    rt.click("new-group");
    rt.frame(DT);
    assert!(rt.state.group_editor.is_some());
    let tree = rt.accessibility_json();
    let dialog = by_key(&tree, "group-editor-dialog").expect("group editor dialog");
    assert_eq!(dialog.get("role").and_then(Value::as_str), Some("dialog"));
    assert!(has_state(dialog, "modal"));
    assert!(contains_text(&tree, "New group"));
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert!(rt.state.group_editor.is_none());
    assert!(rt.find("group-editor-dialog").is_none());

    // Empty names are rejected with an inline error and the dialog stays open.
    rt.click("new-group");
    rt.frame(DT);
    rt.click("group-save");
    rt.frame(DT);
    assert!(rt.state.group_editor.is_some());
    let tree = rt.accessibility_json();
    if let Some(err) = by_key(&tree, "group-error") {
        assert_eq!(err.get("role").and_then(Value::as_str), Some("alert"));
    }
    assert!(contains_text(&tree, "Give the group a name."));

    // Typing the name and pressing Enter creates the group.
    type_text(&mut rt, "Work");
    press_enter(&mut rt);
    rt.frame(DT);
    assert!(
        rt.state.group_editor.is_none(),
        "Enter saves the group dialog"
    );
    let work = rt
        .state
        .store
        .groups
        .iter()
        .find(|g| g.name == "Work")
        .expect("Work group created")
        .id;
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, &format!("group-row-{work}")).is_some());
    assert_eq!(
        name_of(by_key(&tree, &format!("group-name-{work}")).unwrap()),
        "Work"
    );
    assert_eq!(
        name_of(by_key(&tree, &format!("group-count-{work}")).unwrap()),
        "0"
    );
    assert!(by_key(&tree, &format!("group-empty-{work}")).is_some());
    assert!(
        contains_text(&tree, "New page in Work"),
        "empty groups offer a New page action"
    );

    // Create a page directly inside the group; it is selected, in Edit mode and focused on title.
    rt.click(&format!("group-new-page-{work}"));
    rt.frame(DT);
    let groceries = rt.state.selected_note.expect("new page selected");
    assert_eq!(rt.state.store.note(groceries).unwrap().group_id, Some(work));
    assert!(!rt.state.note_preview);
    type_text(&mut rt, "Groceries");
    rt.frame(DT);
    assert_eq!(rt.state.store.note(groceries).unwrap().title, "Groceries");
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, &format!("group-count-{work}")).unwrap()),
        "1"
    );
    assert!(by_key(&tree, &format!("page-{groceries}")).is_some());
    assert!(by_key(&tree, &format!("group-empty-{work}")).is_none());

    // Move an existing ungrouped page into Work through the page toolbar picker.
    rt.click("page-2");
    rt.frame(DT);
    assert_eq!(rt.state.selected_note, Some(2));
    assert_eq!(rt.state.store.note(2).unwrap().group_id, None);
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "note-group").expect("group button")),
        "Move page to group"
    );
    rt.click("note-group");
    rt.frame(DT);
    assert_eq!(rt.state.group_picker, Some(GroupPick::Page(2)));
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "group-picker-dialog").is_some());
    assert!(has_state(
        by_key(&tree, "pick-group-none").expect("ungrouped option"),
        "selected"
    ));
    assert!(by_key(&tree, &format!("pick-group-{work}")).is_some());
    rt.click(&format!("pick-group-{work}"));
    rt.frame(DT);
    assert!(rt.state.group_picker.is_none());
    assert_eq!(rt.state.store.note(2).unwrap().group_id, Some(work));
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "note-group").unwrap()),
        "Page group: Work. Change group"
    );
    assert!(contains_text(&tree, "Product sync — Dec 18"));
    assert_eq!(
        name_of(by_key(&tree, &format!("group-count-{work}")).unwrap()),
        "2"
    );

    // Create another group straight from the picker; the page being moved lands in it.
    rt.click("note-group");
    rt.frame(DT);
    rt.click("pick-group-new");
    rt.frame(DT);
    assert!(rt.state.group_picker.is_none());
    assert!(rt.state.group_editor.is_some());
    type_text(&mut rt, "Personal");
    rt.click("group-save");
    rt.frame(DT);
    let personal = rt
        .state
        .store
        .groups
        .iter()
        .find(|g| g.name == "Personal")
        .expect("Personal group created from picker")
        .id;
    assert_eq!(rt.state.store.note(2).unwrap().group_id, Some(personal));
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, &format!("group-count-{personal}")).unwrap()),
        "1"
    );
    assert_eq!(
        name_of(by_key(&tree, &format!("group-count-{work}")).unwrap()),
        "1"
    );

    // Rename Work -> Projects through the group's edit button.
    rt.click(&format!("group-rename-{work}"));
    rt.frame(DT);
    assert_eq!(rt.state.group_editor.as_ref().unwrap().name.text, "Work");
    rt.update(|s, tx| {
        s.group_editor
            .as_mut()
            .unwrap()
            .name
            .replace_text("Projects");
        tx.instant();
    });
    rt.click("group-save");
    rt.frame(DT);
    assert_eq!(rt.state.store.page_group(work).unwrap().name, "Projects");
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, &format!("group-name-{work}")).unwrap()),
        "Projects"
    );

    // Collapse Projects: its page disappears from the sidebar, but search still finds it.
    rt.click(&format!("group-toggle-{work}"));
    rt.frame(DT);
    assert!(rt.state.store.page_group(work).unwrap().collapsed);
    assert!(rt.find(&format!("page-{groceries}")).is_none());
    assert!(rt.find(&format!("group-new-page-{work}")).is_none());
    assert!(rt.find(&format!("group-row-{work}")).is_some());
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, &format!("group-toggle-{work}")).unwrap()),
        "Expand group Projects"
    );
    rt.click("note-search");
    rt.frame(DT);
    type_text(&mut rt, "Groceries");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(
        by_key(&tree, &format!("page-{groceries}")).is_some(),
        "search shows matching pages even inside collapsed groups"
    );
    rt.update(|s, tx| {
        s.note_search.replace_text("");
        tx.instant();
    });
    rt.frame(DT);
    assert!(rt.find(&format!("page-{groceries}")).is_none());

    // Expand again and move Groceries out to Ungrouped.
    rt.click(&format!("group-toggle-{work}"));
    rt.frame(DT);
    rt.click(&format!("page-{groceries}"));
    rt.frame(DT);
    rt.click("note-group");
    rt.frame(DT);
    rt.click("pick-group-none");
    rt.frame(DT);
    assert_eq!(rt.state.store.note(groceries).unwrap().group_id, None);
    assert_eq!(
        name_of(by_key(&rt.accessibility_json(), &format!("group-count-{work}")).unwrap()),
        "0"
    );

    // Deleting Personal keeps its page — it just becomes ungrouped.
    rt.click(&format!("group-delete-{personal}"));
    rt.frame(DT);
    assert!(rt.state.store.page_group(personal).is_none());
    assert!(
        rt.state.store.note(2).is_some(),
        "deleting a group never deletes its pages"
    );
    assert_eq!(rt.state.store.note(2).unwrap().group_id, None);
    assert!(rt.find(&format!("group-row-{personal}")).is_none());
    assert!(rt.find("page-2").is_some());
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(m, _)| m.contains("pages kept"))
    );
}

#[test]
fn motion_effects_modal_toast_theme_ring_and_mode_transitions() {
    let mut rt = demo();
    rt.frame(0.0);

    // Settings dialog enters with a fade/scale transition and settles.
    rt.click("open-settings");
    rt.frame(DT);
    assert!(rt.find("settings-dialog").is_some());
    assert!(
        rt.animating,
        "modal entrance transition should be animating"
    );
    for _ in 0..40 {
        rt.frame(DT);
    }
    assert!(!rt.animating, "modal entrance should settle");
    assert_eq!(
        rt.presented("settings-dialog").expect("settled dialog").0[2],
        480.0
    );

    // Theme switching uses the colour spring: the palette changes and colour motion runs.
    rt.click("theme-light");
    rt.frame(DT);
    assert!(!rt.state.dark(true), "theme switched to Light");
    assert!(
        rt.animating,
        "colour motion should animate the palette change"
    );
    for _ in 0..60 {
        rt.frame(DT);
    }
    assert!(!rt.animating, "colour spring should settle");
    rt.click("settings-done");
    rt.frame(DT);
    assert!(!rt.state.settings_open);
    assert!(rt.find("settings-dialog").is_none());

    // Cycling the theme from the sidebar shows the spring-in toast.
    rt.click("theme-toggle");
    rt.frame(DT);
    assert!(rt.find("toast").is_some(), "theme toast should appear");
    assert!(rt.animating, "toast entrance should animate");
    for _ in 0..30 {
        rt.frame(DT);
    }

    // Preview <-> Edit pane transitions.
    rt.click("nav-notes");
    for _ in 0..30 {
        rt.frame(DT);
    }
    rt.click("mode-write");
    rt.frame(DT);
    assert!(rt.find("note-body").is_some());
    assert!(rt.animating, "Edit pane entrance should animate");
    for _ in 0..30 {
        rt.frame(DT);
    }
    rt.click("mode-preview");
    rt.frame(DT);
    assert!(rt.find("note-preview").is_some());
    assert!(rt.animating, "Preview pane entrance should animate");
    for _ in 0..30 {
        rt.frame(DT);
    }

    // Section switch (Ctrl+2 to To-dos) fades/rises the incoming page.
    command(&mut rt, '2');
    assert!(rt.animating, "section entrance should animate");
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Todos);
    for _ in 0..30 {
        rt.frame(DT);
    }

    // The next-alarm countdown is rendered with rolling text.
    rt.click("nav-alarms");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "next-countdown").is_some());
    assert!(contains_text(&tree, "in 59m 30s"));

    // Ringing overlay runs a continuous pulse/glow loop until dismissed.
    set_clock(&mut rt, local_ms(2026, 12, 25, 9, 30, 0));
    assert_eq!(rt.state.ring.as_ref().map(|r| r.alarm_id), Some(14));
    assert!(rt.find("ring-overlay").is_some());
    for _ in 0..90 {
        rt.frame(DT);
    }
    assert!(
        rt.animating,
        "ringing card pulse loop should keep animating"
    );
    rt.click("ring-dismiss");
    rt.frame(DT);
    assert!(rt.state.ring.is_none());
    for _ in 0..60 {
        rt.frame(DT);
    }
    assert!(
        !rt.animating,
        "after dismissing, pulse loop and exits should rest"
    );
}

#[test]
fn todo_groups_create_add_move_collapse_sort_and_delete() {
    let mut rt = demo();
    rt.frame(0.0);
    rt.click("nav-todos");
    rt.frame(DT);

    // Toolbar offers New group; the add row has a target-group pill defaulting to Ungrouped.
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "new-todo-group").expect("New group button")),
        "New group"
    );
    assert_eq!(
        name_of(by_key(&tree, "todo-group-target").expect("group target pill")),
        "Group for new to-dos: Ungrouped. Click to change"
    );

    // Create a group through the modal.
    rt.click("new-todo-group");
    rt.frame(DT);
    assert!(rt.state.group_editor.is_some());
    assert!(contains_text(&rt.accessibility_json(), "New group"));
    type_text(&mut rt, "Work");
    press_enter(&mut rt);
    rt.frame(DT);
    let work = rt
        .state
        .store
        .todo_groups
        .iter()
        .find(|g| g.name == "Work")
        .expect("Work to-do group created")
        .id;
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, &format!("todo-group-row-{work}")).is_some());
    assert_eq!(
        name_of(by_key(&tree, &format!("todo-group-name-{work}")).unwrap()),
        "Work"
    );
    assert_eq!(
        name_of(by_key(&tree, &format!("todo-group-count-{work}")).unwrap()),
        "0"
    );
    assert!(by_key(&tree, &format!("todo-group-empty-{work}")).is_some());
    assert_eq!(
        name_of(by_key(&tree, &format!("todo-group-toggle-{work}")).unwrap()),
        "Collapse group Work"
    );

    // New to-do in Work targets the group, expands it and focuses the add input.
    rt.click(&format!("todo-group-new-{work}"));
    rt.frame(DT);
    assert_eq!(rt.state.todo_new_group, Some(work));
    type_text(&mut rt, "Ship release notes");
    press_enter(&mut rt);
    rt.frame(DT);
    let first = rt.state.store.todos.last().unwrap().clone();
    assert_eq!(first.title, "Ship release notes");
    assert_eq!(first.group_id, Some(work));
    assert_eq!(rt.state.todo_new_group, Some(work), "target stays sticky");

    // Add another to-do in the same group, then pick Ungrouped for a third.
    type_text(&mut rt, "Update changelog");
    press_enter(&mut rt);
    rt.frame(DT);
    let second = rt.state.store.todos.last().unwrap().clone();
    assert_eq!(second.group_id, Some(work));
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, &format!("todo-group-count-{work}")).unwrap()),
        "2"
    );
    assert_eq!(
        name_of(by_key(&tree, &format!("todo-move-{}", first.id)).unwrap()),
        "Move to-do to group"
    );

    rt.click("todo-group-target");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "group-picker-dialog").is_some());
    assert!(contains_text(&tree, "Group for new to-dos"));
    assert!(has_state(
        by_key(&tree, &format!("pick-group-{work}")).expect("current group option"),
        "selected"
    ));
    rt.click("pick-group-none");
    rt.frame(DT);
    assert_eq!(rt.state.todo_new_group, None);
    type_text(&mut rt, "Loose task");
    press_enter(&mut rt);
    rt.frame(DT);
    let loose = rt.state.store.todos.last().unwrap().clone();
    assert_eq!(loose.group_id, None);

    // Move an existing ungrouped to-do into Work via its row folder button.
    rt.click("todo-move-10");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "Move to-do to group"));
    rt.click(&format!("pick-group-{work}"));
    rt.frame(DT);
    assert_eq!(rt.state.store.todo(10).unwrap().group_id, Some(work));
    assert_eq!(
        name_of(
            by_key(
                &rt.accessibility_json(),
                &format!("todo-group-count-{work}")
            )
            .unwrap()
        ),
        "3"
    );

    // Create a second group from the picker while moving loose into it.
    rt.click(&format!("todo-move-{}", loose.id));
    rt.frame(DT);
    rt.click("pick-group-new");
    rt.frame(DT);
    assert!(rt.state.group_editor.is_some());
    type_text(&mut rt, "Errands");
    rt.click("group-save");
    rt.frame(DT);
    let errands = rt
        .state
        .store
        .todo_groups
        .iter()
        .find(|g| g.name == "Errands")
        .expect("Errands created from picker")
        .id;
    assert_eq!(
        rt.state.store.todo(loose.id).unwrap().group_id,
        Some(errands)
    );

    // Reorder groups up/down; group counts and order update.
    let group_ids = |rt: &Runtime<State>| {
        rt.state
            .store
            .todo_groups
            .iter()
            .map(|g| g.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(group_ids(&rt), vec![work, errands]);
    rt.click(&format!("todo-group-up-{errands}"));
    rt.frame(DT);
    assert_eq!(group_ids(&rt), vec![errands, work]);
    rt.click(&format!("todo-group-down-{errands}"));
    rt.frame(DT);
    assert_eq!(group_ids(&rt), vec![work, errands]);

    // Manual sort reorders inside the group without touching ungrouped rows.
    rt.click("sort-manual");
    rt.frame(DT);
    let group_ids_before: Vec<u64> = rt
        .state
        .visible_todos_in_group(Some(work))
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(group_ids_before, vec![10, first.id, second.id]);
    let u = rt.state.visible_todos_in_group(None);
    let ungrouped_before: Vec<u64> = u.iter().map(|t| t.id).collect();
    rt.click(&format!("todo-down-{}", group_ids_before[0]));
    rt.frame(DT);
    let group_ids_after: Vec<u64> = rt
        .state
        .visible_todos_in_group(Some(work))
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(group_ids_after, vec![first.id, 10, second.id]);
    let ungrouped_after: Vec<u64> = rt
        .state
        .visible_todos_in_group(None)
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ungrouped_before, ungrouped_after);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, &format!("todo-group-{work}")).is_some());

    // Rename Work -> Office.
    rt.click(&format!("todo-group-rename-{work}"));
    rt.frame(DT);
    assert_eq!(rt.state.group_editor.as_ref().unwrap().name.text, "Work");
    rt.update(|s, tx| {
        s.group_editor.as_mut().unwrap().name.replace_text("Office");
        tx.instant();
    });
    rt.click("group-save");
    rt.frame(DT);
    assert_eq!(
        rt.state.store.group(GroupKind::Todos, work).unwrap().name,
        "Office"
    );

    // Collapse hides rows and the New to-do action; expanding brings them back.
    rt.click(&format!("todo-group-toggle-{work}"));
    rt.frame(DT);
    assert!(
        rt.state
            .store
            .group(GroupKind::Todos, work)
            .unwrap()
            .collapsed
    );
    assert!(rt.find(&format!("todo-row-{}", first.id)).is_none());
    assert!(rt.find(&format!("todo-group-new-{work}")).is_none());
    assert_eq!(
        name_of(
            by_key(
                &rt.accessibility_json(),
                &format!("todo-group-toggle-{work}")
            )
            .unwrap()
        ),
        "Expand group Office"
    );
    rt.click(&format!("todo-group-toggle-{work}"));
    rt.frame(DT);
    assert!(rt.find(&format!("todo-row-{}", first.id)).is_some());

    // Move a to-do back out to Ungrouped through its picker.
    rt.click(&format!("todo-move-{}", first.id));
    rt.frame(DT);
    rt.click("pick-group-none");
    rt.frame(DT);
    assert_eq!(rt.state.store.todo(first.id).unwrap().group_id, None);

    // Deleting a group keeps its to-dos and ungroups them.
    rt.click(&format!("todo-group-delete-{work}"));
    rt.frame(DT);
    assert!(rt.state.store.group(GroupKind::Todos, work).is_none());
    assert_eq!(rt.state.store.todo(second.id).unwrap().group_id, None);
    assert_eq!(rt.state.store.todo(10).unwrap().group_id, None);
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(m, _)| m.contains("to-dos kept"))
    );
}

#[test]
fn alarm_groups_create_assign_collapse_reorder_and_delete() {
    let mut rt = demo();
    rt.frame(0.0);
    // A taller viewport keeps every group row and control clickable without scrolling.
    rt.set_viewport((1240.0, 1400.0), 1.0);
    rt.frame(DT);
    rt.click("nav-alarms");
    rt.frame(DT);

    // New group button in the alarms toolbar.
    let tree = rt.accessibility_json();
    assert_eq!(
        name_of(by_key(&tree, "new-alarm-group").expect("New group button")),
        "New group"
    );
    rt.click("new-alarm-group");
    rt.frame(DT);
    assert!(rt.state.group_editor.is_some());
    type_text(&mut rt, "Mornings");
    press_enter(&mut rt);
    rt.frame(DT);
    let mornings = rt
        .state
        .store
        .alarm_groups
        .iter()
        .find(|g| g.name == "Mornings")
        .expect("Mornings group created")
        .id;
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, &format!("alarm-group-row-{mornings}")).is_some());
    assert_eq!(
        name_of(by_key(&tree, &format!("alarm-group-name-{mornings}")).unwrap()),
        "Mornings"
    );
    assert_eq!(
        name_of(by_key(&tree, &format!("alarm-group-count-{mornings}")).unwrap()),
        "0"
    );
    assert!(by_key(&tree, &format!("alarm-group-empty-{mornings}")).is_some());

    // New alarm in Mornings opens the editor with that group selected.
    rt.click(&format!("alarm-group-new-{mornings}"));
    rt.frame(DT);
    let ed = rt.state.alarm_editor.as_ref().expect("editor open");
    assert_eq!(ed.group_id, Some(mornings));
    let tree = rt.accessibility_json();
    assert!(has_state(
        by_key(&tree, &format!("alarm-group-option-{mornings}")).expect("group chip"),
        "selected"
    ));
    assert!(!has_state(
        by_key(&tree, "alarm-group-option-none").expect("ungrouped chip"),
        "selected"
    ));
    rt.click("alarm-label");
    rt.frame(DT);
    type_text(&mut rt, "Wake up");
    rt.click("alarm-save");
    rt.frame(DT);
    let saved = rt.state.store.alarms.last().unwrap().clone();
    assert_eq!(saved.label, "Wake up");
    assert_eq!(saved.group_id, Some(mornings));
    assert_eq!(
        name_of(
            by_key(
                &rt.accessibility_json(),
                &format!("alarm-group-count-{mornings}")
            )
            .unwrap()
        ),
        "1"
    );
    assert_eq!(
        name_of(
            by_key(
                &rt.accessibility_json(),
                &format!("alarm-move-{}", saved.id)
            )
            .unwrap()
        ),
        "Move alarm to group"
    );

    // Editing an existing alarm shows its group and lets us change it with the chips.
    rt.click("alarm-edit-14");
    rt.frame(DT);
    assert_eq!(rt.state.alarm_editor.as_ref().unwrap().group_id, None);
    rt.click(&format!("alarm-group-option-{mornings}"));
    rt.frame(DT);
    assert_eq!(
        rt.state.alarm_editor.as_ref().unwrap().group_id,
        Some(mornings)
    );
    rt.click("alarm-save");
    rt.frame(DT);
    assert_eq!(rt.state.store.alarm(14).unwrap().group_id, Some(mornings));

    // Move another alarm in through the row folder picker.
    rt.click("alarm-move-13");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "Move alarm to group"));
    rt.click(&format!("pick-group-{mornings}"));
    rt.frame(DT);
    assert_eq!(rt.state.store.alarm(13).unwrap().group_id, Some(mornings));
    assert_eq!(
        name_of(
            by_key(
                &rt.accessibility_json(),
                &format!("alarm-group-count-{mornings}")
            )
            .unwrap()
        ),
        "3"
    );

    // Rename, reorder and collapse.
    rt.click(&format!("alarm-group-rename-{mornings}"));
    rt.frame(DT);
    rt.update(|s, tx| {
        s.group_editor.as_mut().unwrap().name.replace_text("Early");
        tx.instant();
    });
    rt.click("group-save");
    rt.frame(DT);
    assert_eq!(
        rt.state
            .store
            .group(GroupKind::Alarms, mornings)
            .unwrap()
            .name,
        "Early"
    );
    rt.click(&format!("alarm-group-toggle-{mornings}"));
    rt.frame(DT);
    assert!(
        rt.state
            .store
            .group(GroupKind::Alarms, mornings)
            .unwrap()
            .collapsed
    );
    assert!(rt.find("alarm-row-14").is_none());
    assert!(rt.find(&format!("alarm-group-new-{mornings}")).is_none());
    rt.click(&format!("alarm-group-toggle-{mornings}"));
    rt.frame(DT);
    assert!(rt.find("alarm-row-14").is_some());

    // Second group + reordering groups.
    rt.click("new-alarm-group");
    rt.frame(DT);
    type_text(&mut rt, "Evening");
    press_enter(&mut rt);
    rt.frame(DT);
    let evening = rt
        .state
        .store
        .alarm_groups
        .iter()
        .find(|g| g.name == "Evening")
        .unwrap()
        .id;
    assert_eq!(
        rt.state
            .store
            .alarm_groups
            .iter()
            .map(|g| g.id)
            .collect::<Vec<_>>(),
        vec![mornings, evening]
    );
    rt.click(&format!("alarm-group-up-{evening}"));
    rt.frame(DT);
    assert_eq!(
        rt.state
            .store
            .alarm_groups
            .iter()
            .map(|g| g.id)
            .collect::<Vec<_>>(),
        vec![evening, mornings]
    );

    // Move an alarm out to Ungrouped; deleting a group keeps its alarms.
    rt.click("alarm-move-13");
    rt.frame(DT);
    rt.click("pick-group-none");
    rt.frame(DT);
    assert_eq!(rt.state.store.alarm(13).unwrap().group_id, None);
    rt.click(&format!("alarm-group-delete-{mornings}"));
    rt.frame(DT);
    assert!(rt.state.store.group(GroupKind::Alarms, mornings).is_none());
    assert_eq!(rt.state.store.alarm(14).unwrap().group_id, None);
    assert_eq!(rt.state.store.alarm(saved.id).unwrap().group_id, None);
    assert!(rt.state.store.alarm(14).is_some());
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(m, _)| m.contains("alarms kept"))
    );
}

#[test]
fn close_to_tray_keeps_alarms_running_and_handles_tray_commands() {
    let mut rt = demo();
    // Keep only Team standup enabled so clock jumps only trip that alarm.
    rt.update(|s, _| {
        for alarm in &mut s.store.alarms {
            alarm.enabled = alarm.label == "Team standup";
        }
    });
    rt.frame(0.0);

    // No tray available yet: closing is a normal quit.
    assert!(!rt.state.tray_available);
    assert!(!rt.state.should_hide_on_close());
    assert_eq!(rt.state.handle_close_request(), CloseResponse::Close);
    assert!(!rt.state.hidden_to_tray);

    // With a tray icon, closing tucks Sol into the tray instead of exiting.
    rt.update(|s, tx| {
        s.tray_available = true;
        tx.instant();
    });
    rt.frame(DT);
    assert!(rt.state.should_hide_on_close());
    assert_eq!(rt.state.handle_close_request(), CloseResponse::Defer);
    assert!(rt.state.hidden_to_tray);

    // Tray menu commands arrive through the channel and are drained by poll.
    let (sender, receiver) = mpsc::channel();
    rt.update(|s, tx| {
        s.tray_rx = Some(receiver);
        tx.instant();
    });
    rt.frame(DT);
    assert!(!rt.state.store.settings.muted);
    sender.send(TrayCommand::ToggleMute).unwrap();
    rt.frame(DT);
    assert!(rt.state.store.settings.muted);
    assert!(rt.state.dirty);
    sender.send(TrayCommand::ToggleMute).unwrap();
    rt.frame(DT);
    assert!(!rt.state.store.settings.muted);

    // Open clears the hidden flag (the real AppHandle show is skipped in headless state).
    sender
        .send(TrayCommand::Open {
            token: Some("wayland-token".into()),
        })
        .unwrap();
    rt.frame(DT);
    assert!(!rt.state.hidden_to_tray);

    // Hide again, then let the 09:30 Team standup alarm come due: the alarm rings and the
    // hidden window is revealed again (in a real session AppHandle::open shows it in front).
    assert_eq!(rt.state.handle_close_request(), CloseResponse::Defer);
    assert!(rt.state.hidden_to_tray);
    set_clock(&mut rt, local_ms(2026, 12, 25, 9, 30, 0));
    assert!(rt.state.ring.is_some(), "hidden Sol still rings alarms");
    assert!(
        !rt.state.hidden_to_tray,
        "ringing brings the window back from the tray"
    );
    assert!(rt.find("ring-overlay").is_some());
    assert!(rt.find("ring-dismiss").is_some());

    // Quit from the tray saves and asks the app to quit (no real AppHandle in this test).
    rt.click("ring-dismiss");
    rt.frame(DT);
    sender.send(TrayCommand::Quit).unwrap();
    rt.frame(DT);
    assert!(rt.state.quit_requested);

    // Turning the setting off makes closing quit even with a tray icon present.
    rt.update(|s, tx| {
        s.quit_requested = false;
        s.tray_available = true;
        s.hidden_to_tray = false;
        tx.instant();
    });
    rt.frame(DT);
    rt.update(|s, _| {
        if s.store.settings.close_to_tray {
            s.toggle_close_to_tray();
        }
    });
    rt.frame(DT);
    assert!(!rt.state.store.settings.close_to_tray);
    assert!(!rt.state.should_hide_on_close());
    assert_eq!(rt.state.handle_close_request(), CloseResponse::Close);
    assert!(!rt.state.hidden_to_tray);

    // A tray host notification is remembered for the Settings hint.
    sender.send(TrayCommand::HostShown(false)).unwrap();
    rt.frame(DT);
    assert_eq!(rt.state.tray_host_shown, Some(false));

    // The tray menu is the expected Open / Quick capture / Mute / Quit set.
    let items = sol::tray::menu(true, false);
    assert!(matches!(&items[0], TrayItem::Action { label, .. } if label == "Open Sol"));
    assert!(matches!(&items[1], TrayItem::Action { label, .. } if label == "Quick capture…"));
    assert!(matches!(&items[2], TrayItem::Check { checked: true, .. }));
    assert!(matches!(&items[4], TrayItem::Action { label, .. } if label == "Quit Sol"));
}
