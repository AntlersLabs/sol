//! Calendar page: Month and Upcoming views, event editor, date picker, shared event viewer.

use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike};
use rune::tok::motion;
use rune::{Align, Color, Cursor, DragPayload, El, ScrollSpec, Tx, col, el, row, text, text_input};

use crate::app::{Section, State, parse_time_hm, today_local};
use crate::calendar::{self, alarm_occurrences, occurrences_for, reminder_label};
use crate::calendar_ui::{
    CalendarDrag, CalendarView, EventDateField, EventScope, EventScopeAction,
};
use crate::icons::{Icon, icon};
use crate::model::{
    CalendarColor, CalendarRepeat, Priority, format_date_long, format_date_medium, format_time_hm,
    local_date_of,
};
use crate::sync::SharedEvent;
use crate::theme::*;
use crate::views::sharing::user_color;
use crate::widgets::*;

const MONTH_W: f32 = 1120.0;
const DAY_HEADERS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const UPCOMING_DAYS: i64 = 120;
const UPCOMING_LIMIT: usize = 80;

#[derive(Clone, Copy, Debug)]
enum EntryTint {
    Event(CalendarColor),
    Shared(CalendarColor),
    Todo(Priority),
    Alarm(Priority),
}

#[derive(Clone)]
enum EntryKind {
    Event(u64, i64),
    Shared(Box<SharedEvent>),
    Todo(u64),
    Alarm(u64),
}

#[derive(Clone)]
struct Entry {
    start_ms: i64,
    end_ms: i64,
    all_day: bool,
    title: String,
    tint: EntryTint,
    kind: EntryKind,
    repeat_label: Option<String>,
    location: String,
}

pub fn color_of(color: CalendarColor, p: &Palette) -> Color {
    match color {
        CalendarColor::Blue => p.accent,
        CalendarColor::Green => p.success,
        CalendarColor::Amber => p.priority[1],
        CalendarColor::Rose => p.priority[3],
        CalendarColor::Violet => p.syntax_keyword,
    }
}

fn tint_of(tint: EntryTint, p: &Palette) -> Color {
    match tint {
        EntryTint::Event(color) | EntryTint::Shared(color) => color_of(color, p),
        EntryTint::Todo(priority) | EntryTint::Alarm(priority) => p.priority(priority),
    }
}

impl Entry {
    fn covers(&self, date: NaiveDate) -> bool {
        let start = local_date_of(self.start_ms);
        if self.all_day {
            let end = local_date_of(self.end_ms.max(self.start_ms + 1));
            let end = if end <= start {
                start + chrono::Duration::days(1)
            } else {
                end
            };
            date >= start && date < end
        } else {
            let end = local_date_of(self.end_ms.saturating_sub(1).max(self.start_ms));
            date >= start && date <= end.max(start)
        }
    }

    fn start_date(&self) -> NaiveDate {
        local_date_of(self.start_ms)
    }

    fn end_date(&self) -> NaiveDate {
        if self.all_day {
            let start = self.start_date();
            let end = local_date_of(self.end_ms.max(self.start_ms + 1)) - chrono::Duration::days(1);
            end.max(start)
        } else {
            let start = self.start_date();
            let end = local_date_of(self.end_ms.saturating_sub(1).max(self.start_ms));
            end.max(start)
        }
    }

    fn icon(&self) -> Icon {
        match self.kind {
            EntryKind::Event(..) => Icon::Calendar,
            EntryKind::Shared(_) => Icon::Share,
            EntryKind::Todo(_) => Icon::Checklist,
            EntryKind::Alarm(_) => Icon::Bell,
        }
    }

    fn source_label(&self) -> &'static str {
        match self.kind {
            EntryKind::Event(..) => "Event",
            EntryKind::Shared(_) => "Shared event",
            EntryKind::Todo(_) => "To-do",
            EntryKind::Alarm(_) => "Alarm",
        }
    }

    fn time_parts(&self) -> (String, String) {
        if self.all_day {
            let start = local_date_of(self.start_ms);
            let end_inclusive = self.end_date();
            if end_inclusive > start {
                let days = (end_inclusive - start).num_days() + 1;
                return ("All day".into(), format!("{days} days"));
            }
            return ("All day".into(), String::new());
        }
        let start = Local
            .timestamp_millis_opt(self.start_ms)
            .single()
            .map(|dt| format_time_hm(dt.hour() as u8, dt.minute() as u8))
            .unwrap_or_else(|| "00:00".into());
        if self.end_ms <= self.start_ms.saturating_add(60_000) {
            return (start, String::new());
        }
        let end = Local
            .timestamp_millis_opt(self.end_ms)
            .single()
            .map(|dt| format_time_hm(dt.hour() as u8, dt.minute() as u8))
            .unwrap_or_else(|| start.clone());
        if local_date_of(self.end_ms.saturating_sub(1).max(self.start_ms)) == self.start_date() {
            (start, end)
        } else {
            let end_date = local_date_of(self.end_ms.saturating_sub(1).max(self.start_ms));
            (start, format_date_medium(end_date))
        }
    }

    fn meta_text(&self) -> String {
        let mut parts = Vec::new();
        match &self.kind {
            EntryKind::Event(..) => {
                if !self.location.trim().is_empty() {
                    parts.push(self.location.trim().to_string());
                }
            }
            EntryKind::Shared(event) => {
                parts.push(format!("Shared by {}", event.owner_label()));
                if !self.location.trim().is_empty() {
                    parts.push(self.location.trim().to_string());
                }
            }
            EntryKind::Todo(_) => {
                if let EntryTint::Todo(priority) = self.tint {
                    parts.push(format!("{} priority", priority.label()));
                }
            }
            EntryKind::Alarm(_) => {
                if let EntryTint::Alarm(priority) = self.tint {
                    parts.push(format!("{} priority", priority.label()));
                }
            }
        }
        if let Some(repeat) = &self.repeat_label {
            parts.push(repeat.clone());
        }
        parts.join(" · ")
    }
}

