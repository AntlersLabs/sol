//! Command palette (Ctrl/Cmd+K): fuzzy-ish quick open for actions, pages, to-dos, events and
//! alarms. Keeps discovery flat and keyboard-first to match Sol's quiet visual language.

use chrono::{TimeZone, Timelike};
use rune::TextEdit;

use crate::app::State;
use crate::icons::Icon;
use crate::model::{format_date_medium, format_time_hm, format_updated, local_date_of};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteKind {
    Action,
    Note,
    Todo,
    Event,
    Alarm,
}

impl PaletteKind {
    pub fn label(self) -> &'static str {
        match self {
            PaletteKind::Action => "Action",
            PaletteKind::Note => "Page",
            PaletteKind::Todo => "To-do",
            PaletteKind::Event => "Event",
            PaletteKind::Alarm => "Alarm",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            PaletteKind::Action => Icon::Search,
            PaletteKind::Note => Icon::Note,
            PaletteKind::Todo => Icon::Checklist,
            PaletteKind::Event => Icon::Calendar,
            PaletteKind::Alarm => Icon::Bell,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    NewNote,
    NewTodo,
    NewEvent,
    NewAlarm,
    QuickCapture,
    GoNotes,
    GoTodos,
    GoCalendar,
    GoAlarms,
    GoReleases,
    OpenSettings,
    OpenAccount,
    ToggleTheme,
    OpenNote(u64),
    OpenTodo(u64),
    OpenEvent(u64),
    OpenAlarm(u64),
}

#[derive(Clone, Debug)]
pub struct PaletteEntry {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub kind: PaletteKind,
    pub action: PaletteAction,
}

pub struct CommandPalette {
    pub query: TextEdit,
    pub selected: usize,
}

impl CommandPalette {
    pub fn new() -> Self {
        Self {
            query: TextEdit::default(),
            selected: 0,
        }
    }
}

impl Default for CommandPalette {
    fn default() -> Self {
        Self::new()
    }
}

fn action(key: &str, title: &str, subtitle: &str, action: PaletteAction) -> PaletteEntry {
    PaletteEntry {
        key: key.to_string(),
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        kind: PaletteKind::Action,
        action,
    }
}

/// Builds the filtered list for the current query. Empty queries show the core actions plus a
/// few recent/active items; typing searches titles and subtitles across every section.
pub fn entries(state: &State) -> Vec<PaletteEntry> {
    let query = state
        .command_palette
        .as_ref()
        .map(|palette| palette.query.text.trim().to_lowercase())
        .unwrap_or_default();
    let searching = !query.is_empty();
    let matches = |title: &str, subtitle: &str| {
        !searching
            || title.to_lowercase().contains(&query)
            || subtitle.to_lowercase().contains(&query)
    };
    let mut entries: Vec<PaletteEntry> = Vec::new();

    let actions = [
        (
            "palette-action-quick-capture",
            "Quick capture",
            "Capture a note, to-do or event",
            PaletteAction::QuickCapture,
        ),
        (
            "palette-action-new-note",
            "New page",
            "Create a blank note",
            PaletteAction::NewNote,
        ),
        (
            "palette-action-new-todo",
            "New to-do",
            "Add a task",
            PaletteAction::NewTodo,
        ),
        (
            "palette-action-new-event",
            "New event",
            "Create a calendar event",
            PaletteAction::NewEvent,
        ),
        (
            "palette-action-new-alarm",
            "New alarm",
            "Set an alarm",
            PaletteAction::NewAlarm,
        ),
        (
            "palette-action-go-notes",
            "Go to Notes",
            "Open the notes section",
            PaletteAction::GoNotes,
        ),
        (
            "palette-action-go-todos",
            "Go to To-dos",
            "Open the to-do list",
            PaletteAction::GoTodos,
        ),
        (
            "palette-action-go-calendar",
            "Go to Calendar",
            "Open Month and Upcoming views",
            PaletteAction::GoCalendar,
        ),
        (
            "palette-action-go-alarms",
            "Go to Alarms",
            "Open the alarm list",
            PaletteAction::GoAlarms,
        ),
        (
            "palette-action-go-releases",
            "What's New",
            "Open release notes",
            PaletteAction::GoReleases,
        ),
        (
            "palette-action-settings",
            "Open Settings",
            "Theme, sound, startup and updates",
            PaletteAction::OpenSettings,
        ),
        (
            "palette-action-account",
            "Open Account",
            "Ocean sign-in, sync and devices",
            PaletteAction::OpenAccount,
        ),
        (
            "palette-action-theme",
            "Toggle theme",
            "Cycle Dark, Light and System",
            PaletteAction::ToggleTheme,
        ),
    ];
    for (key, title, subtitle, action_kind) in actions {
        if matches(title, subtitle) {
            entries.push(action(key, title, subtitle, action_kind));
        }
    }

    let now = state.now_ms();
    let empty_limit = 4usize;
    let search_limit = 24usize;
    let item_limit = if searching { search_limit } else { empty_limit };

    let mut notes = 0usize;
    for note in state.store.notes_in_sidebar_order() {
        if note.is_trashed() {
            continue;
        }
        let title = if note.title.trim().is_empty() {
            "Untitled".to_string()
        } else {
            note.title.clone()
        };
        let subtitle = format!("Page · Updated {}", format_updated(note.updated_ms, now));
        if !matches(&title, &subtitle) {
            continue;
        }
        entries.push(PaletteEntry {
            key: format!("palette-note-{}", note.id),
            title,
            subtitle,
            kind: PaletteKind::Note,
            action: PaletteAction::OpenNote(note.id),
        });
        notes += 1;
        if notes >= item_limit {
            break;
        }
    }

    let mut todos = 0usize;
    let mut todo_list: Vec<_> = state
        .store
        .todos
        .iter()
        .filter(|todo| searching || !todo.done)
        .collect();
    todo_list.sort_by_key(|todo| todo.done);
    for todo in todo_list {
        let title = if todo.title.trim().is_empty() {
            "To-do".to_string()
        } else {
            todo.title.clone()
        };
        let subtitle = format!(
            "To-do · {} priority{}",
            todo.priority.label(),
            if todo.done { " · Done" } else { "" }
        );
        if !matches(&title, &subtitle) {
            continue;
        }
        entries.push(PaletteEntry {
            key: format!("palette-todo-{}", todo.id),
            title,
            subtitle,
            kind: PaletteKind::Todo,
            action: PaletteAction::OpenTodo(todo.id),
        });
        todos += 1;
        if todos >= item_limit {
            break;
        }
    }

    let mut events = 0usize;
    let mut event_list: Vec<_> = state.store.events.iter().collect();
    event_list.sort_by_key(|event| event.start_ms);
    for event in event_list {
        let title = if event.title.trim().is_empty() {
            "Untitled event".to_string()
        } else {
            event.title.clone()
        };
        let date = local_date_of(event.start_ms);
        let mut subtitle = format!("Event · {}", format_date_medium(date));
        if !event.all_day {
            let time = chrono::Local
                .timestamp_millis_opt(event.start_ms)
                .single()
                .map(|dt| format_time_hm(dt.hour() as u8, dt.minute() as u8))
                .unwrap_or_default();
            subtitle.push_str(&format!(" · {time}"));
        }
        if !event.location.trim().is_empty() {
            subtitle.push_str(&format!(" · {}", event.location.trim()));
        }
        if !matches(&title, &format!("{subtitle} {}", event.notes)) {
            continue;
        }
        entries.push(PaletteEntry {
            key: format!("palette-event-{}", event.id),
            title,
            subtitle,
            kind: PaletteKind::Event,
            action: PaletteAction::OpenEvent(event.id),
        });
        events += 1;
        if events >= item_limit {
            break;
        }
    }

    let mut alarms = 0usize;
    for alarm in &state.store.alarms {
        let title = if alarm.label.trim().is_empty() {
            "Alarm".to_string()
        } else {
            alarm.label.clone()
        };
        let subtitle = format!(
            "Alarm · {} · {}{}",
            format_time_hm(alarm.hour, alarm.minute),
            alarm.repeat.label(),
            if alarm.enabled { "" } else { " · Off" }
        );
        if !matches(&title, &subtitle) {
            continue;
        }
        entries.push(PaletteEntry {
            key: format!("palette-alarm-{}", alarm.id),
            title,
            subtitle,
            kind: PaletteKind::Alarm,
            action: PaletteAction::OpenAlarm(alarm.id),
        });
        alarms += 1;
        if alarms >= item_limit {
            break;
        }
    }

    entries.truncate(48);
    entries
}
