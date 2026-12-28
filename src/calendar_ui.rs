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
        });
        self.calendar.date_picker = None;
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

    /// Populates the event editor without moving focus (used by headless scenes/tests).
    pub fn show_edit_event(&mut self, id: u64) -> bool {
        let Some(event) = self.store.event(id).cloned() else {
            return false;
        };
        let start_date = local_date_of(event.start_ms);
        let end_date = if event.all_day {
            local_date_of(event.end_ms.saturating_sub(1).max(event.start_ms))
        } else {
            local_date_of(event.end_ms)
        };
        let (start_time, end_time) = if event.all_day {
            ("09:00".to_string(), "10:00".to_string())
        } else {
            (
                local_time_text(event.start_ms),
                local_time_text(event.end_ms),
            )
        };
        self.calendar.year = start_date.year();
        self.calendar.month = start_date.month();
        self.calendar.selected_date = start_date;
        self.calendar.day_date = None;
        self.calendar.shared_view = None;
        self.calendar.editor = Some(EventEditor {
            id: Some(id),
            title: TextEdit::new(event.title),
            notes: TextEdit::new(event.notes),
            location: TextEdit::new(event.location),
            start_date,
            end_date,
            start_time: TextEdit::new(start_time),
            end_time: TextEdit::new(end_time),
            all_day: event.all_day,
            repeat: event.repeat,
            reminder_offset_min: event.reminder_offset_min,
            color: event.color,
            error: None,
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

    pub fn save_event_editor(&mut self, tx: &mut Tx) -> bool {
        let now = self.now_ms();
        let Some(editor) = self.calendar.editor.as_mut() else {
            return false;
        };
        let title = editor.title.text.trim().to_string();
        if title.is_empty() {
            editor.error = Some("Give this event a title.".into());
            tx.focus("event-title", false);
            return false;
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
                return false;
            }
            (
                local_midnight_ms(start_date),
                local_midnight_ms(end_date + chrono::Duration::days(1)),
            )
        } else {
            let Some((sh, sm)) = parse_time_hm(&editor.start_time.text) else {
                editor.error = Some("Enter a start time between 00:00 and 23:59.".into());
                return false;
            };
            let Some((eh, em)) = parse_time_hm(&editor.end_time.text) else {
                editor.error = Some("Enter an end time between 00:00 and 23:59.".into());
                return false;
            };
            let start_ms = local_datetime_ms(start_date, sh, sm);
            let end_ms = local_datetime_ms(end_date, eh, em);
            if end_ms <= start_ms {
                editor.error = Some("End must be after start.".into());
                return false;
            }
            if end_ms.saturating_sub(start_ms) > 3660 * 24 * 60 * 60 * 1000 {
                editor.error = Some("That event is too long.".into());
                return false;
            }
            (start_ms, end_ms)
        };
        if title.len() > 2000 {
            editor.error = Some("Title is too long.".into());
            return false;
        }
        if notes.len() > 20 * 1024 {
            editor.error = Some("Notes are too long — keep them under 20 KB.".into());
            return false;
        }
        if location.len() > 500 {
            editor.error = Some("Location is too long.".into());
            return false;
        }
        let id = editor.id;
        let before = self.begin_change();
        match id {
            Some(id) => {
                if let Some(event) = self.store.event_mut(id) {
                    let schedule_changed = event.start_ms != start_ms
                        || event.end_ms != end_ms
                        || event.all_day != all_day
                        || event.repeat != repeat
                        || event.reminder_offset_min != reminder_offset_min;
                    event.title = title;
                    event.notes = notes;
                    event.location = location;
                    event.start_ms = start_ms;
                    event.end_ms = end_ms;
                    event.all_day = all_day;
                    event.repeat = repeat;
                    event.reminder_offset_min = reminder_offset_min;
                    event.color = color;
                    event.updated_ms = now;
                    if schedule_changed {
                        event.reminded_for_ms = None;
                    }
                }
                self.commit_change("edit event", before);
                self.calendar.editor = None;
                self.calendar.date_picker = None;
                self.calendar.selected_date = start_date;
                self.calendar.year = start_date.year();
                self.calendar.month = start_date.month();
                self.touch();
                self.nudge_sync();
                self.toast("Event saved");
                true
            }
            None => {
                let new_id = self.store.add_event(CalendarEvent {
                    id: 0,
                    title,
                    notes,
                    location,
                    start_ms,
                    end_ms,
                    all_day,
                    repeat,
                    reminder_offset_min,
                    color,
                    created_ms: now,
                    updated_ms: now,
                    reminded_for_ms: None,
                });
                let _ = new_id;
                self.commit_change("new event", before);
                self.calendar.editor = None;
                self.calendar.date_picker = None;
                self.calendar.selected_date = start_date;
                self.calendar.year = start_date.year();
                self.calendar.month = start_date.month();
                self.touch();
                self.nudge_sync();
                self.toast("Event added");
                true
            }
        }
    }

    pub fn delete_event_editor(&mut self) {
        let Some(id) = self.calendar.editor.as_ref().and_then(|editor| editor.id) else {
            return;
        };
        let before = self.begin_change();
        if self.store.delete_event(id).is_some() {
            self.commit_change("delete event", before);
            self.calendar.editor = None;
            self.calendar.date_picker = None;
            self.touch();
            self.nudge_sync();
            self.toast("Event deleted");
        }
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