fn collect_entries(
    s: &State,
    range_start: i64,
    range_end: i64,
    now: i64,
    p: &Palette,
) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for event in &s.store.events {
        for occ in calendar::event_occurrences(event, range_start, range_end) {
            entries.push(Entry {
                start_ms: occ.start_ms,
                end_ms: occ.end_ms,
                all_day: occ.all_day,
                title: if event.title.trim().is_empty() {
                    "Untitled event".into()
                } else {
                    event.title.clone()
                },
                tint: EntryTint::Event(event.color),
                kind: EntryKind::Event(event.id, occ.start_ms),
                repeat_label: (event.repeat != CalendarRepeat::None)
                    .then(|| event.repeat.short_label().to_string()),
                location: event.location.clone(),
            });
        }
    }
    for shared in &s.shared.workspace.with_me.events {
        for occ in occurrences_for(
            shared.start_ms,
            shared.end_ms,
            shared.all_day,
            shared.repeat_kind(),
            range_start,
            range_end,
        ) {
            entries.push(Entry {
                start_ms: occ.start_ms,
                end_ms: occ.end_ms,
                all_day: occ.all_day,
                title: if shared.title.trim().is_empty() {
                    "Untitled event".into()
                } else {
                    shared.title.clone()
                },
                tint: EntryTint::Shared(shared.color_kind()),
                kind: EntryKind::Shared(Box::new(shared.clone())),
                repeat_label: (shared.repeat_kind() != CalendarRepeat::None)
                    .then(|| shared.repeat_kind().short_label().to_string()),
                location: shared.location.clone(),
            });
        }
    }
    for todo in &s.store.todos {
        if todo.done {
            continue;
        }
        let Some(due) = todo.due_ms else {
            continue;
        };
        if due >= range_start && due < range_end {
            entries.push(Entry {
                start_ms: due,
                end_ms: due.saturating_add(1),
                all_day: false,
                title: if todo.title.trim().is_empty() {
                    "To-do".into()
                } else {
                    todo.title.clone()
                },
                tint: EntryTint::Todo(todo.priority),
                kind: EntryKind::Todo(todo.id),
                repeat_label: todo.repeat.as_ref().map(|repeat| repeat.label()),
                location: String::new(),
            });
        }
    }
    for alarm in &s.store.alarms {
        for occ in alarm_occurrences(alarm, range_start, range_end, now) {
            entries.push(Entry {
                start_ms: occ.start_ms,
                end_ms: occ.end_ms.max(occ.start_ms + 1),
                all_day: false,
                title: if alarm.label.trim().is_empty() {
                    "Alarm".into()
                } else {
                    alarm.label.clone()
                },
                tint: EntryTint::Alarm(alarm.priority),
                kind: EntryKind::Alarm(alarm.id),
                repeat_label: Some(if alarm.is_monthly() {
                    alarm.repeat_label()
                } else if alarm.repeat.once() {
                    "Once".to_string()
                } else {
                    "Weekly".to_string()
                }),
                location: String::new(),
            });
        }
    }
    let _ = p;
    entries.sort_by(|a, b| {
        a.start_ms
            .cmp(&b.start_ms)
            .then(b.all_day.cmp(&a.all_day))
            .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    entries
}

fn activate_entry(s: &mut State, kind: EntryKind, tx: &mut Tx) {
    match kind {
        EntryKind::Event(id, occurrence_ms) => {
            s.calendar.day_date = None;
            s.open_edit_event_occurrence(id, occurrence_ms, tx);
        }
        EntryKind::Shared(event) => {
            s.open_shared_event_view(event.owner_user_id, &event.event_id);
        }
        EntryKind::Todo(id) => {
            s.calendar.day_date = None;
            s.set_section(Section::Todos);
            s.todo_filter = crate::model::TodoFilter::Active;
            s.begin_todo_edit(id, tx);
        }
        EntryKind::Alarm(id) => {
            s.calendar.day_date = None;
            s.open_edit_alarm(id);
        }
    }
}

fn clickable(el: El, kind: EntryKind) -> El {
    el.role("button")
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .hover_fill(Color::WHITE.alpha(0.035))
        .press_fill(Color::WHITE.alpha(0.06))
        .motion(motion::SNAPPY)
        .on_press(move |s: &mut State, tx: &mut Tx| activate_entry(s, kind.clone(), tx))
}

fn event_drag(kind: &EntryKind) -> Option<CalendarDrag> {
    match kind {
        EntryKind::Event(id, occurrence_ms) => Some(CalendarDrag {
            event_id: *id,
            occurrence_ms: *occurrence_ms,
        }),
        _ => None,
    }
}

fn calendar_drag_source(el: El, kind: &EntryKind) -> El {
    let Some(drag) = event_drag(kind) else {
        return el;
    };
    el.on_drag_payload(move |_: &State| Some(DragPayload::new(drag)))
        .on_payload_drag_start(|s: &mut State, payload, _tx| {
            if let Some(drag) = payload.downcast_ref::<CalendarDrag>() {
                s.begin_calendar_drag(*drag);
            }
        })
        .on_payload_drag_end(|s: &mut State, _outcome, _tx| s.finish_calendar_drag())
}

fn calendar_drop_target(el: El, date: NaiveDate) -> El {
    el.accepts_payload(|s: &State, payload| {
        payload
            .downcast_ref::<CalendarDrag>()
            .is_some_and(|drag| s.store.event(drag.event_id).is_some())
    })
    .on_payload_hover(move |s: &mut State, hover, _tx| {
        if hover.downcast_ref::<CalendarDrag>().is_none() {
            return;
        }
        if hover.over() {
            s.hover_calendar_drop(date);
        } else if hover.left() {
            s.clear_calendar_drop(date);
        }
    })
    .on_payload_drop(move |s: &mut State, payload, _point, tx| {
        if let Some(drag) = payload.downcast_ref::<CalendarDrag>().copied() {
            s.drop_calendar_event(drag, date, tx);
        }
    })
}

pub fn view(s: &State, p: &Palette) -> El {
    let now = s.now_ms();
    let today = today_local(now);
    let toolbar = row()
        .key("calendar-toolbar")
        .w_full()
        .h(54.0)
        .px(44.0)
        .center_y()
        .justify_between()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            row()
                .gap(7.0)
                .center_y()
                .child(icon(Icon::Calendar, 14.0, p.text_tertiary))
                .child(text("Calendar").font(LABEL).color(p.text_secondary)),
        )
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(
                    ghost_button(
                        "calendar-import",
                        "Import .ics",
                        Some(Icon::Upload),
                        p.text_secondary,
                        p,
                    )
                    .on_press(|_s: &mut State, tx: &mut Tx| {
                        let opts = rune::FileDialogOptions {
                            title: "Import calendar".into(),
                            filters: vec![("iCalendar".into(), vec!["ics".into(), "ical".into()])],
                            ..Default::default()
                        };
                        tx.pick_files(opts, |s: &mut State, res, _| {
                            if let Ok(Some(handles)) = res {
                                s.import_calendar_handles(&handles);
                            }
                        });
                    }),
                )
                .child(
                    ghost_button(
                        "calendar-export",
                        "Export .ics",
                        Some(Icon::Download),
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| s.export_calendar_ics(tx)),
                )
                .child(
                    button("calendar-new-event", "New event", Some(Icon::Plus), true, p)
                        .on_press(|s: &mut State, tx: &mut Tx| s.open_new_event(tx)),
                ),
        );

    let mut heading_controls = row().w_full().center_y().gap(8.0);
    if s.calendar.view == CalendarView::Month {
        heading_controls = heading_controls
            .child(
                ghost_button("calendar-today", "Today", None, p.text_secondary, p)
                    .on_press(|s: &mut State| s.calendar_today()),
            )
            .child(
                icon_button(
                    "calendar-prev",
                    "Previous month",
                    Icon::ChevronLeft,
                    30.0,
                    16.0,
                    p.text_secondary,
                    p,
                )
                .on_press(|s: &mut State| s.calendar_step(-1)),
            )
            .child(
                text(s.calendar_month_title())
                    .key("calendar-month-title")
                    .font(TITLE_MD)
                    .color(p.text)
                    .min_w(164.0)
                    .align(Align::Center),
            )
            .child(
                icon_button(
                    "calendar-next",
                    "Next month",
                    Icon::ChevronRight,
                    30.0,
                    16.0,
                    p.text_secondary,
                    p,
                )
                .on_press(|s: &mut State| s.calendar_step(1)),
            );
    } else {
        heading_controls = heading_controls
            .child(
                ghost_button("calendar-today", "Today", None, p.text_secondary, p)
                    .on_press(|s: &mut State| s.calendar_today()),
            )
            .child(
                text("Next up")
                    .key("calendar-upcoming-title")
                    .font(TITLE_MD)
                    .color(p.text),
            );
    }
    heading_controls = heading_controls.child(el().grow(1.0)).child(
        row()
            .gap(4.0)
            .center_y()
            .child(
                filter_chip(
                    "calendar-view-month",
                    "Month",
                    s.calendar.view == CalendarView::Month,
                    p,
                )
                .on_press(|s: &mut State| s.calendar_set_view(CalendarView::Month)),
            )
            .child(
                filter_chip(
                    "calendar-view-upcoming",
                    "Upcoming",
                    s.calendar.view == CalendarView::Upcoming,
                    p,
                )
                .on_press(|s: &mut State| s.calendar_set_view(CalendarView::Upcoming)),
            ),
    );

    let heading = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(24.0)
        .child(
            col()
                .gap(4.0)
                .child(text("Calendar").font(PAGE_TITLE).color(p.text))
                .child(
                    text("Events, dated to-dos and alarms in one calm timeline.")
                        .font(BODY_MD)
                        .color(p.text_secondary),
                ),
        )
        .child(
            row()
                .gap(12.0)
                .center_y()
                .child(legend_dot("Events", p.accent, p))
                .child(legend_icon(
                    "Dated to-dos",
                    Icon::Checklist,
                    p.priority(Priority::Medium),
                    p,
                ))
                .child(legend_icon(
                    "Alarms",
                    Icon::Bell,
                    p.priority(Priority::High),
                    p,
                ))
                .child(legend_icon("Shared", Icon::Share, p.text_secondary, p)),
        );

    let content = if s.calendar.view == CalendarView::Month {
        month_view(s, today, now, p)
    } else {
        upcoming_view(s, today, now, p)
    };

    let page = col()
        .key("calendar-page")
        .w_full()
        .max_w(MONTH_W)
        .gap(14.0)
        .child(heading)
        .child(heading_controls)
        .child(content);

    col()
        .key("calendar-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(toolbar)
        .child(
            col()
                .key("calendar-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .w_full()
                        .items_center()
                        .px(36.0)
                        .pt(16.0)
                        .pb(28.0)
                        .child(page),
                ),
        )
}

