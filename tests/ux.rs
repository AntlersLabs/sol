//! Headless UX integration tests: command palette, quick capture, clipboard paste, undo toasts,
//! richer sidebar search, and in-page find.

use std::fs;
use std::sync::mpsc;

use rune::rune_json::Value;
use rune::{ClipboardContent, ClipboardImage, Env, Key, KeyEvent, Mods, Runtime};
use sol::app::{Section, State};
use sol::entry;
use sol::model::{
    CalendarColor, CalendarEvent, CalendarRepeat, TodoFilter, local_date_of, local_datetime_ms,
};
use sol::tray::TrayCommand;

const DT: f64 = 1.0 / 60.0;
const SIZE: (f32, f32) = (1240.0, 800.0);

fn start(state: State) -> Runtime<State> {
    entry::headless_state(state).headless_runtime(SIZE, Env::new(true, 1.0))
}

fn demo() -> Runtime<State> {
    let mut state = State::demo();
    state.selected_note = Some(1);
    start(state)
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

fn quick_capture_shortcut(rt: &mut Runtime<State>) {
    rt.key(KeyEvent {
        key: Key::Command(' '),
        mods: Mods::CMD | Mods::SHIFT,
    });
    rt.frame(DT);
}

fn local_ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
    local_datetime_ms(
        chrono::NaiveDate::from_ymd_opt(y, mo, d).unwrap(),
        h as u8,
        mi as u8,
    )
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
        .is_some_and(|kids| kids.iter().any(|k| contains_text(k, needle)))
}

fn tree_has_text(rt: &mut Runtime<State>, needle: &str) -> bool {
    let tree = rt.accessibility_json();
    contains_text(&tree, needle)
}

#[test]
fn command_palette_searches_navigates_and_runs_actions() {
    let mut rt = demo();
    rt.frame(DT);

    command(&mut rt, 'k');
    assert!(rt.state.command_palette.is_some());
    assert!(rt.find("command-palette").is_some());
    assert!(rt.find("command-palette-input").is_some());

    type_text(&mut rt, "kyoto");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "palette-note-4").is_some());
    assert!(by_key(&tree, "palette-action-new-note").is_none());
    assert!(tree_has_text(&mut rt, "1 result"));
    press_enter(&mut rt);
    assert!(rt.state.command_palette.is_none());
    assert_eq!(rt.state.selected_note, Some(4));
    assert_eq!(rt.state.section, Section::Notes);

    // Escape closes without changing anything.
    command(&mut rt, 'k');
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert!(rt.state.command_palette.is_none());

    // Arrow keys move through filtered actions and Enter runs the selected one.
    command(&mut rt, 'k');
    type_text(&mut rt, "go to");
    rt.frame(DT);
    rt.key(KeyEvent::from(Key::Down));
    rt.frame(DT);
    rt.key(KeyEvent::from(Key::Down));
    rt.frame(DT);
    press_enter(&mut rt);
    assert!(rt.state.command_palette.is_none());
    assert_eq!(rt.state.section, Section::Calendar);

    // The Quick capture action hands off to the capture overlay.
    command(&mut rt, 'k');
    type_text(&mut rt, "quick capture");
    rt.frame(DT);
    press_enter(&mut rt);
    assert!(rt.state.command_palette.is_none());
    assert!(rt.state.quick_capture.is_some());
    assert!(rt.find("quick-capture").is_some());
}

