//! Headless flows for undo/trash/history, to-do scheduling, attachments and import/export.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{Datelike, Local, TimeZone, Timelike};
use rune::rune_json::Value;
use rune::{Env, FileHandle, Key, KeyEvent, Mods, Runtime};
use sol::app::{ExportKind, Section, State};
use sol::entry;
use sol::model::TodoRepeat;
use sol::storage::Storage;
use sol::transfer::{self, ImportSource};

const DT: f64 = 0.05;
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
    find_node(tree, &|n| n.get("key").and_then(Value::as_str) == Some(key))
}

fn name_of(node: &Value) -> &str {
    node.get("name").and_then(Value::as_str).unwrap_or("")
}

fn contains_text(node: &Value, needle: &str) -> bool {
    if name_of(node).contains(needle) {
        return true;
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        return children.iter().any(|c| contains_text(c, needle));
    }
    false
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for ch in text.chars() {
        rt.key(KeyEvent::from(Key::Text(ch.to_string())));
        rt.frame(DT);
    }
}

fn key(rt: &mut Runtime<State>, k: Key) {
    rt.key(KeyEvent::from(k));
    rt.frame(DT);
}

fn command(rt: &mut Runtime<State>, ch: char, mods: Mods) {
    rt.key(KeyEvent {
        key: Key::Command(ch),
        mods,
    });
    rt.frame(DT);
}

fn wait_until(rt: &mut Runtime<State>, what: &str, mut pred: impl FnMut(&State) -> bool) {
    for _ in 0..600 {
        if pred(&rt.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
        rt.frame(DT);
    }
    panic!("timed out waiting for {what}");
}

static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("sol-feature-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn undo_redo_trash_restore_forever_and_history_console() {
    let mut rt = start(State::demo());
    rt.frame(0.0);

    // Create a page, type a title and body.
    rt.click("new-note");
    rt.frame(DT);
    let id = rt.state.selected_note.expect("new page selected");
    assert!(rt.find("note-title").is_some());
    type_text(&mut rt, "Draft");
    rt.click("note-body");
    rt.frame(DT);
    type_text(&mut rt, "First draft");
    rt.frame(DT);
    assert_eq!(rt.state.store.note(id).unwrap().body, "First draft");

    // Undo coalesces typing into one step; redo restores it.
    command(&mut rt, 'z', Mods::CMD);
    rt.frame(DT);
    assert_eq!(rt.state.store.note(id).unwrap().body, "");
    command(&mut rt, 'z', Mods::CMD | Mods::SHIFT);
    rt.frame(DT);
    assert_eq!(rt.state.store.note(id).unwrap().body, "First draft");

    // Delete moves the page to Trash (not permanent), and Restore brings it back.
    rt.click("note-delete");
    rt.frame(DT);
    assert!(rt.state.store.note(id).unwrap().is_trashed());
    assert!(
        rt.state
            .store
            .notes_in_sidebar_order()
            .iter()
            .all(|n| n.id != id)
    );
    let tree = rt.accessibility_json();
    assert!(
        by_key(&tree, "trash-row").is_some(),
        "Trash row appears in sidebar"
    );
    rt.click("trash-row");
    rt.frame(DT);
    assert!(rt.state.trash_open);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "trash-view").is_some());
    assert!(by_key(&tree, &format!("trash-page-{id}")).is_some());
    rt.click(&format!("trash-restore-{id}"));
    rt.frame(DT);
    assert!(!rt.state.store.note(id).unwrap().is_trashed());
    assert!(rt.state.store.note(id).is_some());

    // Delete forever requires confirmation, survives cancel, then removes the page.
    rt.click(&format!("page-{id}"));
    rt.frame(DT);
    rt.click("note-delete");
    rt.frame(DT);
    rt.click("trash-row");
    rt.frame(DT);
    rt.click(&format!("trash-delete-{id}"));
    rt.frame(DT);
    assert!(rt.find("trash-confirm").is_some());
    rt.click("trash-confirm-cancel");
    rt.frame(DT);
    assert!(rt.state.store.note(id).is_some());
    rt.click(&format!("trash-delete-{id}"));
    rt.frame(DT);
    rt.click("trash-confirm-yes");
    rt.frame(DT);
    assert!(
        rt.state.store.note(id).is_none(),
        "confirmed permanent delete"
    );

    // Fresh page for history: make an older revision then edit past the auto snapshot interval.
    rt.click("new-note");
    rt.frame(DT);
    let hid = rt.state.selected_note.unwrap();
    type_text(&mut rt, "History page");
    rt.click("note-body");
    rt.frame(DT);
    type_text(&mut rt, "Version one");
    rt.frame(DT);
    let now = rt.state.fixture_now_ms.unwrap();
    rt.update(|s, tx| {
        s.fixture_now_ms = Some(now + 120_000);
        tx.instant();
    });
    rt.frame(DT);
    type_text(&mut rt, " plus edits");
    rt.frame(DT);
    let revisions = rt.state.history_revisions();
    assert!(
        revisions.iter().any(|r| r.body.contains("Version one")),
        "history captured pre-edit content: {revisions:?}"
    );
    rt.click("note-history");
    rt.frame(DT);
    assert!(rt.state.history_open);
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, "history-panel").is_some());
    let old_index = rt
        .state
        .history_revisions()
        .iter()
        .position(|r| r.body.contains("Version one") && !r.body.contains("plus edits"))
        .expect("older revision index");
    rt.click(&format!("history-rev-{old_index}"));
    rt.frame(DT);
    assert!(rt.find("history-preview").is_some());
    rt.click("history-restore");
    rt.frame(DT);
    assert_eq!(rt.state.store.note(hid).unwrap().body, "Version one");
    assert!(!rt.state.history_open);
    assert_eq!(rt.state.note_draft(hid).unwrap().body.text, "Version one");

    // Undo restores the edited body after the version restore.
    command(&mut rt, 'z', Mods::CMD);
    rt.frame(DT);
    assert!(
        rt.state
            .store
            .note(hid)
            .unwrap()
            .body
            .contains("plus edits")
    );
}