fn legend_dot(label: &str, color: Color, p: &Palette) -> El {
    row()
        .gap(5.0)
        .center_y()
        .child(el().size(7.0, 7.0).radius(3.5).fill(color))
        .child(text(label).font(CAPTION).color(p.text_secondary))
}

fn legend_icon(label: &str, kind: Icon, color: Color, p: &Palette) -> El {
    row()
        .gap(5.0)
        .center_y()
        .child(icon(kind, 12.0, color))
        .child(text(label).font(CAPTION).color(p.text_secondary))
}

fn month_view(s: &State, today: NaiveDate, now: i64, p: &Palette) -> El {
    let grid = calendar::month_grid(s.calendar.year, s.calendar.month);
    let grid_start = grid.first().copied().unwrap_or_else(|| {
        NaiveDate::from_ymd_opt(s.calendar.year, s.calendar.month, 1).unwrap_or(today)
    });
    let grid_end = grid.last().copied().unwrap_or(grid_start) + chrono::Duration::days(1);
    let range_start = crate::model::local_midnight_ms(grid_start);
    let range_end = crate::model::local_midnight_ms(grid_end);
    let entries = collect_entries(s, range_start, range_end, now, p);

    let mut header = row().w_full().gap(6.0).child(el().w(0.0));
    for label in DAY_HEADERS {
        header = header.child(
            text(label)
                .font(SECTION)
                .color(p.text_tertiary)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .align(Align::Center)
                .py(2.0),
        );
    }

    let mut weeks = col().key("calendar-month-grid").w_full().gap(6.0);
    for (week_index, week) in grid.chunks(7).enumerate() {
        let mut week_row = row()
            .key(format!("calendar-week-{week_index}"))
            .w_full()
            .gap(6.0);
        for &date in week {
            week_row = week_row.child(day_cell(s, date, today, &entries, p));
        }
        weeks = weeks.child(week_row);
    }

    let mut col_body = col().w_full().gap(8.0).child(header).child(weeks);
    if entries.is_empty() {
        col_body = col_body.child(
            text("Nothing scheduled this month yet — a clear page for new plans.")
                .font(CAPTION)
                .color(p.text_tertiary)
                .pt(4.0),
        );
    }
    col_body
}