#[test]
fn quick_capture_creates_note_todo_and_events_with_natural_dates() {
    let mut rt = demo();
    rt.frame(DT);

    quick_capture_shortcut(&mut rt);
    assert!(rt.state.quick_capture.is_some());
    assert!(rt.find("quick-capture").is_some());

    // Empty capture explains what is missing instead of closing.
    press_enter(&mut rt);
    assert!(rt.state.quick_capture.is_some());
    assert!(rt.find("quick-capture-error").is_some());

    // To-do with a natural date and time.
    rt.click("quick-capture-mode-todo");
    rt.frame(DT);
    type_text(&mut rt, "Book dentist tomorrow 3pm");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "Sat, Dec 26, 2026"));
    assert!(contains_text(&tree, "15:00"));
    press_enter(&mut rt);
    assert!(rt.state.quick_capture.is_none());
    let todo = rt
        .state
        .store
        .todos
        .iter()
        .find(|todo| todo.title == "Book dentist")
        .cloned()
        .expect("quick to-do created");
    assert_eq!(todo.due_ms, Some(local_ms(2026, 12, 26, 15, 0)));
    assert!(tree_has_text(&mut rt, "To-do added"));

    // Timed event with weekday + time.
    quick_capture_shortcut(&mut rt);
    rt.click("quick-capture-mode-event");
    rt.frame(DT);
    type_text(&mut rt, "Lunch with Sam fri 12pm");
    press_enter(&mut rt);
    let event = rt
        .state
        .store
        .events
        .iter()
        .find(|event| event.title == "Lunch with Sam")
        .cloned()
        .expect("timed event created");
    assert!(!event.all_day);
    assert_eq!(event.start_ms, local_ms(2026, 12, 25, 12, 0));
    assert_eq!(event.end_ms, local_ms(2026, 12, 25, 13, 0));

    // Date-only event becomes an all-day event.
    quick_capture_shortcut(&mut rt);
    rt.click("quick-capture-mode-event");
    rt.frame(DT);
    type_text(&mut rt, "Kyoto day trip Dec 31");
    rt.frame(DT);
    assert!(tree_has_text(&mut rt, "All day"));
    press_enter(&mut rt);
    let event = rt
        .state
        .store
        .events
        .iter()
        .find(|event| event.title == "Kyoto day trip")
        .cloned()
        .expect("all-day event created");
    assert!(event.all_day);
    assert_eq!(
        local_date_of(event.start_ms),
        chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
    );
    assert_eq!(
        local_date_of(event.end_ms),
        chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
    );

    // Note capture saves the typed text as a new page.
    quick_capture_shortcut(&mut rt);
    rt.click("quick-capture-mode-note");
    rt.frame(DT);
    type_text(&mut rt, "Call plumber");
    press_enter(&mut rt);
    assert!(
        rt.state
            .store
            .notes
            .iter()
            .any(|note| note.title == "Call plumber" && !note.is_trashed())
    );

    // A date alone in to-do mode is not a title.
    quick_capture_shortcut(&mut rt);
    rt.click("quick-capture-mode-todo");
    rt.frame(DT);
    type_text(&mut rt, "tomorrow");
    press_enter(&mut rt);
    assert!(rt.state.quick_capture.is_some());
    assert!(rt.find("quick-capture-error").is_some());
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert!(rt.state.quick_capture.is_none());
}

#[test]
fn quick_capture_tray_command_opens_overlay() {
    let mut rt = demo();
    rt.frame(DT);
    let (sender, receiver) = mpsc::channel();
    rt.update(|s, tx| {
        s.tray_rx = Some(receiver);
        tx.instant();
    });
    rt.frame(DT);
    sender.send(TrayCommand::QuickCapture).unwrap();
    rt.frame(DT);
    assert!(rt.state.quick_capture.is_some());
    assert!(rt.find("quick-capture").is_some());
    assert!(!rt.state.pending_quick_capture);
}