fn local_ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
    Local
        .with_ymd_and_hms(y, mo, d, h, mi, 0)
        .single()
        .unwrap()
        .timestamp_millis()
}

#[test]
fn todo_schedule_recurs_reminds_snoozes_and_undoes_completion() {
    let now = local_ms(2026, 12, 26, 10, 0);
    let mut rt = start(State::demo_at(now));
    rt.frame(0.0);
    rt.click("nav-todos");
    rt.frame(DT);

    // Schedule the next added to-do: tomorrow 09:00, reminder 10 min before, daily repeat.
    rt.click("todo-schedule-add");
    rt.frame(DT);
    assert!(rt.find("todo-schedule-dialog").is_some());
    rt.click("schedule-tomorrow");
    rt.frame(DT);
    rt.click("schedule-remind-10");
    rt.frame(DT);
    rt.click("schedule-repeat-daily");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert_eq!(
        by_key(&tree, "schedule-time")
            .and_then(|n| n.get("value"))
            .and_then(Value::as_str),
        Some("09:00"),
        "reminder without time defaults to 09:00"
    );
    rt.click("schedule-save");
    rt.frame(DT);
    assert!(rt.state.todo_schedule.is_none());
    let value = rt.state.todo_new_schedule.clone();
    assert!(value.due_ms.is_some());
    assert_eq!(value.remind_ms, value.due_ms.map(|due| due - 10 * 60_000));
    assert!(matches!(value.repeat, Some(TodoRepeat::Daily)));

    rt.click("todo-input");
    rt.frame(DT);
    type_text(&mut rt, "Daily standup");
    key(&mut rt, Key::Enter);
    rt.frame(DT);
    let todo = rt
        .state
        .store
        .todos
        .iter()
        .rev()
        .find(|t| t.title == "Daily standup")
        .cloned()
        .expect("new to-do added");
    assert_eq!(todo.due_ms, value.due_ms);
    assert_eq!(todo.remind_ms, value.remind_ms);
    assert_eq!(todo.repeat, Some(TodoRepeat::Daily));
    assert!(
        rt.state.todo_new_schedule.due_ms.is_none(),
        "add-row schedule resets"
    );

    // Row exposes a schedule pill with its due date.
    let tree = rt.accessibility_json();
    assert!(by_key(&tree, &format!("todo-schedule-{}", todo.id)).is_some());

    // Completing spawns exactly one next occurrence with the next day's reminder; Undo removes it.
    rt.click(&format!("todo-check-{}", todo.id));
    rt.frame(DT);
    let done = rt.state.store.todo(todo.id).unwrap();
    assert!(done.done);
    assert_eq!(done.remind_ms, None);
    let series = done.series_id.clone().expect("series assigned");
    let spawned = rt
        .state
        .store
        .todos
        .iter()
        .find(|t| !t.done && t.series_id.as_deref() == Some(series.as_str()) && t.id != todo.id)
        .cloned()
        .expect("next occurrence spawned");
    assert_eq!(
        rt.state
            .store
            .todos
            .iter()
            .filter(|t| !t.done && t.series_id.as_deref() == Some(series.as_str()))
            .count(),
        1
    );
    let due_local = Local
        .timestamp_millis_opt(spawned.due_ms.unwrap())
        .earliest()
        .unwrap();
    assert_eq!((due_local.hour(), due_local.minute()), (9, 0));
    assert_eq!(due_local.date_naive().day(), 28);
    assert_eq!(
        spawned.remind_ms,
        spawned.due_ms.map(|due| due - 10 * 60_000)
    );
    assert_eq!(spawned.repeat, Some(TodoRepeat::Daily));

    command(&mut rt, 'z', Mods::CMD);
    rt.frame(DT);
    assert!(!rt.state.store.todo(todo.id).unwrap().done);
    assert!(
        rt.state.store.todo(spawned.id).is_none(),
        "undoing completion removes the spawned occurrence"
    );
    command(&mut rt, 'z', Mods::CMD | Mods::SHIFT);
    rt.frame(DT);
    assert!(rt.state.store.todo(spawned.id).is_some());

    // Reminder fires once, snoozes ten minutes, fires again when due.
    let remind_at = now;
    rt.update(|s, tx| {
        if let Some(t) = s.store.todo_mut(spawned.id) {
            t.due_ms = Some(remind_at);
            t.remind_ms = Some(remind_at);
            t.reminded_for_ms = None;
        }
        s.fixture_now_ms = Some(remind_at);
        tx.instant();
    });
    rt.frame(DT);
    assert_eq!(
        rt.state.store.todo(spawned.id).unwrap().reminded_for_ms,
        Some(remind_at)
    );
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(m, _)| m.contains("Reminder:")),
        "reminder toast fired: {:?}",
        rt.state.toast
    );
    rt.update(|s, _| s.snooze_todo_reminder(spawned.id));
    rt.frame(DT);
    let snoozed = rt.state.store.todo(spawned.id).unwrap().remind_ms.unwrap();
    assert_eq!(snoozed, remind_at + 10 * 60_000);
    assert_eq!(
        rt.state.store.todo(spawned.id).unwrap().reminded_for_ms,
        None
    );
    rt.update(|s, tx| {
        s.fixture_now_ms = Some(snoozed);
        tx.instant();
    });
    rt.frame(DT);
    assert_eq!(
        rt.state.store.todo(spawned.id).unwrap().reminded_for_ms,
        Some(snoozed)
    );

    // Marking the reminder complete finishes the task and spawns the following occurrence.
    rt.update(|s, _| s.complete_todo_reminder(spawned.id));
    rt.frame(DT);
    assert!(rt.state.store.todo(spawned.id).unwrap().done);
    assert_eq!(
        rt.state
            .store
            .todos
            .iter()
            .filter(|t| !t.done && t.series_id.as_deref() == Some(series.as_str()))
            .count(),
        1
    );
}