fn day_cell(s: &State, date: NaiveDate, today: NaiveDate, entries: &[Entry], p: &Palette) -> El {
    let in_month = date.month() == s.calendar.month && date.year() == s.calendar.year;
    let selected = date == s.calendar.selected_date;
    let is_today = date == today;
    let mut day_entries: Vec<&Entry> = if in_month {
        entries.iter().filter(|entry| entry.covers(date)).collect()
    } else {
        Vec::new()
    };
    day_entries.sort_by(|a, b| {
        let rank = |entry: &Entry| match entry.kind {
            EntryKind::Event(..) | EntryKind::Shared(_) => 0,
            EntryKind::Todo(_) => 1,
            EntryKind::Alarm(_) => 2,
        };
        rank(a)
            .cmp(&rank(b))
            .then(a.start_ms.cmp(&b.start_ms))
            .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    let visible_count = day_entries.len().min(3);
    let more = day_entries.len().saturating_sub(visible_count);
    let drop_hover = s.calendar.drop_date == Some(date) && s.calendar.dragging.is_some();

    let mut cell = col()
        .key(format!("calendar-day-{}", date.format("%Y-%m-%d")))
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(86.0)
        .gap(2.0)
        .padding(5.0)
        .radius(10.0)
        .fill(if drop_hover {
            p.accent_soft
        } else if selected {
            p.selected
        } else if in_month {
            p.panel
        } else {
            p.panel.alpha(0.55)
        })
        .border(
            if drop_hover { 1.5 } else { 1.0 },
            if drop_hover || is_today {
                p.accent
            } else if selected {
                p.accent.alpha(0.55)
            } else {
                p.border
            },
        );
    let day_num = date.day();
    let number_color = if is_today {
        p.on_accent
    } else if in_month {
        p.text
    } else {
        p.text_tertiary
    };
    cell = cell.child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(
                el().key(format!("calendar-day-open-{}", date.format("%Y-%m-%d")))
                    .role("button")
                    .label(format!("{} — show day", format_date_long(date)))
                    .focusable(true)
                    .focus_on_press()
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .size(22.0, 22.0)
                    .center()
                    .radius(11.0)
                    .fill(if is_today {
                        p.accent
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_fill(if is_today {
                        p.accent_hover
                    } else {
                        p.hover_fill_for()
                    })
                    .motion(motion::SNAPPY)
                    .on_press(move |s: &mut State| s.open_day_overlay(date))
                    .child(text(day_num.to_string()).font(LABEL).color(number_color)),
            )
            .child(
                icon_button(
                    format!("calendar-day-add-{}", date.format("%Y-%m-%d")),
                    format!("New event on {}", format_date_medium(date)),
                    Icon::Plus,
                    22.0,
                    12.0,
                    if in_month {
                        p.text_tertiary
                    } else {
                        p.text_tertiary.alpha(0.6)
                    },
                    p,
                )
                .on_press(move |s: &mut State, tx: &mut Tx| s.open_new_event_on(Some(date), tx)),
            ),
    );
    for entry in day_entries.iter().take(visible_count) {
        let label = if entry.all_day {
            entry.title.clone()
        } else {
            let time = Local
                .timestamp_millis_opt(entry.start_ms)
                .single()
                .map(|dt| format_time_hm(dt.hour() as u8, dt.minute() as u8))
                .unwrap_or_default();
            format!("{time} {}", entry.title)
        };
        let tint = tint_of(entry.tint, p);
        let chip = row()
            .key(format!(
                "calendar-chip-{}-{}",
                date.format("%Y-%m-%d"),
                entry_key(entry)
            ))
            .w_full()
            .h(17.0)
            .px(5.0)
            .gap(4.0)
            .center_y()
            .radius(5.0)
            .fill(tint.alpha(0.16))
            .child(el().size(5.0, 5.0).radius(2.5).fill(tint))
            .child(
                text(label)
                    .font(CAPTION)
                    .color(if in_month { p.text } else { p.text_secondary })
                    .truncate(),
            );
        let mut chip = clickable(chip, entry.kind.clone());
        if let Some(drag) = event_drag(&entry.kind) {
            if s.calendar.dragging == Some(drag) {
                chip = chip.opacity(0.55);
            }
            chip = calendar_drag_source(chip, &entry.kind);
        }
        cell = cell.child(chip);
    }
    if more > 0 {
        cell = cell.child(
            ghost_button(
                format!("calendar-day-more-{}", date.format("%Y-%m-%d")),
                format!("+{more} more"),
                None,
                p.text_secondary,
                p,
            )
            .h(17.0)
            .px(5.0)
            .on_press(move |s: &mut State| s.open_day_overlay(date)),
        );
    }
    calendar_drop_target(cell, date)
}

fn entry_key(entry: &Entry) -> String {
    match &entry.kind {
        EntryKind::Event(id, _) => format!("event-{id}-{}", entry.start_ms),
        EntryKind::Shared(event) => format!("shared-{}-{}", event.event_id, entry.start_ms),
        EntryKind::Todo(id) => format!("todo-{id}"),
        EntryKind::Alarm(id) => format!("alarm-{id}-{}", entry.start_ms),
    }
}

trait HoverFillExt {
    fn hover_fill_for(&self) -> Color;
}

impl HoverFillExt for Palette {
    fn hover_fill_for(&self) -> Color {
        self.panel_hover
    }
}

fn upcoming_view(s: &State, today: NaiveDate, now: i64, p: &Palette) -> El {
    let start = crate::model::local_midnight_ms(today);
    let mut end = crate::model::local_midnight_ms(today + chrono::Duration::days(UPCOMING_DAYS));
    for event in &s.store.events {
        if event.repeat == CalendarRepeat::None {
            end = end.max(event.end_ms.saturating_add(1));
        }
    }
    for event in &s.shared.workspace.with_me.events {
        if event.repeat_kind() == CalendarRepeat::None {
            end = end.max(event.end_ms.saturating_add(1));
        }
    }
    let entries = collect_entries(s, start, end, now, p);
    if entries.is_empty() {
        return col()
            .key("calendar-upcoming-empty")
            .w_full()
            .child(empty_state(
                Icon::Calendar,
                "Nothing coming up",
                "Add an event, give a to-do a due date, or set an alarm — anything with a date appears here.",
                p,
            ));
    }
    let total = entries.len();
    let mut list = col().key("calendar-upcoming").w_full().gap(16.0);
    let mut current_date: Option<NaiveDate> = None;
    let mut group = col().w_full().gap(6.0);
    for (shown, entry) in entries.iter().take(UPCOMING_LIMIT).enumerate() {
        let group_date = if entry.covers(today) && entry.start_date() < today {
            today
        } else {
            entry.start_date().max(today)
        };
        if current_date != Some(group_date) {
            if let Some(previous_date) = current_date {
                list = list.child(upcoming_drop_group(s, group, previous_date, p));
                group = col().w_full().gap(6.0);
            }
            current_date = Some(group_date);
            let label = if group_date == today {
                format!("Today · {}", format_date_long(group_date))
            } else if group_date == today + chrono::Duration::days(1) {
                format!("Tomorrow · {}", format_date_long(group_date))
            } else {
                format_date_long(group_date)
            };
            group = group.child(
                text(label)
                    .key(format!(
                        "calendar-upcoming-day-{}",
                        group_date.format("%Y-%m-%d")
                    ))
                    .font(SECTION)
                    .color(p.text_tertiary)
                    .pt(2.0),
            );
        }
        group = group.child(upcoming_row(s, entry, shown, p));
    }
    if let Some(last_date) = current_date {
        list = list.child(upcoming_drop_group(s, group, last_date, p));
    }
    if total > UPCOMING_LIMIT {
        list = list.child(
            text(format!(
                "Showing the next {UPCOMING_LIMIT} items — switch to Month for further ahead."
            ))
            .font(CAPTION)
            .color(p.text_tertiary),
        );
    }
    list
}

fn upcoming_drop_group(s: &State, group: El, date: NaiveDate, p: &Palette) -> El {
    let drop_hover = s.calendar.drop_date == Some(date) && s.calendar.dragging.is_some();
    let group = if drop_hover {
        group
            .radius(10.0)
            .fill(p.accent_soft)
            .border(1.0, p.accent)
            .padding(6.0)
    } else {
        group
    };
    calendar_drop_target(group, date)
}

fn upcoming_row(s: &State, entry: &Entry, index: usize, p: &Palette) -> El {
    let tint = tint_of(entry.tint, p);
    let (time_a, time_b) = entry.time_parts();
    let meta = entry.meta_text();
    let mut row_el = row()
        .key(format!("calendar-upcoming-item-{index}"))
        .w_full()
        .gap(12.0)
        .center_y()
        .px(12.0)
        .py(10.0)
        .radius(10.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(
            col()
                .w(64.0)
                .items_end()
                .gap(1.0)
                .child(text(time_a).font(LABEL).color(p.text))
                .child(
                    text(if time_b.is_empty() {
                        " ".into()
                    } else {
                        time_b
                    })
                    .font(CAPTION)
                    .color(p.text_tertiary),
                ),
        )
        .child(el().w(3.0).h(30.0).radius(1.5).fill(tint))
        .child(
            el().size(28.0, 28.0)
                .center()
                .radius(8.0)
                .fill(tint.alpha(0.16))
                .child(icon(entry.icon(), 14.0, tint)),
        )
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(entry.title.clone())
                        .font(BODY_STRONG)
                        .color(p.text)
                        .truncate(),
                )
                .child(
                    text(if meta.is_empty() {
                        entry.source_label().to_string()
                    } else {
                        format!("{} · {}", entry.source_label(), meta)
                    })
                    .font(CAPTION)
                    .color(p.text_tertiary)
                    .truncate(),
                ),
        );
    row_el = clickable(row_el, entry.kind.clone());
    if let Some(drag) = event_drag(&entry.kind) {
        if s.calendar.dragging == Some(drag) {
            row_el = row_el.opacity(0.55);
        }
        row_el = calendar_drag_source(row_el, &entry.kind);
    }
    row_el
}

fn field_label(label: &str, p: &Palette) -> El {
    text(label).font(SECTION).color(p.text_tertiary)
}

fn option_pill(key: &str, value: String, p: &Palette) -> El {
    row()
        .key(key)
        .role("button")
        .label(value.clone())
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(32.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(8.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .hover_fill(p.panel_hover)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .child(text(value).font(LABEL).color(p.text_secondary))
}

pub fn editor_overlay(s: &State, p: &Palette) -> El {
    let Some(ed) = s.calendar.editor.as_ref() else {
        return el();
    };
    let is_edit = ed.id.is_some();
    let heading = if is_edit { "Edit event" } else { "New event" };
    let title_input = text_input(&ed.title, BODY_MD)
        .key("event-title")
        .label("Event title")
        .placeholder("Add a title", p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .spellcheck(false)
        .single_line()
        .align_y(Align::Center)
        .w_full()
        .h(40.0)
        .px(11.0)
        .radius(9.0)
        .fill(p.panel)
        .border(1.0, p.border_strong)
        .focus_border(p.accent)
        .on_edit_opt(|s: &mut State| s.calendar.editor.as_mut().map(|ed| &mut ed.title))
        .on_input_change(|s: &mut State, _tx: &mut Tx| {
            if let Some(ed) = s.calendar.editor.as_mut() {
                ed.error = None;
            }
        })
        .on_submit(|s: &mut State, tx: &mut Tx| {
            if s.save_event_editor(tx) {
                tx.instant();
            }
        });

    let date_button = |key: &str, date: NaiveDate, target: EventDateField| -> El {
        row()
            .key(key)
            .role("button")
            .label(format!("{} — change date", format_date_medium(date)))
            .focusable(true)
            .focus_on_press()
            .press_on_return()
            .cursor(Cursor::Pointer)
            .h(36.0)
            .px(10.0)
            .gap(7.0)
            .center_y()
            .radius(8.0)
            .fill(p.panel)
            .border(1.0, p.border)
            .hover_fill(p.panel_hover)
            .press_fill(p.panel_press)
            .motion(motion::SNAPPY)
            .on_press(move |s: &mut State| s.event_edit_toggle_date_picker(target))
            .child(icon(Icon::Calendar, 14.0, p.text_secondary))
            .child(text(format_date_medium(date)).font(LABEL).color(p.text))
    };

    let start_time_valid = parse_time_hm(&ed.start_time.text).is_some();
    let end_time_valid = parse_time_hm(&ed.end_time.text).is_some();
    let start_time = text_input(&ed.start_time, LABEL)
        .key("event-start-time")
        .label("Start time")
        .placeholder("09:00", p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .spellcheck(false)
        .single_line()
        .max_len(5)
        .invalid(!start_time_valid)
        .align_y(Align::Center)
        .w(78.0)
        .h(36.0)
        .px(9.0)
        .radius(8.0)
        .fill(p.panel)
        .border(1.0, if start_time_valid { p.border } else { p.danger })
        .focus_border(p.accent)
        .on_edit_opt(|s: &mut State| s.calendar.editor.as_mut().map(|ed| &mut ed.start_time))
        .on_input_change(|s: &mut State, _tx: &mut Tx| s.sanitize_event_time_edit());

    let end_time = text_input(&ed.end_time, LABEL)
        .key("event-end-time")
        .label("End time")
        .placeholder("10:00", p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .spellcheck(false)
        .single_line()
        .max_len(5)
        .invalid(!end_time_valid)
        .align_y(Align::Center)
        .w(78.0)
        .h(36.0)
        .px(9.0)
        .radius(8.0)
        .fill(p.panel)
        .border(1.0, if end_time_valid { p.border } else { p.danger })
        .focus_border(p.accent)
        .on_edit_opt(|s: &mut State| s.calendar.editor.as_mut().map(|ed| &mut ed.end_time))
        .on_input_change(|s: &mut State, _tx: &mut Tx| s.sanitize_event_time_edit());

    let mut start_row = row().w_full().gap(8.0).center_y().child(date_button(
        "event-start-date",
        ed.start_date,
        EventDateField::Start,
    ));
    if !ed.all_day {
        start_row = start_row.child(start_time);
    }
    let mut end_row = row().w_full().gap(8.0).center_y().child(date_button(
        "event-end-date",
        ed.end_date,
        EventDateField::End,
    ));
    if !ed.all_day {
        end_row = end_row.child(end_time);
    }

    let all_day_option = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(
            col()
                .gap(1.0)
                .child(text("All day").font(LABEL).color(p.text))
                .child(
                    text("For birthdays, trips and full-day blocks.")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                ),
        )
        .child(
            toggle_switch("event-all-day", "All day", ed.all_day, p)
                .on_press(|s: &mut State| s.toggle_event_all_day()),
        );

    let repeat_pill = option_pill("event-repeat", ed.repeat.label().to_string(), p)
        .on_press(|s: &mut State| s.cycle_event_repeat());
    let reminder_pill = option_pill(
        "event-reminder",
        reminder_label(ed.reminder_offset_min, ed.all_day),
        p,
    )
    .on_press(|s: &mut State| s.cycle_event_reminder());

    let mut swatches = row().gap(7.0).center_y();
    for color in CalendarColor::ALL {
        let active = ed.color == color;
        let tint = color_of(color, p);
        swatches = swatches.child(
            el().key(format!("event-color-{}", color.label().to_lowercase()))
                .role("button")
                .label(format!("{} event color", color.label()))
                .focus_selected(active)
                .a11y_selected(active)
                .focusable(true)
                .focus_on_press()
                .press_on_return()
                .cursor(Cursor::Pointer)
                .size(24.0, 24.0)
                .center()
                .radius(12.0)
                .fill(tint)
                .border(
                    if active { 2.0 } else { 1.0 },
                    if active { p.text } else { Color::TRANSPARENT },
                )
                .hover_fill(tint)
                .motion(motion::SNAPPY)
                .on_press(move |s: &mut State| s.set_event_color(color))
                .child(if active {
                    icon(Icon::Check, 13.0, p.on_accent)
                } else {
                    el()
                }),
        );
    }

    let location_input = text_input(&ed.location, BODY_MD)
        .key("event-location")
        .label("Location")
        .placeholder("Add a location", p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .spellcheck(false)
        .single_line()
        .w_full()
        .h(36.0)
        .px(10.0)
        .radius(8.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .focus_border(p.accent)
        .on_edit_opt(|s: &mut State| s.calendar.editor.as_mut().map(|ed| &mut ed.location));

    let notes_input = text_input(&ed.notes, BODY_MD)
        .key("event-notes")
        .label("Event notes")
        .placeholder("Add notes, links or an agenda", p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .fill(p.panel)
        .border(1.0, p.border)
        .focus_border(p.accent)
        .px(10.0)
        .py(8.0)
        .min_h(68.0)
        .max_h(120.0)
        .w_full()
        .radius(8.0)
        .return_inserts_newline(true)
        .on_edit_opt(|s: &mut State| s.calendar.editor.as_mut().map(|ed| &mut ed.notes));

    let mut body = col()
        .key("event-editor-body")
        .w_full()
        .gap(12.0)
        .child(title_input)
        .child(all_day_option)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .gap(4.0)
                        .child(field_label("Starts", p))
                        .child(start_row),
                )
                .child(
                    col()
                        .grow(1.0)
                        .gap(4.0)
                        .child(field_label("Ends", p))
                        .child(end_row),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .gap(4.0)
                        .child(field_label("Repeats", p))
                        .child(repeat_pill),
                )
                .child(
                    col()
                        .grow(1.0)
                        .gap(4.0)
                        .child(field_label("Reminder", p))
                        .child(reminder_pill),
                ),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .child(field_label("Color", p))
                .child(swatches),
        )
        .child(location_input)
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Notes", p))
                .child(notes_input),
        );
    if let Some(error) = &ed.error {
        body = body.child(
            text(error.clone())
                .key("event-editor-error")
                .role("alert")
                .font(CAPTION)
                .color(p.danger)
                .wrap(),
        );
    }

    let mut actions = row().w_full().gap(8.0).center_y();
    if let Some(id) = ed.id {
        actions = actions
            .child(
                ghost_button("event-delete", "Delete", Some(Icon::Trash), p.danger, p).on_press(
                    |s: &mut State, tx: &mut Tx| {
                        s.delete_event_editor();
                        tx.instant();
                    },
                ),
            )
            .child(
                ghost_button(
                    "event-share",
                    "Share…",
                    Some(Icon::Share),
                    p.text_secondary,
                    p,
                )
                .on_press(move |s: &mut State, tx: &mut Tx| s.open_share_for_event(id, tx)),
            );
    }
    actions = actions
        .child(el().grow(1.0))
        .child(
            ghost_button("event-cancel", "Cancel", None, p.text_secondary, p)
                .on_press(|s: &mut State| s.close_event_editor()),
        )
        .child(
            button(
                "event-save",
                if is_edit { "Save event" } else { "Add event" },
                Some(Icon::Check),
                true,
                p,
            )
            .on_press(|s: &mut State, tx: &mut Tx| {
                if s.save_event_editor(tx) {
                    tx.instant();
                }
            }),
        );
    body = body.child(divider(p)).child(actions);

    let dialog = col()
        .key("event-editor")
        .role("dialog")
        .label(heading)
        .w(560.0)
        .max_h(680.0)
        .padding(22.0)
        .gap(14.0)
        .radius(18.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| s.close_event_editor())
        .on_escape(|s: &mut State, tx: &mut Tx| {
            if s.calendar.date_picker.is_some() {
                s.close_event_date_picker();
            } else {
                s.close_event_editor();
            }
            tx.instant();
        })
        .focus_return("calendar-new-event")
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    text(heading)
                        .key("event-editor-heading")
                        .role("heading")
                        .level(2)
                        .font(TITLE_LG)
                        .color(p.text),
                )
                .child(
                    icon_button(
                        "event-editor-close",
                        "Close event editor",
                        Icon::Close,
                        32.0,
                        17.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.close_event_editor()),
                ),
        )
        .child(
            col()
                .key("event-editor-scroll")
                .w_full()
                .max_h(560.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        );

    modal_backdrop("event-editor-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            if s.calendar.date_picker.is_some() {
                s.close_event_date_picker();
            } else {
                s.close_event_editor();
            }
            tx.instant();
        })
        .on_press(|s: &mut State| s.close_event_editor())
        .child(modal_card(dialog))
}

pub fn scope_prompt_overlay(s: &State, p: &Palette) -> El {
    let Some(prompt) = s.calendar.scope_prompt else {
        return el();
    };
    let (heading, description) = match prompt.action {
        EventScopeAction::Save => (
            "Edit repeating event",
            "This event repeats. Apply your changes to this occurrence only, or to every event in the series?".to_string(),
        ),
        EventScopeAction::Delete => (
            "Delete repeating event",
            "This event repeats. Delete this occurrence only, or every event in the series?".to_string(),
        ),
        EventScopeAction::Move => {
            let when = prompt
                .target_date
                .map(format_date_long)
                .unwrap_or_else(|| "the new date".to_string());
            (
                "Move repeating event",
                format!("Move this occurrence to {when}, or move every event in the series?"),
            )
        }
    };
    let all_primary = prompt.action != EventScopeAction::Delete;
    let occurrence_button = button(
        "event-scope-occurrence",
        "This occurrence",
        None,
        !all_primary,
        p,
    )
    .on_press(|s: &mut State, tx: &mut Tx| {
        s.confirm_event_scope(EventScope::Occurrence, tx);
        tx.instant();
    });
    let all_button = button("event-scope-all", "All events", None, all_primary, p).on_press(
        |s: &mut State, tx: &mut Tx| {
            s.confirm_event_scope(EventScope::All, tx);
            tx.instant();
        },
    );

    let dialog = col()
        .key("event-scope")
        .role("dialog")
        .label(heading)
        .w(460.0)
        .padding(22.0)
        .gap(12.0)
        .radius(18.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| s.cancel_event_scope())
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.cancel_event_scope();
            tx.instant();
        })
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    text(heading)
                        .key("event-scope-heading")
                        .role("heading")
                        .level(2)
                        .font(TITLE_MD)
                        .color(p.text),
                )
                .child(
                    icon_button(
                        "event-scope-close",
                        "Close repeat options",
                        Icon::Close,
                        30.0,
                        16.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.cancel_event_scope()),
                ),
        )
        .child(
            text(description)
                .key("event-scope-description")
                .font(BODY_MD)
                .color(p.text_secondary)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .pt(4.0)
                .child(
                    ghost_button("event-scope-cancel", "Cancel", None, p.text_secondary, p)
                        .on_press(|s: &mut State| s.cancel_event_scope()),
                )
                .child(el().grow(1.0))
                .child(occurrence_button)
                .child(all_button),
        );

    modal_backdrop("event-scope-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.cancel_event_scope();
            tx.instant();
        })
        .on_press(|s: &mut State| s.cancel_event_scope())
        .child(modal_card(dialog))
}