#[test]
fn clipboard_paste_inserts_image_and_file_attachments() {
    let mut rt = demo();
    rt.frame(DT);
    rt.click("mode-write");
    rt.frame(DT);
    rt.click("note-body");
    rt.frame(DT);
    let before_attachments = rt.state.store.attachments.len();
    let dir = std::path::PathBuf::from("/tmp/opencode")
        .join(format!("sol-paste-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file_path = dir.join("meeting-notes.txt");
    fs::write(&file_path, "hello from the clipboard").unwrap();
    let png = include_bytes!("../assets/icons/sol-256.png");
    let image = ClipboardImage::from_png(&png[..]).expect("icon decodes as PNG");
    let content = ClipboardContent::new("")
        .with_files(vec![file_path.clone()])
        .with_image(image);
    rt.paste_content(content);
    rt.frame(DT);
    rt.frame(DT);

    let added = rt.state.store.attachments.len() - before_attachments;
    assert_eq!(added, 2, "file paste and image paste both attach");
    let draft = rt.state.note_draft(1).expect("draft ready");
    assert_eq!(draft.body.text.matches("sol-attachment://").count(), 2);
    assert!(!draft.body.text.contains("meeting-notes.txt)"));
    assert!(tree_has_text(&mut rt, "Inserted 2 attachments"));
    let names: Vec<&str> = rt
        .state
        .store
        .attachments
        .values()
        .map(|meta| meta.name.as_str())
        .collect();
    assert!(names.contains(&"meeting-notes.txt"));
    assert!(names.contains(&"Pasted image.png"));

    // A plain-text paste still flows into the editor normally.
    rt.paste(" plain");
    rt.frame(DT);
    assert!(
        rt.state
            .note_draft(1)
            .is_some_and(|draft| draft.body.text.contains(" plain"))
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_toast_restores_deleted_todo_and_calendar_event() {
    let mut rt = demo();
    rt.frame(DT);
    rt.click("nav-todos");
    rt.frame(DT);
    let todo_id = rt
        .state
        .store
        .todos
        .iter()
        .find(|todo| !todo.done)
        .map(|todo| todo.id)
        .unwrap();
    rt.click(&format!("todo-delete-{todo_id}"));
    rt.frame(DT);
    assert!(rt.state.store.todo(todo_id).is_none());
    assert!(rt.find("toast-undo").is_some());
    rt.click("toast-undo");
    rt.frame(DT);
    assert!(rt.state.store.todo(todo_id).is_some());
    assert!(tree_has_text(&mut rt, "Undid delete to-do"));
    assert!(rt.find("toast-undo").is_none());

    // Add an event and delete it through the calendar editor; Undo restores the same record.
    let start_ms = local_ms(2026, 12, 25, 11, 0);
    let end_ms = local_ms(2026, 12, 25, 12, 0);
    rt.update(|s, tx| {
        s.store.add_event(CalendarEvent {
            id: 0,
            title: "Dentist".into(),
            notes: String::new(),
            location: String::new(),
            start_ms,
            end_ms,
            all_day: false,
            repeat: CalendarRepeat::None,
            reminder_offset_min: None,
            color: CalendarColor::Blue,
            created_ms: start_ms,
            updated_ms: start_ms,
            reminded_for_ms: None,
            excluded_ms: Vec::new(),
        });
        tx.instant();
    });
    rt.frame(DT);
    let event_id = rt
        .state
        .store
        .events
        .iter()
        .find(|event| event.title == "Dentist")
        .map(|event| event.id)
        .unwrap();
    rt.click("nav-calendar");
    rt.frame(DT);
    rt.click(&format!(
        "calendar-chip-2026-12-25-event-{event_id}-{start_ms}"
    ));
    rt.frame(DT);
    rt.click("event-delete");
    rt.frame(DT);
    assert!(rt.state.store.event(event_id).is_none());
    assert!(rt.find("toast-undo").is_some());
    rt.click("toast-undo");
    rt.frame(DT);
    assert_eq!(
        rt.state
            .store
            .event(event_id)
            .map(|event| event.title.as_str()),
        Some("Dentist")
    );
    assert!(rt.find("toast-undo").is_none());
}

#[test]
fn rich_sidebar_search_finds_pages_todos_events_and_alarms() {
    let start_ms = local_ms(2026, 12, 28, 10, 0);
    let end_ms = local_ms(2026, 12, 28, 11, 0);
    let mut state = State::demo();
    state.selected_note = Some(1);
    let event_id = state.store.add_event(CalendarEvent {
        id: 0,
        title: "Design review".into(),
        notes: "Look over the launch screens.".into(),
        location: "Studio".into(),
        start_ms,
        end_ms,
        all_day: false,
        repeat: CalendarRepeat::None,
        reminder_offset_min: None,
        color: CalendarColor::Green,
        created_ms: start_ms,
        updated_ms: start_ms,
        reminded_for_ms: None,
        excluded_ms: Vec::new(),
    });
    let todo_id = state
        .store
        .todos
        .iter()
        .find(|todo| todo.title.contains("Review launch"))
        .map(|todo| todo.id)
        .unwrap();
    let mut rt = start(state);
    rt.frame(DT);
    rt.click("note-search");
    rt.frame(DT);
    type_text(&mut rt, "review");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "page-1").is_some(), "body match keeps page 1");
    assert!(by_key(&tree, "page-2").is_some(), "body match keeps page 2");
    assert!(
        by_key(&tree, "page-4").is_none(),
        "non-matching page hidden"
    );
    assert!(by_key(&tree, "search-section-pages").is_some());
    assert!(by_key(&tree, "search-section-todos").is_some());
    assert!(by_key(&tree, "search-section-events").is_some());
    assert!(by_key(&tree, &format!("search-todo-{todo_id}")).is_some());
    assert!(by_key(&tree, &format!("search-event-{event_id}")).is_some());
    assert!(tree_has_text(&mut rt, "SEARCH"));

    // Clicking a to-do result opens Todos with that inline editor ready.
    rt.click(&format!("search-todo-{todo_id}"));
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Todos);
    assert_eq!(rt.state.todo_filter, TodoFilter::Active);
    assert_eq!(
        rt.state.todo_edit.as_ref().map(|(id, _)| *id),
        Some(todo_id)
    );

    // Clicking an event result jumps to its month and opens the editor.
    rt.click(&format!("search-event-{event_id}"));
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Calendar);
    assert_eq!(
        rt.state.calendar.editor.as_ref().and_then(|ed| ed.id),
        Some(event_id)
    );
    rt.click("event-cancel");
    rt.frame(DT);

    // Alarms are searchable too.
    let alarm_id = rt
        .state
        .store
        .alarms
        .iter()
        .find(|alarm| alarm.label == "Flight check-in opens")
        .map(|alarm| alarm.id)
        .unwrap();
    rt.click("note-search");
    rt.frame(DT);
    rt.update(|s, _| s.note_search.replace_text("flight"));
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, &format!("search-alarm-{alarm_id}")).is_some());
    rt.click(&format!("search-alarm-{alarm_id}"));
    rt.frame(DT);
    assert_eq!(rt.state.section, Section::Alarms);
    assert_eq!(
        rt.state.alarm_editor.as_ref().and_then(|ed| ed.id),
        Some(alarm_id)
    );
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);

    // No matches shows a calm empty state; Escape clears the search box.
    rt.click("note-search");
    rt.frame(DT);
    rt.update(|s, _| s.note_search.replace_text("zzzz-no-match"));
    rt.frame(DT);
    assert!(tree_has_text(&mut rt, "No matches"));
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert!(rt.state.note_search.text.is_empty());
}