#[test]
fn attachments_import_export_and_pdf_roundtrip() {
    let dir = temp_dir("data");
    let storage = Storage::in_dir(dir.join("data"));
    let now = local_ms(2026, 12, 26, 11, 0);
    let state = State::with_storage_and_clock(storage.clone(), now);
    let mut rt = start(state);
    rt.frame(0.0);

    // Open the Welcome page in Edit and attach a real PNG + a text file via paths/handles.
    rt.click("mode-write");
    rt.frame(DT);
    let png_path = dir.join("sunset.png");
    let png_bytes: &[u8] = include_bytes!("../assets/icons/sol-64.png");
    fs::write(&png_path, png_bytes).unwrap();
    rt.update(|s, _| s.attach_paths(std::slice::from_ref(&png_path)));
    rt.frame(DT);
    let txt = FileHandle::from_bytes("notes.txt", b"hello attachment".to_vec());
    rt.update(|s, _| s.attach_handles(&[txt]));
    rt.frame(DT);
    rt.frame(DT);
    let note = rt.state.store.note(1).unwrap().clone();
    assert_eq!(
        rt.state.store.attachments.len(),
        2,
        "image + text metadata stored"
    );
    let image_meta = rt
        .state
        .store
        .attachments
        .values()
        .find(|m| m.mime == "image/png")
        .unwrap()
        .clone();
    let text_meta = rt
        .state
        .store
        .attachments
        .values()
        .find(|m| m.name == "notes.txt")
        .unwrap()
        .clone();
    assert!(
        note.body
            .contains(&format!("sol-attachment://{}", image_meta.id))
    );
    assert!(
        note.body
            .contains(&format!("sol-attachment://{}", text_meta.id))
    );
    assert!(
        dir.join("data/attachments")
            .join(&image_meta.sha256)
            .exists()
    );
    assert_eq!(
        fs::read(dir.join("data/attachments").join(&text_meta.sha256)).unwrap(),
        b"hello attachment"
    );
    wait_until(&mut rt, "decoded attachment image", |s| {
        s.attachment_images.contains_key(&image_meta.id)
    });

    // Preview renders the image and text file cards.
    rt.click("mode-preview");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(
        by_key(&tree, &format!("note-image-{}", image_meta.id)).is_some(),
        "image card rendered"
    );
    assert!(
        by_key(&tree, &format!("note-image-{}", text_meta.id)).is_some(),
        "file card rendered"
    );
    assert!(contains_text(&tree, "sunset"), "image alt/name shown");
    assert!(
        contains_text(&tree, "notes.txt"),
        "attachment filename shown"
    );

    // Export menu opens and lists all page export actions.
    rt.click("note-export");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    for key in [
        "note-copy-markdown",
        "note-export-md",
        "note-export-zip",
        "note-export-pdf",
    ] {
        assert!(
            by_key(&tree, key).is_some(),
            "export menu should expose {key}"
        );
    }
    rt.click("note-menu-backdrop");
    rt.frame(DT);
    // Backdrop key is note-menu-backdrop; dismiss via Escape if still open.
    if rt.state.note_menu_open {
        rt.update(|s, _| s.close_note_menu());
        rt.frame(DT);
    }

    // Export bytes: markdown bundle rewrites links to assets/, zip includes them, PDF is valid.
    let (md_name, md_bytes) = rt.state.export_bytes(ExportKind::Markdown).unwrap();
    assert_eq!(md_name, "welcome-to-sol.md");
    let md = String::from_utf8(md_bytes.clone()).unwrap();
    assert!(md.starts_with("---\ntitle: \"Welcome to Sol\""));
    assert!(md.contains("![sunset](assets/sunset.png)"));
    assert!(md.contains("![notes](assets/notes.txt)"));
    let (_, pdf_bytes) = rt.state.export_bytes(ExportKind::Pdf).unwrap();
    assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
    assert!(String::from_utf8_lossy(&pdf_bytes).contains("Welcome to Sol"));
    let (_, zip_bytes) = rt.state.export_bytes(ExportKind::BundleZip).unwrap();
    let files: std::collections::HashMap<String, Vec<u8>> = transfer::zip_read(&zip_bytes)
        .unwrap()
        .into_iter()
        .collect();
    assert!(files.contains_key("page.md"));
    assert_eq!(files.get("assets/sunset.png").unwrap(), png_bytes);
    let (all_name, _all_bytes) = rt.state.export_bytes(ExportKind::AllZip).unwrap();
    assert!(all_name.starts_with("sol-export-") && all_name.ends_with(".zip"));
    let out_pdf = dir.join("out/page.pdf");
    rt.state
        .export_current_to_path(ExportKind::Pdf, &out_pdf)
        .unwrap();
    assert!(fs::read(&out_pdf).unwrap().starts_with(b"%PDF"));

    // Import a Markdown bundle with frontmatter + an image via a zip.
    let src_dir = temp_dir("import-src");
    fs::write(src_dir.join("city.png"), b"city-image-bytes").unwrap();
    let md_src = b"---\ntitle: \"Imported plan\"\npinned: true\ngroup: Travel\n---\n\n## Day one\n\n![City](city.png)\n";
    let bundle = transfer::zip_write(&[
        ("plan.md".to_string(), md_src.to_vec()),
        ("city.png".to_string(), b"city-image-bytes".to_vec()),
    ]);
    let result = rt.state.import_markdown_sources(vec![ImportSource {
        name: "plan.zip".into(),
        base_dir: None,
        bytes: bundle,
    }]);
    assert_eq!(result.imported, 1);
    assert_eq!(result.attachments, 1);
    rt.frame(DT);
    let imported_id = result.first_note_id.unwrap();
    assert_eq!(rt.state.selected_note, Some(imported_id));
    assert_eq!(rt.state.section, Section::Notes);
    let imported = rt.state.store.note(imported_id).unwrap().clone();
    assert_eq!(imported.title, "Imported plan");
    assert!(imported.body.contains("## Day one"));
    assert!(imported.body.contains("sol-attachment://"));
    assert!(imported.pinned);
    let group = rt
        .state
        .store
        .page_group(imported.group_id.unwrap())
        .unwrap();
    assert_eq!(group.name, "Travel");
    // The imported image is stored under the attachment directory.
    let imported_att = rt
        .state
        .store
        .attachments
        .values()
        .find(|m| m.name == "city.png")
        .unwrap();
    assert_eq!(
        fs::read(dir.join("data/attachments").join(&imported_att.sha256)).unwrap(),
        b"city-image-bytes"
    );
    rt.click("mode-preview");
    rt.frame(DT);
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "Imported plan"));
    assert!(contains_text(&tree, "Day one"));

    // Persisted store keeps attachment metadata and imported page.
    rt.update(|s, _| {
        assert!(s.save_now());
    });
    rt.frame(DT);
    let loaded = storage.load(now + 1000);
    assert!(loaded.store.attachments.len() >= 3);
    assert!(
        loaded
            .store
            .notes
            .iter()
            .any(|n| n.title == "Imported plan")
    );
}