pub fn date_picker_overlay(s: &State, p: &Palette) -> El {
    let Some(picker) = s.calendar.date_picker.as_ref() else {
        return el();
    };
    let Some(ed) = s.calendar.editor.as_ref() else {
        return el();
    };
    let picker = CalendarDatePickerView {
        year: picker.year,
        month: picker.month,
        target: picker.target,
        start: ed.start_date,
        end: ed.end_date,
    };
    let title = format!("{} {}", crate::model::month_name(picker.month), picker.year);
    let selected = match picker.target {
        EventDateField::Start => picker.start,
        EventDateField::End => picker.end,
    };
    let today = today_local(s.now_ms());
    let grid = calendar::month_grid(picker.year, picker.month);
    let mut grid_col = col().key("event-date-grid").w_full().gap(2.0);
    let mut weekdays = row().w_full().gap(2.0);
    for label in DAY_HEADERS {
        weekdays = weekdays.child(
            text(label)
                .font(SECTION)
                .color(p.text_tertiary)
                .grow(1.0)
                .align(Align::Center)
                .py(3.0),
        );
    }
    grid_col = grid_col.child(weekdays);
    for (wi, week) in grid.chunks(7).enumerate() {
        let mut week_row = row().key(format!("event-date-week-{wi}")).w_full().gap(2.0);
        for &date in week {
            let in_month = date.month() == picker.month && date.year() == picker.year;
            let is_selected = date == selected;
            let is_today = date == today;
            week_row = week_row.child(
                el().key(format!("event-date-{}", date.format("%Y-%m-%d")))
                    .role("button")
                    .label(format_date_medium(date))
                    .focus_selected(is_selected)
                    .a11y_selected(is_selected)
                    .focusable(true)
                    .focus_on_press()
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .grow(1.0)
                    .h(34.0)
                    .center()
                    .radius(8.0)
                    .fill(if is_selected {
                        p.accent
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(
                        1.0,
                        if is_today {
                            p.accent
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                    .hover_fill(if is_selected {
                        p.accent_hover
                    } else {
                        p.subtle
                    })
                    .motion(motion::SNAPPY)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        s.event_date_picker_pick(date);
                        tx.instant();
                    })
                    .child(
                        text(date.day().to_string())
                            .font(LABEL)
                            .color(if is_selected {
                                p.on_accent
                            } else if in_month {
                                p.text
                            } else {
                                p.text_tertiary
                            }),
                    ),
            );
        }
        grid_col = grid_col.child(week_row);
    }

    let dialog = col()
        .key("event-date-picker")
        .role("dialog")
        .label(format!("Choose a date — {title}"))
        .w(340.0)
        .padding(16.0)
        .gap(10.0)
        .radius(16.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(18.0, 48.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| {
            s.close_event_date_picker()
        })
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_event_date_picker();
            tx.instant();
        })
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    icon_button(
                        "event-date-prev",
                        "Previous month",
                        Icon::ChevronLeft,
                        28.0,
                        15.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.event_date_picker_step(-1)),
                )
                .child(
                    text(title)
                        .key("event-date-month")
                        .font(LABEL)
                        .color(p.text),
                )
                .child(
                    icon_button(
                        "event-date-next",
                        "Next month",
                        Icon::ChevronRight,
                        28.0,
                        15.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.event_date_picker_step(1)),
                ),
        )
        .child(grid_col)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    ghost_button("event-date-today", "Today", None, p.accent, p).on_press(
                        |s: &mut State, tx: &mut Tx| {
                            s.event_date_picker_today();
                            tx.instant();
                        },
                    ),
                )
                .child(
                    ghost_button("event-date-close", "Close", None, p.text_secondary, p)
                        .on_press(|s: &mut State| s.close_event_date_picker()),
                ),
        );

    modal_backdrop("event-date-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_event_date_picker();
            tx.instant();
        })
        .on_press(|s: &mut State| s.close_event_date_picker())
        .child(modal_card(dialog))
}