#[test]
fn in_note_find_selects_edit_matches_and_shows_preview_count() {
    let mut rt = demo();
    rt.frame(DT);
    assert!(rt.state.note_preview);
    command(&mut rt, 'f');
    assert!(rt.state.find.is_some());
    assert!(rt.find("note-find").is_some());
    assert!(rt.find("note-find-input").is_some());
    type_text(&mut rt, "Sol");
    rt.frame(DT);
    let (current, total) = rt.state.find_summary();
    assert_eq!(current, 1);
    assert_eq!(total, 2, "Sol appears in the intro and Why Sol heading");
    assert!(tree_has_text(&mut rt, "1 of 2"));
    assert!(tree_has_text(&mut rt, "Sol"));

    // Enter advances, Shift+Enter reverses.
    press_enter(&mut rt);
    assert_eq!(rt.state.find_summary().0, 2);
    assert!(tree_has_text(&mut rt, "2 of 2"));
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::SHIFT,
    });
    rt.frame(DT);
    assert_eq!(rt.state.find_summary().0, 1);

    // Edit mode mirrors the active match into the body selection.
    rt.click("mode-write");
    rt.frame(DT);
    let body = &rt.state.note_draft(1).unwrap().body;
    let matches = sol::find::find_matches(&body.text, "Sol");
    assert_eq!(body.range(), matches[0]);
    rt.click("note-find-next");
    rt.frame(DT);
    let body = &rt.state.note_draft(1).unwrap().body;
    assert_eq!(body.range(), matches[1]);
    rt.click("note-find-close");
    rt.frame(DT);
    assert!(rt.state.find.is_none());
    assert!(rt.find("note-find").is_none());
    let body = &rt.state.note_draft(1).unwrap().body;
    let (start, end) = body.range();
    assert_eq!(start, end, "closing find collapses the body selection");

    // Escape closes the find bar; switching pages clears it.
    command(&mut rt, 'f');
    type_text(&mut rt, "xyz-not-here");
    rt.frame(DT);
    assert!(tree_has_text(&mut rt, "No matches"));
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(DT);
    assert!(rt.state.find.is_none());

    // Matches inside fenced code blocks still count and render in Preview.
    command(&mut rt, 'f');
    type_text(&mut rt, "cargo");
    rt.frame(DT);
    assert_eq!(rt.state.find_summary(), (1, 1));
    assert!(tree_has_text(&mut rt, "1 of 1"));

    command(&mut rt, 'f');
    assert!(rt.state.find.is_some());
    rt.click("page-2");
    rt.frame(DT);
    assert!(rt.state.find.is_none());
}
