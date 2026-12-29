//! Rich sidebar search: finds pages (handled by visible_notes) plus matching to-dos, calendar
//! events and alarms so the sidebar search works across Sol, not just pages.

use chrono::{Datelike, TimeZone, Timelike};

use crate::app::State;
use crate::icons::Icon;
use crate::model::{format_date_medium, format_time_hm, local_date_of, month_name};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchHitKind {
    Todo(u64),
    Event(u64),
    Alarm(u64),
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub key: String,
    pub kind_label: &'static str,
    pub icon: Icon,
    pub title: String,
    /// Short right-aligned caption visible in the sidebar.
    pub caption: String,
    /// Full accessible description with date/priority details.
    pub description: String,
    pub kind: SearchHitKind,
}

const PER_SECTION_LIMIT: usize = 8;

fn short_date(date: chrono::NaiveDate) -> String {
    format!("{} {}", month_name(date.month()), date.day())
}

pub fn search_hits(state: &State) -> Vec<SearchHit> {
    let needle = state.note_search.text.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let matches = |text: &str| text.to_lowercase().contains(&needle);
    let mut hits = Vec::new();

    let mut todos: Vec<_> = state
        .store
        .todos
        .iter()
        .filter(|todo| matches(&todo.title))
        .collect();
    todos.sort_by_key(|todo| todo.done);
    for todo in todos.into_iter().take(PER_SECTION_LIMIT) {
        let title = if todo.title.trim().is_empty() {
            "To-do".to_string()
        } else {
            todo.title.clone()
        };
        let mut description = format!("To-do: {title} · {} priority", todo.priority.label());
        if todo.done {
            description.push_str(" · Completed");
        }
        if let Some(due) = todo.due_ms {
            let date = local_date_of(due);
            description.push_str(&format!(" · due {}", format_date_medium(date)));
            let caption = if todo.done {
                "Done".to_string()
            } else {
                short_date(date)
            };
            hits.push(SearchHit {
                key: format!("search-todo-{}", todo.id),
                kind_label: "To-do",
                icon: Icon::Checklist,
                title,
                caption,
                description,
                kind: SearchHitKind::Todo(todo.id),
            });
        } else {
            hits.push(SearchHit {
                key: format!("search-todo-{}", todo.id),
                kind_label: "To-do",
                icon: Icon::Checklist,
                title,
                caption: if todo.done {
                    "Done".into()
                } else {
                    "To-do".into()
                },
                description,
                kind: SearchHitKind::Todo(todo.id),
            });
        }
    }

    let mut events: Vec<_> = state
        .store
        .events
        .iter()
        .filter(|event| matches(&event.title) || matches(&event.location) || matches(&event.notes))
        .collect();
    events.sort_by_key(|event| event.start_ms);
    for event in events.into_iter().take(PER_SECTION_LIMIT) {
        let title = if event.title.trim().is_empty() {
            "Untitled event".to_string()
        } else {
            event.title.clone()
        };
        let date = local_date_of(event.start_ms);
        let time = if event.all_day {
            None
        } else {
            chrono::Local
                .timestamp_millis_opt(event.start_ms)
                .single()
                .map(|dt| format_time_hm(dt.hour() as u8, dt.minute() as u8))
        };
        let mut description = format!("Event: {title} · {}", format_date_medium(date));
        if let Some(time) = &time {
            description.push_str(&format!(" · {time}"));
        }
        if !event.location.trim().is_empty() {
            description.push_str(&format!(" · {}", event.location.trim()));
        }
        let caption = short_date(date);
        hits.push(SearchHit {
            key: format!("search-event-{}", event.id),
            kind_label: "Event",
            icon: Icon::Calendar,
            title,
            caption,
            description,
            kind: SearchHitKind::Event(event.id),
        });
    }

    let mut alarms: Vec<_> = state
        .store
        .alarms
        .iter()
        .filter(|alarm| matches(&alarm.label))
        .collect();
    alarms.sort_by_key(|alarm| (alarm.hour, alarm.minute));
    for alarm in alarms.into_iter().take(PER_SECTION_LIMIT) {
        let title = if alarm.label.trim().is_empty() {
            "Alarm".to_string()
        } else {
            alarm.label.clone()
        };
        let time = format_time_hm(alarm.hour, alarm.minute);
        let description = format!(
            "Alarm: {title} · {time} · {}{}",
            alarm.repeat_label(),
            if alarm.enabled { "" } else { " · Off" }
        );
        hits.push(SearchHit {
            key: format!("search-alarm-{}", alarm.id),
            kind_label: "Alarm",
            icon: Icon::Bell,
            title,
            caption: time,
            description,
            kind: SearchHitKind::Alarm(alarm.id),
        });
    }

    hits
}