struct CalendarDatePickerView {
    year: i32,
    month: u32,
    target: EventDateField,
    start: NaiveDate,
    end: NaiveDate,
}

pub fn day_overlay(s: &State, p: &Palette) -> El {
    let Some(date) = s.calendar.day_date else {
        return el();
    };
    let start = crate::model::local_midnight_ms(date);
    let end = crate::model::local_midnight_ms(date + chrono::Duration::days(1));
    let entries = collect_entries(s, start, end, s.now_ms(), p);
    let mut list = col().key("calendar-day-list").w_full().gap(6.0);
    if entries.is_empty() {
        list = list.child(
            col()
                .w_full()
                .center()
                .gap(6.0)
                .py(22.0)
                .child(icon(Icon::Calendar, 24.0, p.text_tertiary))
                .child(
                    text("Nothing scheduled")
                        .font(LABEL)
                        .color(p.text_secondary),
                )
                .child(
                    text("This day is open — add an event or leave it quiet.")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                ),
        );
    } else {
        for (index, entry) in entries.iter().enumerate() {
            list = list.child(upcoming_row(s, entry, index + 1000, p));
        }
    }
    let dialog = col()
        .key("calendar-day-overlay")
        .role("dialog")
        .label(format!("{} schedule", format_date_long(date)))
        .w(480.0)
        .max_h(560.0)
        .padding(22.0)
        .gap(14.0)
        .radius(18.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| s.close_day_overlay())
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_day_overlay();
            tx.instant();
        })
        .focus_return("calendar-new-event")
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    col()
                        .gap(2.0)
                        .child(
                            text(format_date_long(date))
                                .key("calendar-day-title")
                                .font(TITLE_MD)
                                .color(p.text),
                        )
                        .child(
                            text(format!(
                                "{} {}",
                                entries.len(),
                                if entries.len() == 1 { "item" } else { "items" }
                            ))
                            .font(CAPTION)
                            .color(p.text_tertiary),
                        ),
                )
                .child(
                    icon_button(
                        "calendar-day-close",
                        "Close day",
                        Icon::Close,
                        32.0,
                        17.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.close_day_overlay()),
                ),
        )
        .child(
            col()
                .w_full()
                .max_h(390.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    ghost_button(
                        "calendar-day-add",
                        "New event on this day",
                        Some(Icon::Plus),
                        p.accent,
                        p,
                    )
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        s.calendar.day_date = None;
                        s.open_new_event_on(Some(date), tx);
                        tx.instant();
                    }),
                )
                .child(
                    button("calendar-day-done", "Done", None, false, p)
                        .on_press(|s: &mut State| s.close_day_overlay()),
                ),
        );
    modal_backdrop("calendar-day-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_day_overlay();
            tx.instant();
        })
        .on_press(|s: &mut State| s.close_day_overlay())
        .child(modal_card(dialog))
}