#[test]
fn shared_readonly_comments_are_readable_without_composer() {
    let mut state = State::demo();
    let now = state.now_ms();
    let owner = 7i64;
    let page_id = "55555555-5555-4555-8555-555555555555".to_string();
    state.sync.data.session = Some(sol::sync::Session {
        token: "demo-token".into(),
        expires_at: "2027-03-26T00:00:00Z".into(),
        user: sol::sync::AccountProfile {
            id: 1,
            name: "Jane Doe".into(),
            email: "jane@example.com".into(),
            avatar_url: None,
        },
    });
    state.sync.data.server_url = "http://127.0.0.1:1".into();
    state.selected_note = None;
    state.selected_shared = Some(sol::sharing::SharedKey {
        owner_user_id: owner,
        page_id: page_id.clone(),
    });
    state.note_preview = true;
    state.shared.next_workspace_fetch = Some(9999.0);
    state.shared.workspace_loaded = true;
    state.shared.workspace.with_me.pages = vec![sol::sync::SharedPage {
        owner_user_id: owner,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@ocean.dev".into(),
        page_id: page_id.clone(),
        group_id: None,
        shared_via_group: false,
        title: "Launch checklist".into(),
        body: "Read-only body".into(),
        pinned: false,
        created_ms: now - 1000,
        updated_ms: now - 1000,
        order: 0,
        permission: "read".into(),
    }];
    state.shared.draft = Some(sol::sharing::SharedDraft {
        title: rune::TextEdit::new("Launch checklist"),
        body: rune::TextEdit::new("Read-only body"),
    });
    state.social.comments_open = true;
    state.social.next_refresh = Some(9999.0);
    state.social.comments_key = Some(format!("{owner}:{page_id}"));
    state.social.comments_loaded = true;
    state.social.comments = vec![sol::sync::CommentRecord {
        id: 1,
        owner_user_id: owner,
        page_id: page_id.clone(),
        author_user_id: owner,
        author_name: "Alex Morgan".into(),
        author_email: "alex@ocean.dev".into(),
        body: "Can you review this?".into(),
        quote: None,
        parent_comment_id: None,
        resolved: false,
        resolved_by: None,
        resolved_by_name: None,
        resolved_at_ms: None,
        mention_user_ids: vec![],
        created_at_ms: now - 5000,
        updated_at_ms: now - 5000,
    }];
    let mut rt = start(state);
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(contains_text(&tree, "Can you review this?"));
    assert!(by_key(&tree, "comments-view-only").is_some());
    assert!(
        by_key(&tree, "comment-input").is_none(),
        "read-only recipient has no composer"
    );
    assert!(by_key(&tree, "comment-reply-1").is_none());
}
#[test]
fn shared_draft_undo_redo_and_view_only_refusal() {
    let mut state = State::demo();
    let now = state.now_ms();
    let owner = 7i64;
    let page_id = "55555555-5555-4555-8555-555555555555".to_string();
    state.selected_note = None;
    state.selected_shared = Some(sol::sharing::SharedKey {
        owner_user_id: owner,
        page_id: page_id.clone(),
    });
    state.note_preview = false;
    state.shared.next_workspace_fetch = Some(9999.0);
    state.shared.workspace_loaded = true;
    state.shared.workspace.with_me.pages = vec![sol::sync::SharedPage {
        owner_user_id: owner,
        owner_name: "Alex Morgan".into(),
        owner_email: "alex@ocean.dev".into(),
        page_id: page_id.clone(),
        group_id: None,
        shared_via_group: false,
        title: "Draft".into(),
        body: "Start".into(),
        pinned: false,
        created_ms: now - 1000,
        updated_ms: now - 1000,
        order: 0,
        permission: "edit".into(),
    }];
    state.shared.draft = Some(sol::sharing::SharedDraft {
        title: rune::TextEdit::new("Draft"),
        body: rune::TextEdit::new("Start"),
    });
    let mut rt = start(state);
    rt.frame(DT);
    rt.click("note-body");
    rt.frame(DT);
    type_text(&mut rt, " more");
    rt.frame(DT);
    assert_eq!(
        rt.state.shared.draft.as_ref().unwrap().body.text,
        "Start more"
    );
    command(&mut rt, 'z', Mods::CMD);
    rt.frame(DT);
    assert_eq!(rt.state.shared.draft.as_ref().unwrap().body.text, "Start");
    command(&mut rt, 'z', Mods::CMD | Mods::SHIFT);
    rt.frame(DT);
    assert_eq!(
        rt.state.shared.draft.as_ref().unwrap().body.text,
        "Start more"
    );

    // View-only downgrade refuses undo and shows a calm toast.
    rt.update(|s, _| {
        for page in &mut s.shared.workspace.with_me.pages {
            page.permission = "read".into();
        }
    });
    rt.frame(DT);
    command(&mut rt, 'z', Mods::CMD);
    rt.frame(DT);
    assert_eq!(
        rt.state.shared.draft.as_ref().unwrap().body.text,
        "Start more"
    );
    assert!(
        rt.state
            .toast
            .as_ref()
            .is_some_and(|(m, _)| m.contains("view-only")),
        "view-only undo refusal toast: {:?}",
        rt.state.toast
    );
}
