//! Calendar UI state and handlers: month/upcoming views, event editor, reminders, ICS import/export.

use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike};
use rune::{TextEdit, Tx};

use crate::app::{State, parse_time_hm, sanitize_time_input, shift_month, today_local};
use crate::calendar::{self, REMINDER_OPTIONS};
use crate::model::{
    CalendarColor, CalendarEvent, CalendarRepeat, format_time_hm, local_date_of, local_datetime_ms,
    local_midnight_ms,
};
use crate::sync;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarView {
    Month,
    Upcoming,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventDateField {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventScope {
    Occurrence,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventScopeAction {
    Save,
    Delete,
    Move,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventScopePrompt {
    pub action: EventScopeAction,
    pub event_id: u64,
    pub occurrence_ms: i64,
    pub target_date: Option<NaiveDate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarDrag {
    pub event_id: u64,
    pub occurrence_ms: i64,
}

struct EventDraft {
    id: Option<u64>,
    occurrence_ms: Option<i64>,
    title: String,
    notes: String,
    location: String,
    start_date: NaiveDate,
    end_date: NaiveDate,
    start_ms: i64,
    end_ms: i64,
    all_day: bool,
    repeat: CalendarRepeat,
    reminder_offset_min: Option<i32>,
    color: CalendarColor,
}

pub struct EventDatePicker {
    pub target: EventDateField,
    pub year: i32,
    pub month: u32,
}

pub struct EventEditor {
    pub id: Option<u64>,
    pub title: TextEdit,
    pub notes: TextEdit,
    pub location: TextEdit,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub start_time: TextEdit,
    pub end_time: TextEdit,
    pub all_day: bool,
    pub repeat: CalendarRepeat,
    pub reminder_offset_min: Option<i32>,
    pub color: CalendarColor,
    pub error: Option<String>,
    /// Original occurrence being edited when the event repeats (None for new events).
    pub occurrence_ms: Option<i64>,
}

pub struct CalendarUi {
    pub view: CalendarView,
    pub year: i32,
    pub month: u32,
    pub selected_date: NaiveDate,
    pub editor: Option<EventEditor>,
    pub date_picker: Option<EventDatePicker>,
    pub day_date: Option<NaiveDate>,
    pub shared_view: Option<sync::SharedEvent>,
    pub scope_prompt: Option<EventScopePrompt>,
    pub dragging: Option<CalendarDrag>,
    pub drop_date: Option<NaiveDate>,
}

fn shifted_local_ms(ms: i64, target_date: NaiveDate, time_from_ms: i64) -> i64 {
    let Some(anchor) = Local.timestamp_millis_opt(time_from_ms).single() else {
        return ms;
    };
    let naive = target_date.and_time(anchor.time());
    crate::alarm::resolve_local(&Local, naive).unwrap_or(ms)
}

/// Shifts an event's start and end to another local date, preserving the local wall-clock time
/// (all-day midnights stay midnights) across DST changes.
fn shift_event_by_days(event: &CalendarEvent, delta_days: i64) -> (i64, i64) {
    let start_date = local_date_of(event.start_ms) + chrono::Duration::days(delta_days);
    let end_date = local_date_of(event.end_ms) + chrono::Duration::days(delta_days);
    let new_start = shifted_local_ms(event.start_ms, start_date, event.start_ms);
    let new_end = shifted_local_ms(event.end_ms, end_date, event.end_ms);
    if new_end > new_start {
        (new_start, new_end)
    } else {
        (new_start, new_end.max(new_start + 1))
    }
}

fn shifted_exclusions(event: &CalendarEvent, new_start: i64, all_day: bool) -> Vec<i64> {
    if event.excluded_ms.is_empty() {
        return Vec::new();
    }
    if all_day {
        let old_start_date = local_date_of(event.start_ms);
        let new_start_date = local_date_of(new_start);
        let delta_days = (new_start_date - old_start_date).num_days();
        if delta_days == 0 {
            return event.excluded_ms.clone();
        }
        event
            .excluded_ms
            .iter()
            .map(|&ms| {
                shifted_local_ms(
                    ms,
                    local_date_of(ms) + chrono::Duration::days(delta_days),
                    ms,
                )
            })
            .collect()
    } else {
        let delta_ms = new_start.saturating_sub(event.start_ms);
        if delta_ms == 0 {
            return event.excluded_ms.clone();
        }
        event
            .excluded_ms
            .iter()
            .map(|ms| ms.saturating_add(delta_ms))
            .collect()
    }
}

fn shift_occurrence_to_date(
    occurrence: &calendar::Occurrence,
    target_date: NaiveDate,
) -> (i64, i64) {
    let start_date = local_date_of(occurrence.start_ms);
    let end_date = local_date_of(occurrence.end_ms);
    let delta_days = (target_date - start_date).num_days();
    let new_start = shifted_local_ms(occurrence.start_ms, target_date, occurrence.start_ms);
    let new_end = shifted_local_ms(
        occurrence.end_ms,
        end_date + chrono::Duration::days(delta_days),
        occurrence.end_ms,
    );
    if new_end > new_start {
        (new_start, new_end)
    } else {
        (new_start, new_end.max(new_start + 1))
    }
}

impl CalendarUi {
    pub fn new(now_ms: i64) -> Self {
        let today = today_local(now_ms);
        Self {
            view: CalendarView::Month,
            year: today.year(),
            month: today.month(),
            selected_date: today,
            editor: None,
            date_picker: None,
            day_date: None,
            shared_view: None,
            scope_prompt: None,
            dragging: None,
            drop_date: None,
        }
    }
}

fn local_time_text(ms: i64) -> String {
    match Local.timestamp_millis_opt(ms).single() {
        Some(dt) => format_time_hm(dt.hour() as u8, dt.minute() as u8),
        None => "09:00".into(),
    }
}

fn next_reminder_offset(current: Option<i32>, backwards: bool) -> Option<i32> {
    let index = REMINDER_OPTIONS
        .iter()
        .position(|option| *option == current)
        .unwrap_or(0);
    let len = REMINDER_OPTIONS.len();
    let next = if backwards {
        (index + len - 1) % len
    } else {
        (index + 1) % len
    };
    REMINDER_OPTIONS[next]
}

impl State {
    pub fn open_new_event(&mut self, tx: &mut Tx) {
        let date = self.calendar.selected_date;
        self.open_new_event_on(Some(date), tx);
    }

    /// Opens the editor for a new event on a particular day (or the selected day).
    pub fn open_new_event_on(&mut self, date: Option<NaiveDate>, tx: &mut Tx) {
        let now = self.now_ms();
        let date = date.unwrap_or_else(|| today_local(now));
        self.calendar.selected_date = date;
        self.calendar.year = date.year();
        self.calendar.month = date.month();
        self.calendar.day_date = None;
        self.calendar.editor = Some(EventEditor {
            id: None,
            title: TextEdit::default(),
            notes: TextEdit::default(),
            location: TextEdit::default(),
            start_date: date,
            end_date: date,
            start_time: TextEdit::new("09:00"),
            end_time: TextEdit::new("10:00"),
            all_day: false,
            repeat: CalendarRepeat::None,
            reminder_offset_min: Some(10),
            color: CalendarColor::Blue,
            error: None,
            occurrence_ms: None,
        });
        self.calendar.date_picker = None;
        self.calendar.scope_prompt = None;
        self.calendar.shared_view = None;
        self.settings_open = false;
        self.account_open = false;
        self.alarm_editor = None;
        self.todo_edit = None;
        self.section = crate::app::Section::Calendar;
        tx.focus("event-title", true);
    }

    pub fn open_edit_event(&mut self, id: u64, tx: &mut Tx) {
        if self.show_edit_event(id) {
            tx.focus("event-title", true);
        }
    }

    /// Opens the editor for one specific occurrence of a repeating event.
    pub fn open_edit_event_occurrence(&mut self, id: u64, occurrence_ms: i64, tx: &mut Tx) {
        if self.show_edit_event_at(id, Some(occurrence_ms)) {
            tx.focus("event-title", true);
        }
    }

    /// Populates the event editor without moving focus (used by headless scenes/tests).
    pub fn show_edit_event(&mut self, id: u64) -> bool {
        self.show_edit_event_at(id, None)
    }

    pub fn show_edit_event_at(&mut self, id: u64, occurrence_ms: Option<i64>) -> bool {
        let Some(event) = self.store.event(id).cloned() else {
            return false;
        };
        let occ_ms = occurrence_ms.unwrap_or(event.start_ms);
        let occurrence =
            calendar::event_occurrence_at(&event, occ_ms).unwrap_or(calendar::Occurrence {
                start_ms: event.start_ms,
                end_ms: event.end_ms,
                all_day: event.all_day,
                series_start_ms: event.start_ms,
            });
        let all_day = event.all_day;
        let start_date = local_date_of(occurrence.start_ms);
        let end_date = if all_day {
            local_date_of(occurrence.end_ms.saturating_sub(1).max(occurrence.start_ms))
        } else {
            local_date_of(occurrence.end_ms)
        };
        let (start_time, end_time) = if all_day {
            ("09:00".to_string(), "10:00".to_string())
        } else {
            (
                local_time_text(occurrence.start_ms),
                local_time_text(occurrence.end_ms),
            )
        };
        self.calendar.year = start_date.year();
        self.calendar.month = start_date.month();
        self.calendar.selected_date = start_date;
        self.calendar.day_date = None;
        self.calendar.shared_view = None;
        self.calendar.scope_prompt = None;
        self.calendar.editor = Some(EventEditor {
            id: Some(id),
            title: TextEdit::new(event.title),
            notes: TextEdit::new(event.notes),
            location: TextEdit::new(event.location),
            start_date,
            end_date,
            start_time: TextEdit::new(start_time),
            end_time: TextEdit::new(end_time),
            all_day,
            repeat: event.repeat,
            reminder_offset_min: event.reminder_offset_min,
            color: event.color,
            error: None,
            occurrence_ms: (event.repeat != CalendarRepeat::None).then_some(occ_ms),
        });
        self.calendar.date_picker = None;
        self.settings_open = false;
        self.account_open = false;
        self.alarm_editor = None;
        self.todo_edit = None;
        self.section = crate::app::Section::Calendar;
        true
    }

    pub fn close_event_editor(&mut self) {
        self.calendar.editor = None;
        self.calendar.date_picker = None;
        self.calendar.scope_prompt = None;
    }

    pub fn toggle_event_all_day(&mut self) {
        if let Some(editor) = self.calendar.editor.as_mut() {
            editor.all_day = !editor.all_day;
            editor.error = None;
        }
    }

    pub fn cycle_event_repeat(&mut self) {
        if let Some(editor) = self.calendar.editor.as_mut() {
            editor.repeat = editor.repeat.next();
        }
    }

    /// Live guardrail for event start/end time fields: digits + one colon, HH:MM shaped,
    /// capped at 5 chars, same shaping as the alarm and to-do schedule time fields.
    pub fn sanitize_event_time_edit(&mut self) {
        if let Some(editor) = self.calendar.editor.as_mut() {
            for field in [&mut editor.start_time, &mut editor.end_time] {
                let cleaned = sanitize_time_input(&field.text);
                if cleaned != field.text {
                    field.amend_text(cleaned);
                }
            }
            editor.error = None;
        }
    }

    pub fn cycle_event_reminder(&mut self) {
        if let Some(editor) = self.calendar.editor.as_mut() {
            editor.reminder_offset_min = next_reminder_offset(editor.reminder_offset_min, false);
        }
    }

    pub fn set_event_color(&mut self, color: CalendarColor) {
        if let Some(editor) = self.calendar.editor.as_mut() {
            editor.color = color;
        }
    }

    pub fn event_edit_toggle_date_picker(&mut self, target: EventDateField) {
        let Some(editor) = self.calendar.editor.as_ref() else {
            return;
        };
        if self
            .calendar
            .date_picker
            .as_ref()
            .is_some_and(|picker| picker.target == target)
        {
            self.calendar.date_picker = None;
            return;
        }
        let date = match target {
            EventDateField::Start => editor.start_date,
            EventDateField::End => editor.end_date,
        };
        self.calendar.date_picker = Some(EventDatePicker {
            target,
            year: date.year(),
            month: date.month(),
        });
    }

    pub fn close_event_date_picker(&mut self) {
        self.calendar.date_picker = None;
    }

    pub fn event_date_picker_step(&mut self, delta: i32) {
        if let Some(picker) = self.calendar.date_picker.as_mut() {
            let (year, month) = shift_month(picker.year, picker.month, delta);
            picker.year = year;
            picker.month = month;
        }
    }

    pub fn event_date_picker_today(&mut self) {
        let today = today_local(self.now_ms());
        if let Some(picker) = self.calendar.date_picker.as_mut() {
            picker.year = today.year();
            picker.month = today.month();
        }
        self.event_date_picker_pick(today);
    }

    pub fn event_date_picker_pick(&mut self, date: NaiveDate) {
        let Some(target) = self.calendar.date_picker.take().map(|picker| picker.target) else {
            return;
        };
        if let Some(editor) = self.calendar.editor.as_mut() {
            match target {
                EventDateField::Start => {
                    editor.start_date = date;
                    if editor.end_date < date {
                        editor.end_date = date;
                    }
                }
                EventDateField::End => {
                    editor.end_date = date;
                }
            }
            editor.error = None;
        }
    }

    fn validate_event_editor(&mut self, tx: &mut Tx) -> Option<EventDraft> {
        let editor = self.calendar.editor.as_mut()?;
        let title = editor.title.text.trim().to_string();
        if title.is_empty() {
            editor.error = Some("Give this event a title.".into());
            tx.focus("event-title", false);
            return None;
        }
        let start_date = editor.start_date;
        let end_date = editor.end_date;
        let all_day = editor.all_day;
        let repeat = editor.repeat;
        let reminder_offset_min = editor.reminder_offset_min;
        let color = editor.color;
        let location = editor.location.text.trim().to_string();
        let notes = editor.notes.text.trim().to_string();
        let (start_ms, end_ms) = if all_day {
            if end_date < start_date {
                editor.error = Some("End date must be on or after the start date.".into());
                return None;
            }
            (
                local_midnight_ms(start_date),
                local_midnight_ms(end_date + chrono::Duration::days(1)),
            )
        } else {
            let Some((sh, sm)) = parse_time_hm(&editor.start_time.text) else {
                editor.error = Some("Enter a start time between 00:00 and 23:59.".into());
                return None;
            };
            let Some((eh, em)) = parse_time_hm(&editor.end_time.text) else {
                editor.error = Some("Enter an end time between 00:00 and 23:59.".into());
                return None;
            };
            let start_ms = local_datetime_ms(start_date, sh, sm);
            let end_ms = local_datetime_ms(end_date, eh, em);
            if end_ms <= start_ms {
                editor.error = Some("End must be after start.".into());
                return None;
            }
            if end_ms.saturating_sub(start_ms) > 3660 * 24 * 60 * 60 * 1000 {
                editor.error = Some("That event is too long.".into());
                return None;
            }
            (start_ms, end_ms)
        };
        if title.len() > 2000 {
            editor.error = Some("Title is too long.".into());
            return None;
        }
        if notes.len() > 20 * 1024 {
            editor.error = Some("Notes are too long — keep them under 20 KB.".into());
            return None;
        }
        if location.len() > 500 {
            editor.error = Some("Location is too long.".into());
            return None;
        }
        Some(EventDraft {
            id: editor.id,
            occurrence_ms: editor.occurrence_ms,
            title,
            notes,
            location,
            start_date,
            end_date,
            start_ms,
            end_ms,
            all_day,
            repeat,
            reminder_offset_min,
            color,
        })
    }

    fn create_event_from_draft(&mut self, draft: EventDraft) {
        let now = self.now_ms();
        let start_date = draft.start_date;
        let before = self.begin_change();
        self.store.add_event(CalendarEvent {
            id: 0,
            title: draft.title,
            notes: draft.notes,
            location: draft.location,
            start_ms: draft.start_ms,
            end_ms: draft.end_ms,
            all_day: draft.all_day,
            repeat: draft.repeat,
            reminder_offset_min: draft.reminder_offset_min,
            color: draft.color,
            created_ms: now,
            updated_ms: now,
            reminded_for_ms: None,
            excluded_ms: Vec::new(),
        });
        self.commit_change("new event", before);
        self.calendar.editor = None;
        self.calendar.date_picker = None;
        self.calendar.scope_prompt = None;
        self.calendar.selected_date = start_date;
        self.calendar.year = start_date.year();
        self.calendar.month = start_date.month();
        self.touch();
        self.nudge_sync();
        self.toast("Event added");
    }

    fn apply_save_event(&mut self, id: u64, draft: EventDraft, scope: EventScope) {
        let Some(existing) = self.store.event(id).cloned() else {
            return;
        };
        let now = self.now_ms();
        let repeats = existing.repeat != CalendarRepeat::None;
        let before = self.begin_change();
        if repeats && scope == EventScope::Occurrence {
            let occurrence_ms = draft.occurrence_ms.unwrap_or(existing.start_ms);
            if let Some(event) = self.store.event_mut(id) {
                if !event.excluded_ms.contains(&occurrence_ms) {
                    event.excluded_ms.push(occurrence_ms);
                    event.excluded_ms.sort_unstable();
                }
                event.updated_ms = now;
            }
            self.store.add_event(CalendarEvent {
                id: 0,
                title: draft.title,
                notes: draft.notes,
                location: draft.location,
                start_ms: draft.start_ms,
                end_ms: draft.end_ms,
                all_day: draft.all_day,
                repeat: CalendarRepeat::None,
                reminder_offset_min: draft.reminder_offset_min,
                color: draft.color,
                created_ms: now,
                updated_ms: now,
                reminded_for_ms: None,
                excluded_ms: Vec::new(),
            });
            self.commit_change("edit occurrence", before);
            self.calendar.editor = None;
            self.calendar.date_picker = None;
            self.calendar.scope_prompt = None;
            self.calendar.selected_date = draft.start_date;
            self.calendar.year = draft.start_date.year();
            self.calendar.month = draft.start_date.month();
            self.touch();
            self.nudge_sync();
            self.toast_undo("Event updated");
            return;
        }
        let (new_start, new_end) =
            if repeats && scope == EventScope::All && draft.occurrence_ms.is_some() {
                let occurrence_ms = draft.occurrence_ms.unwrap_or(existing.start_ms);
                if existing.all_day {
                    let delta_days = (draft.start_date - local_date_of(occurrence_ms)).num_days();
                    let new_start_date =
                        local_date_of(existing.start_ms) + chrono::Duration::days(delta_days);
                    let duration_days = (draft.end_date - draft.start_date).num_days().max(0) + 1;
                    (
                        local_midnight_ms(new_start_date),
                        local_midnight_ms(new_start_date + chrono::Duration::days(duration_days)),
                    )
                } else {
                    let delta_ms = draft.start_ms - occurrence_ms;
                    let new_start = existing.start_ms.saturating_add(delta_ms);
                    let duration = draft.end_ms.saturating_sub(draft.start_ms);
                    (new_start, new_start.saturating_add(duration))
                }
            } else {
                (draft.start_ms, draft.end_ms)
            };
        let schedule_changed = existing.start_ms != new_start
            || existing.end_ms != new_end
            || existing.all_day != draft.all_day
            || existing.repeat != draft.repeat
            || existing.reminder_offset_min != draft.reminder_offset_min;
        let shifted_exclusions = if schedule_changed {
            shifted_exclusions(&existing, new_start, draft.all_day)
        } else {
            existing.excluded_ms.clone()
        };
        if let Some(event) = self.store.event_mut(id) {
            event.title = draft.title;
            event.notes = draft.notes;
            event.location = draft.location;
            event.start_ms = new_start;
            event.end_ms = new_end;
            event.all_day = draft.all_day;
            event.repeat = draft.repeat;
            event.reminder_offset_min = draft.reminder_offset_min;
            event.color = draft.color;
            event.updated_ms = now;
            event.excluded_ms = shifted_exclusions;
            if schedule_changed {
                event.reminded_for_ms = None;
            }
        }
        self.commit_change("edit event", before);
        self.calendar.editor = None;
        self.calendar.date_picker = None;
        self.calendar.scope_prompt = None;
        let selected = local_date_of(new_start);
        self.calendar.selected_date = selected;
        self.calendar.year = selected.year();
        self.calendar.month = selected.month();
        self.touch();
        self.nudge_sync();
        self.toast_undo("Event saved");
    }

    pub fn save_event_editor(&mut self, tx: &mut Tx) -> bool {
        let Some(draft) = self.validate_event_editor(tx) else {
            return false;
        };
        let Some(id) = draft.id else {
            self.create_event_from_draft(draft);
            return true;
        };
        let repeats = self
            .store
            .event(id)
            .is_some_and(|event| event.repeat != CalendarRepeat::None);
        if repeats && self.calendar.scope_prompt.is_none() {
            let occurrence_ms = draft
                .occurrence_ms
                .or_else(|| self.store.event(id).map(|event| event.start_ms))
                .unwrap_or(draft.start_ms);
            self.calendar.scope_prompt = Some(EventScopePrompt {
                action: EventScopeAction::Save,
                event_id: id,
                occurrence_ms,
                target_date: None,
            });
            return false;
        }
        self.apply_save_event(id, draft, EventScope::All);
        true
    }

    fn apply_delete_event(&mut self, id: u64, occurrence_ms: i64, scope: EventScope) {
        let Some(existing) = self.store.event(id).cloned() else {
            return;
        };
        let now = self.now_ms();
        let before = self.begin_change();
        if existing.repeat != CalendarRepeat::None && scope == EventScope::Occurrence {
            if let Some(event) = self.store.event_mut(id) {
                if !event.excluded_ms.contains(&occurrence_ms) {
                    event.excluded_ms.push(occurrence_ms);
                    event.excluded_ms.sort_unstable();
                }
                event.updated_ms = now;
            }
            self.commit_change("delete occurrence", before);
            self.calendar.editor = None;
            self.calendar.date_picker = None;
            self.calendar.scope_prompt = None;
            self.touch();
            self.nudge_sync();
            self.toast_undo("Occurrence deleted");
            return;
        }
        if self.store.delete_event(id).is_some() {
            self.commit_change("delete event", before);
            self.calendar.editor = None;
            self.calendar.date_picker = None;
            self.calendar.scope_prompt = None;
            self.touch();
            self.nudge_sync();
            self.toast_undo("Event deleted");
        }
    }

    pub fn delete_event_editor(&mut self) {
        let Some(id) = self.calendar.editor.as_ref().and_then(|editor| editor.id) else {
            return;
        };
        let Some(event) = self.store.event(id).cloned() else {
            return;
        };
        if event.repeat != CalendarRepeat::None && self.calendar.scope_prompt.is_none() {
            let occurrence_ms = self
                .calendar
                .editor
                .as_ref()
                .and_then(|editor| editor.occurrence_ms)
                .unwrap_or(event.start_ms);
            self.calendar.scope_prompt = Some(EventScopePrompt {
                action: EventScopeAction::Delete,
                event_id: id,
                occurrence_ms,
                target_date: None,
            });
            return;
        }
        let occurrence_ms = self
            .calendar
            .editor
            .as_ref()
            .and_then(|editor| editor.occurrence_ms)
            .unwrap_or(event.start_ms);
        self.apply_delete_event(id, occurrence_ms, EventScope::All);
    }

    pub fn cancel_event_scope(&mut self) {
        self.calendar.scope_prompt = None;
    }

    pub fn confirm_event_scope(&mut self, scope: EventScope, tx: &mut Tx) {
        let Some(prompt) = self.calendar.scope_prompt.take() else {
            return;
        };
        match prompt.action {
            EventScopeAction::Save => {
                if let Some(draft) = self.validate_event_editor(tx) {
                    self.apply_save_event(prompt.event_id, draft, scope);
                }
            }
            EventScopeAction::Delete => {
                self.apply_delete_event(prompt.event_id, prompt.occurrence_ms, scope);
            }
            EventScopeAction::Move => {
                if let Some(target_date) = prompt.target_date {
                    self.apply_move_event(
                        prompt.event_id,
                        prompt.occurrence_ms,
                        target_date,
                        scope,
                    );
                }
            }
        }
    }

    pub fn begin_calendar_drag(&mut self, drag: CalendarDrag) {
        self.calendar.dragging = Some(drag);
        self.calendar.drop_date = None;
    }

    pub fn hover_calendar_drop(&mut self, date: NaiveDate) {
        if self.calendar.dragging.is_some() {
            self.calendar.drop_date = Some(date);
        }
    }

    pub fn clear_calendar_drop(&mut self, date: NaiveDate) {
        if self.calendar.drop_date == Some(date) {
            self.calendar.drop_date = None;
        }
    }

    pub fn finish_calendar_drag(&mut self) {
        self.calendar.dragging = None;
        self.calendar.drop_date = None;
    }

    pub fn drop_calendar_event(&mut self, drag: CalendarDrag, date: NaiveDate, _tx: &mut Tx) {
        self.finish_calendar_drag();
        let Some(event) = self.store.event(drag.event_id).cloned() else {
            return;
        };
        if local_date_of(drag.occurrence_ms) == date {
            return;
        }
        if event.repeat != CalendarRepeat::None {
            self.calendar.scope_prompt = Some(EventScopePrompt {
                action: EventScopeAction::Move,
                event_id: drag.event_id,
                occurrence_ms: drag.occurrence_ms,
                target_date: Some(date),
            });
            return;
        }
        self.apply_move_event(drag.event_id, drag.occurrence_ms, date, EventScope::All);
    }

    fn apply_move_event(
        &mut self,
        id: u64,
        occurrence_ms: i64,
        target_date: NaiveDate,
        scope: EventScope,
    ) {
        let Some(existing) = self.store.event(id).cloned() else {
            return;
        };
        let now = self.now_ms();
        let before = self.begin_change();
        if existing.repeat != CalendarRepeat::None && scope == EventScope::Occurrence {
            let occurrence = calendar::event_occurrence_at(&existing, occurrence_ms).unwrap_or(
                calendar::Occurrence {
                    start_ms: existing.start_ms,
                    end_ms: existing.end_ms,
                    all_day: existing.all_day,
                    series_start_ms: existing.start_ms,
                },
            );
            let (new_start, new_end) = shift_occurrence_to_date(&occurrence, target_date);
            if let Some(event) = self.store.event_mut(id) {
                if !event.excluded_ms.contains(&occurrence_ms) {
                    event.excluded_ms.push(occurrence_ms);
                    event.excluded_ms.sort_unstable();
                }
                event.updated_ms = now;
            }
            self.store.add_event(CalendarEvent {
                id: 0,
                title: existing.title,
                notes: existing.notes,
                location: existing.location,
                start_ms: new_start,
                end_ms: new_end,
                all_day: existing.all_day,
                repeat: CalendarRepeat::None,
                reminder_offset_min: existing.reminder_offset_min,
                color: existing.color,
                created_ms: now,
                updated_ms: now,
                reminded_for_ms: None,
                excluded_ms: Vec::new(),
            });
            self.commit_change("move occurrence", before);
            self.calendar.scope_prompt = None;
            self.calendar.selected_date = target_date;
            self.calendar.year = target_date.year();
            self.calendar.month = target_date.month();
            self.touch();
            self.nudge_sync();
            self.toast_undo("Event moved");
            return;
        }
        let delta_days = (target_date - local_date_of(occurrence_ms)).num_days();
        let (new_start, new_end) = shift_event_by_days(&existing, delta_days);
        let shifted_exclusions = if existing.repeat != CalendarRepeat::None && delta_days != 0 {
            existing
                .excluded_ms
                .iter()
                .map(|&ms| {
                    shifted_local_ms(
                        ms,
                        local_date_of(ms) + chrono::Duration::days(delta_days),
                        ms,
                    )
                })
                .collect()
        } else {
            existing.excluded_ms.clone()
        };
        if let Some(event) = self.store.event_mut(id) {
            event.start_ms = new_start;
            event.end_ms = new_end;
            event.excluded_ms = shifted_exclusions;
            event.updated_ms = now;
            event.reminded_for_ms = None;
        }
        self.commit_change("move event", before);
        self.calendar.scope_prompt = None;
        self.calendar.selected_date = target_date;
        self.calendar.year = target_date.year();
        self.calendar.month = target_date.month();
        self.touch();
        self.nudge_sync();
        self.toast_undo("Event moved");
    }

    pub fn calendar_set_view(&mut self, view: CalendarView) {
        self.calendar.view = view;
        self.calendar.day_date = None;
    }

    pub fn calendar_step(&mut self, delta: i32) {
        match self.calendar.view {
            CalendarView::Month => {
                let (year, month) = shift_month(self.calendar.year, self.calendar.month, delta);
                self.calendar.year = year;
                self.calendar.month = month;
            }
            CalendarView::Upcoming => {
                // Upcoming always follows today; clicking the arrows returns to month navigation.
                let today = today_local(self.now_ms());
                let (year, month) = shift_month(today.year(), today.month(), delta);
                self.calendar.view = CalendarView::Month;
                self.calendar.year = year;
                self.calendar.month = month;
            }
        }
    }

    pub fn calendar_today(&mut self) {
        let today = today_local(self.now_ms());
        self.calendar.year = today.year();
        self.calendar.month = today.month();
        self.calendar.selected_date = today;
    }

    pub fn calendar_month_title(&self) -> String {
        format!(
            "{} {}",
            crate::model::month_name(self.calendar.month),
            self.calendar.year
        )
    }

    pub fn open_day_overlay(&mut self, date: NaiveDate) {
        self.calendar.selected_date = date;
        self.calendar.day_date = Some(date);
    }

    pub fn close_day_overlay(&mut self) {
        self.calendar.day_date = None;
    }

    pub fn open_shared_event_view(&mut self, owner_user_id: i64, event_id: &str) {
        let Some(event) = self
            .shared
            .workspace
            .with_me
            .events
            .iter()
            .find(|event| event.owner_user_id == owner_user_id && event.event_id == event_id)
            .cloned()
        else {
            return;
        };
        self.calendar.shared_view = Some(event.clone());
        self.calendar.day_date = None;
        self.calendar.editor = None;
        self.section = crate::app::Section::Calendar;
        let date = local_date_of(event.start_ms);
        self.calendar.selected_date = date;
        self.calendar.year = date.year();
        self.calendar.month = date.month();
    }

    pub fn close_shared_event_view(&mut self) {
        self.calendar.shared_view = None;
    }

    pub fn event_is_shared_by_me(&self, id: u64) -> bool {
        sync::mapped_remote_id(&self.sync.data.workspace, sync::SyncKind::CalendarEvent, id)
            .is_some_and(|remote| {
                self.shared
                    .workspace
                    .by_me
                    .events
                    .iter()
                    .any(|shared| shared == &remote)
            })
    }

    pub fn event_remote_id(&self, id: u64) -> Option<String> {
        sync::mapped_remote_id(&self.sync.data.workspace, sync::SyncKind::CalendarEvent, id)
    }

    /// Checks event reminders and fires desktop/toast notifications once per occurrence.
    pub fn poll_calendar_reminders(&mut self, now: i64, _tx: &mut Tx) -> bool {
        let due = calendar::due_reminders(&self.store.events, now);
        if due.is_empty() {
            return false;
        }
        let mut first: Option<(String, String)> = None;
        for (id, occ) in &due {
            let Some(event) = self.store.event_mut(*id) else {
                continue;
            };
            event.reminded_for_ms = Some(occ.start_ms);
            event.updated_ms = event.updated_ms.max(now);
            if first.is_none() {
                let title = if event.title.trim().is_empty() {
                    "Event".to_string()
                } else {
                    event.title.trim().to_string()
                };
                let when = if occ.all_day {
                    "All day".to_string()
                } else {
                    local_time_text(occ.start_ms)
                };
                first = Some((title, when));
            }
        }
        if due.len() == 1
            && let Some((title, when)) = first
        {
            self.toast(format!("Reminder: {title}"));
            if self.realtime() {
                crate::tray::notify_info(
                    &format!("Sol calendar · {when}"),
                    &format!("{title} starts soon"),
                );
            }
        } else {
            let count = due.len();
            self.toast(format!("{count} event reminders are due"));
            if self.realtime() {
                crate::tray::notify_info(
                    "Sol calendar",
                    &format!("{count} event reminders are waiting."),
                );
            }
        }
        self.touch();
        true
    }

    pub fn export_calendar_ics(&mut self, tx: &mut Tx) {
        let now = self.now_ms();
        let text = calendar::export_ics(&self.store.events, now);
        let bytes = text.into_bytes();
        let filename = "sol-calendar.ics".to_string();
        if self.realtime() {
            let opts = rune::FileDialogOptions {
                title: "Export calendar".into(),
                file_name: Some(filename.clone()),
                filters: vec![("iCalendar".into(), vec!["ics".into()])],
                ..Default::default()
            };
            let bytes_for_cb = bytes.clone();
            let fallback_bytes = bytes;
            let fallback_name = filename.clone();
            tx.pick_save_file(opts, move |s: &mut State, res, _| match res {
                Ok(Some(handle)) => match handle.write_bytes(&bytes_for_cb) {
                    Ok(()) => s.toast(format!("Exported {}", handle.name())),
                    Err(err) => s.toast(format!("Couldn't save calendar: {err}")),
                },
                Ok(None) => {}
                Err(_) => {
                    let _ = s.write_export_fallback(&fallback_name, &fallback_bytes);
                }
            });
        } else {
            let _ = self.write_export_fallback(&filename, &bytes);
        }
    }

    pub fn import_calendar_handles(&mut self, handles: &[rune::FileHandle]) {
        let mut imported = 0usize;
        let mut last_error: Option<String> = None;
        let now = self.now_ms();
        let before = self.begin_change();
        for handle in handles {
            let Ok(bytes) = handle.read_bytes() else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            match calendar::import_ics(&mut self.store, &text, now) {
                Ok(count) => imported += count,
                Err(error) => last_error = Some(error),
            }
        }
        if imported > 0 {
            self.commit_change("import calendar", before);
            self.calendar.shared_view = None;
            self.touch();
            self.nudge_sync();
            self.toast(format!(
                "Imported {imported} event{}",
                if imported == 1 { "" } else { "s" }
            ));
        } else {
            self.toast(
                last_error.unwrap_or_else(|| "No calendar events found in that file.".into()),
            );
        }
    }

    pub fn import_calendar_text(&mut self, text: &str, now: i64) -> Result<usize, String> {
        let before = self.begin_change();
        let count = calendar::import_ics(&mut self.store, text, now)?;
        self.commit_change("import calendar", before);
        self.calendar.shared_view = None;
        self.touch();
        self.nudge_sync();
        self.toast(format!(
            "Imported {count} event{}",
            if count == 1 { "" } else { "s" }
        ));
        Ok(count)
    }
}