pub fn shared_view_overlay(s: &State, p: &Palette) -> El {
    let Some(event) = s.calendar.shared_view.as_ref() else {
        return el();
    };
    let owner = event.owner_label();
    let owner_color = user_color(event.owner_user_id, p);
    let tint = color_of(event.color_kind(), p);
    let title = if event.title.trim().is_empty() {
        "Untitled event".to_string()
    } else {
        event.title.trim().to_string()
    };
    let start_date = local_date_of(event.start_ms);
    let end_date = local_date_of(event.end_ms.saturating_sub(1).max(event.start_ms));
    let when = if event.all_day {
        if end_date > start_date {
            format!(
                "{} – {} · All day",
                format_date_medium(start_date),
                format_date_medium(end_date)
            )
        } else {
            format!("{} · All day", format_date_medium(start_date))
        }
    } else {
        let start_time = Local
            .timestamp_millis_opt(event.start_ms)
            .single()
            .map(|dt| format_time_hm(dt.hour() as u8, dt.minute() as u8))
            .unwrap_or_default();
        let end_time = Local
            .timestamp_millis_opt(event.end_ms.saturating_sub(1).max(event.start_ms))
            .single()
            .map(|dt| format_time_hm(dt.hour() as u8, dt.minute() as u8))
            .unwrap_or_default();
        if end_date == start_date {
            format!(
                "{}, {} – {}",
                format_date_medium(start_date),
                start_time,
                end_time
            )
        } else {
            format!(
                "{} {} – {} {}",
                format_date_medium(start_date),
                start_time,
                format_date_medium(end_date),
                end_time
            )
        }
    };
    let repeat = event.repeat_kind();
    let mut details = col()
        .key("shared-event-details")
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    el().size(32.0, 32.0)
                        .center()
                        .radius(16.0)
                        .fill(owner_color)
                        .child(
                            text(
                                owner
                                    .chars()
                                    .next()
                                    .unwrap_or('?')
                                    .to_uppercase()
                                    .to_string(),
                            )
                            .font(LABEL)
                            .color(Color::WHITE),
                        ),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            text(format!("Shared by {owner}"))
                                .font(LABEL)
                                .color(p.text)
                                .truncate(),
                        )
                        .child(
                            text("View only on your calendar")
                                .font(CAPTION)
                                .color(p.text_tertiary),
                        ),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(el().size(8.0, 8.0).radius(4.0).fill(tint))
                .child(text(when).font(BODY_MD).color(p.text_secondary)),
        );
    if !event.location.trim().is_empty() {
        details = details.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(icon(Icon::File, 14.0, p.text_tertiary))
                .child(
                    text(event.location.clone())
                        .font(BODY_MD)
                        .color(p.text_secondary),
                ),
        );
    }
    if repeat != CalendarRepeat::None {
        details = details.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(icon(Icon::Sync, 14.0, p.text_tertiary))
                .child(text(repeat.label()).font(BODY_MD).color(p.text_secondary)),
        );
    }
    if !event.notes.trim().is_empty() {
        details = details.child(
            col()
                .w_full()
                .gap(4.0)
                .child(field_label("Notes", p))
                .child(
                    text(event.notes.clone())
                        .font(BODY_MD)
                        .color(p.text_secondary)
                        .wrap(),
                ),
        );
    }
    let dialog = col()
        .key("shared-event-view")
        .role("dialog")
        .label(format!("{title} — shared event"))
        .w(430.0)
        .padding(22.0)
        .gap(14.0)
        .radius(18.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| {
            s.close_shared_event_view()
        })
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_shared_event_view();
            tx.instant();
        })
        .focus_return("nav-calendar")
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(9.0)
                        .center_y()
                        .child(
                            el().size(32.0, 32.0)
                                .center()
                                .radius(9.0)
                                .fill(tint.alpha(0.16))
                                .child(icon(Icon::Share, 16.0, tint)),
                        )
                        .child(
                            text(title)
                                .key("shared-event-title")
                                .font(TITLE_MD)
                                .color(p.text)
                                .truncate(),
                        ),
                )
                .child(
                    icon_button(
                        "shared-event-close-x",
                        "Close shared event",
                        Icon::Close,
                        32.0,
                        17.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.close_shared_event_view()),
                ),
        )
        .child(details)
        .child(
            row().w_full().justify_end().child(
                button("shared-event-close", "Close", None, false, p)
                    .on_press(|s: &mut State| s.close_shared_event_view()),
            ),
        );
    modal_backdrop("shared-event-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_shared_event_view();
            tx.instant();
        })
        .on_press(|s: &mut State| s.close_shared_event_view())
        .child(modal_card(dialog))
}
