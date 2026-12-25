//! App wiring: the Rune `AppSpec`, scenes for headless snapshots, shortcuts and lifecycle hooks.

use chrono::{NaiveDate, Weekday};
use rune::{App, AppSpec, CloseResponse, KeyEvent, Tx};

use crate::app::{Ring, Section, State, UpdatePhase};
use crate::model::{GroupKind, Priority, Store, ThemePref};
use crate::views;

/// Windows toast protocol activation: a click on an action opens
/// `sol://notification/<id>?rune.action=...`; turn it back into a notification click.
fn on_open_url(s: &mut State, url: &str, _tx: &mut Tx) {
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

fn scene_new_alarm(s: &mut State) {
    page(s, Section::Alarms);
    s.open_new_alarm();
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

fn scene_empty(s: &mut State) {
    s.store = Store::empty();
    s.note_drafts.clear();
    s.selected_note = None;
    s.section = Section::Notes;
    s.note_preview = true;
    s.todo_filter = crate::model::TodoFilter::Active;
    s.alarm_editor = None;
    s.settings_open = false;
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

fn scene_alarm_calendar(s: &mut State) {
    page(s, Section::Alarms);
    s.open_new_alarm();
    if let Some(ed) = s.alarm_editor.as_mut() {
        ed.label.replace_text("Dentist appointment");
        ed.time_buf.replace_text("09:30");
        ed.hour = 9;
        ed.minute = 30;
    }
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
        crate::updater::Platform::WindowsExe => "Sol-0.6.0-Windows-x64.exe",
        crate::updater::Platform::LinuxAppImage => "Sol-0.6.0-x86_64.AppImage",
        crate::updater::Platform::LinuxBinary => "Sol-0.6.0-x86_64-linux",
    };
    s.update.info = Some(crate::updater::UpdateInfo {
        tag: "v0.6.0".into(),
        version: "0.6.0".into(),
        html_url: "https://github.com/AntlersLabs/sol/releases/tag/v0.6.0".into(),
        asset_name: asset_name.into(),
        asset_url: "https://github.com/AntlersLabs/sol/releases/download/v0.6.0/asset".into(),
        asset_size: 23_000_000,
        asset_digest: None,
        platform,
        install_target: std::path::PathBuf::from("/home/you/.local/bin/sol"),
    });
    s.update.phase = UpdatePhase::Available;
    s.toast = None;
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
    ("links", scene_links),
    ("preview", scene_preview),
    ("light", scene_light),
    ("todos", scene_todos),
    ("todo-groups", scene_todo_groups),
    ("todos-light", scene_todos_light),
    ("todos-empty", scene_todos_empty),
    ("alarms", scene_alarms),
    ("alarm-groups", scene_alarm_groups),
    ("alarms-light", scene_alarms_light),
    ("alarm-editor", scene_alarm_editor),
    ("new-alarm", scene_new_alarm),
    ("weekdays", scene_weekdays),
    ("alarm-calendar", scene_alarm_calendar),
    ("snoozed", scene_snoozed),
    ("ring-low", scene_ring_low),
    ("ring-medium", scene_ring_medium),
    ("ring-high", scene_ring_high),
    ("ring-critical", scene_ring_critical),
    ("settings", scene_settings),
    ("settings-light", scene_settings_light),
    ("update-available", scene_update_available),
    ("settings-update", scene_settings_update),
    ("releases", scene_releases),
    ("groups", scene_groups),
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
        .on_quit(flush_on_close)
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
    if !dev_cli {
        let _ = crate::tray::init_notifications();
    }
    app().run();
}

/// Render one frame through the headless runtime (used by integration tests).
pub fn headless_state(state: State) -> App<State> {
    App::new(spec()).strict_keys(true).with_state(state)
}
