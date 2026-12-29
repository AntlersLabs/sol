//! Calendar occurrence math, reminders and iCalendar (ICS) import/export.

use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde_json::Value;

use crate::alarm;
use crate::model::{
    Alarm, CalendarColor, CalendarEvent, CalendarRepeat, Store, local_date_of, local_datetime_ms,
    local_midnight_ms,
};

pub const REMINDER_OPTIONS: [Option<i32>; 8] = [
    None,
    Some(0),
    Some(5),
    Some(10),
    Some(15),
    Some(30),
    Some(60),
    Some(1440),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub start_ms: i64,
    pub end_ms: i64,
    pub all_day: bool,
    /// Original anchor start instant (used for reminder dedupe; equals start_ms for first event).
    pub series_start_ms: i64,
}

impl Occurrence {
    pub fn start_date(&self) -> NaiveDate {
        local_date_of(self.start_ms)
    }

    /// Exclusive end date for day-grid overlap (at least the start date).
    pub fn end_date_exclusive(&self) -> NaiveDate {
        if self.all_day {
            let end = local_date_of(self.end_ms.max(self.start_ms + 1));
            if end <= self.start_date() {
                self.start_date() + Duration::days(1)
            } else {
                end
            }
        } else {
            let end = local_date_of(self.end_ms.saturating_sub(1).max(self.start_ms));
            if end < self.start_date() {
                self.start_date() + Duration::days(1)
            } else {
                end + Duration::days(1)
            }
        }
    }

    pub fn covers_date(&self, date: NaiveDate) -> bool {
        date >= self.start_date() && date < self.end_date_exclusive()
    }
}

fn add_months_clamped(date: NaiveDate, months: i64) -> NaiveDate {
    let total = date.year() as i64 * 12 + (date.month0() as i64) + months;
    let year = total.div_euclid(12) as i32;
    let month = (total.rem_euclid(12) + 1) as u32;
    let day = date.day().min(days_in_month(year, month));
    NaiveDate::from_ymd_opt(year, month, day).unwrap_or(date)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .unwrap_or_else(|| NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_default());
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(next);
    (next - first).num_days().max(1) as u32
}

fn months_between(from: NaiveDate, to: NaiveDate) -> i64 {
    (to.year() as i64 - from.year() as i64) * 12 + (to.month0() as i64 - from.month0() as i64)
}

/// Expands one event (or a shared event's fields) into occurrences overlapping the range.
pub fn occurrences_for(
    start_ms: i64,
    end_ms: i64,
    all_day: bool,
    repeat: CalendarRepeat,
    range_start_ms: i64,
    range_end_ms: i64,
) -> Vec<Occurrence> {
    if range_end_ms <= range_start_ms {
        return Vec::new();
    }
    let end_ms = end_ms.max(start_ms + 1);
    let anchor_date = local_date_of(start_ms);
    let range_start_date = local_date_of(range_start_ms);
    let range_end_date = local_date_of(range_end_ms);
    let duration_ms = end_ms.saturating_sub(start_ms).max(1);
    let all_day_days = if all_day {
        (local_date_of(end_ms) - anchor_date).num_days().max(1)
    } else {
        0
    };
    let anchor_local = Local
        .timestamp_millis_opt(start_ms)
        .single()
        .map(|dt| dt.naive_local());
    let search_start =
        range_start_date - Duration::days(all_day_days.max((duration_ms / 86_400_000) + 2));

    let make_occ = |date: NaiveDate| -> Option<Occurrence> {
        let (occ_start, occ_end) = if all_day {
            let s = local_midnight_ms(date);
            (s, local_midnight_ms(date + Duration::days(all_day_days)))
        } else {
            let time = anchor_local?.time();
            let naive = date.and_time(time);
            let s = alarm::resolve_local(&Local, naive)?;
            (s, s.saturating_add(duration_ms))
        };
        Some(Occurrence {
            start_ms: occ_start,
            end_ms: occ_end,
            all_day,
            series_start_ms: start_ms,
        })
    };

    let mut out = Vec::new();
    if repeat == CalendarRepeat::None {
        if let Some(occ) = make_occ(anchor_date)
            && occ.start_ms < range_end_ms
            && occ.end_ms > range_start_ms
        {
            out.push(occ);
        }
        return out;
    }

    let mut n: i64 = 0;
    let mut guard = 0;
    loop {
        guard += 1;
        if guard > 20_000 {
            break;
        }
        let date = match repeat {
            CalendarRepeat::None => unreachable!(),
            CalendarRepeat::Daily => anchor_date + Duration::days(n),
            CalendarRepeat::Weekly => anchor_date + Duration::days(n * 7),
            CalendarRepeat::Monthly => add_months_clamped(anchor_date, n),
            CalendarRepeat::Yearly => add_months_clamped(anchor_date, n * 12),
        };
        if date > range_end_date + Duration::days(all_day_days + 2) {
            break;
        }
        if let Some(occ) = make_occ(date) {
            if occ.start_ms >= range_end_ms {
                break;
            }
            if occ.end_ms > range_start_ms {
                out.push(occ);
            }
        }
        n += 1;
        // Skip directly close to the requested range for long-running series.
        if n == 1 && date < search_start {
            n = match repeat {
                CalendarRepeat::Daily => (search_start - anchor_date).num_days().max(0),
                CalendarRepeat::Weekly => {
                    ((search_start - anchor_date).num_days().max(0) / 7).max(0)
                }
                CalendarRepeat::Monthly => (months_between(anchor_date, search_start) - 1).max(0),
                CalendarRepeat::Yearly => {
                    ((months_between(anchor_date, search_start) - 1) / 12).max(0)
                }
                CalendarRepeat::None => 0,
            };
        }
    }
    out
}

pub fn event_occurrences(
    event: &CalendarEvent,
    range_start_ms: i64,
    range_end_ms: i64,
) -> Vec<Occurrence> {
    occurrences_for(
        event.start_ms,
        event.end_ms,
        event.all_day,
        event.repeat,
        range_start_ms,
        range_end_ms,
    )
    .into_iter()
    .filter(|occ| !event.excluded_ms.contains(&occ.start_ms))
    .collect()
}

/// Returns the occurrence of `event` starting exactly at `occurrence_ms`, if present.
pub fn event_occurrence_at(event: &CalendarEvent, occurrence_ms: i64) -> Option<Occurrence> {
    event_occurrences(
        event,
        occurrence_ms.saturating_sub(1),
        occurrence_ms.saturating_add(1),
    )
    .into_iter()
    .find(|occ| occ.start_ms == occurrence_ms)
}

/// All scheduled occurrences of an enabled alarm in the range.
pub fn alarm_occurrences(
    alarm: &Alarm,
    range_start_ms: i64,
    range_end_ms: i64,
    now_ms: i64,
) -> Vec<Occurrence> {
    if !alarm.enabled || range_end_ms <= range_start_ms {
        return Vec::new();
    }
    let tz = Local;
    let at_ms = |naive: NaiveDateTime| alarm::resolve_local(&tz, naive);
    let point = |ms: i64| Occurrence {
        start_ms: ms,
        end_ms: ms.saturating_add(1),
        all_day: false,
        series_start_ms: ms,
    };
    if alarm.monthly_day.is_none() && alarm.repeat.once() {
        if let Some(date) = alarm.once_date {
            let Some(naive) = date.and_hms_opt(alarm.hour as u32, alarm.minute as u32, 0) else {
                return Vec::new();
            };
            let Some(ms) = at_ms(naive) else {
                return Vec::new();
            };
            return if ms >= range_start_ms && ms < range_end_ms {
                vec![point(ms)]
            } else {
                Vec::new()
            };
        }
        // Legacy one-shot without a pinned date: its only occurrence is the next one after now.
        let Some(now_naive) = tz
            .timestamp_millis_opt(now_ms)
            .single()
            .map(|dt| dt.naive_local())
        else {
            return Vec::new();
        };
        let Some(today_candidate) =
            now_naive
                .date()
                .and_hms_opt(alarm.hour as u32, alarm.minute as u32, 0)
        else {
            return Vec::new();
        };
        let candidate = if today_candidate > now_naive {
            today_candidate
        } else {
            let Some(tomorrow) = (now_naive.date() + Duration::days(1)).and_hms_opt(
                alarm.hour as u32,
                alarm.minute as u32,
                0,
            ) else {
                return Vec::new();
            };
            tomorrow
        };
        let Some(ms) = at_ms(candidate) else {
            return Vec::new();
        };
        return if ms >= range_start_ms && ms < range_end_ms {
            vec![point(ms)]
        } else {
            Vec::new()
        };
    }

    let mut after = match tz
        .timestamp_millis_opt(range_start_ms.saturating_sub(1))
        .single()
    {
        Some(dt) => dt.naive_local(),
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for _ in 0..1000 {
        let next = if let Some(day) = alarm.monthly_day {
            alarm::next_monthly_occurrence(alarm.hour, alarm.minute, day, alarm.once_date, after)
        } else {
            alarm::next_occurrence_dated(
                alarm.hour,
                alarm.minute,
                alarm.repeat,
                alarm.once_date,
                after,
            )
        };
        let Some(next) = next else {
            break;
        };
        let Some(ms) = at_ms(next) else {
            break;
        };
        if ms >= range_end_ms {
            break;
        }
        if ms >= range_start_ms {
            out.push(point(ms));
        }
        after = next;
    }
    out
}

/// Reminder anchor for the occurrence (all-day reminders use 09:00 local as their anchor).
pub fn reminder_at_ms(occ: &Occurrence, offset_min: i32) -> i64 {
    let base = if occ.all_day {
        let date = local_date_of(occ.start_ms);
        local_datetime_ms(date, 9, 0)
    } else {
        occ.start_ms
    };
    base.saturating_sub((offset_min as i64).saturating_mul(60_000))
}

/// Events whose reminder should fire now (not yet marked for that occurrence).
pub fn due_reminders(events: &[CalendarEvent], now_ms: i64) -> Vec<(u64, Occurrence)> {
    let today = local_date_of(now_ms);
    let range_start = local_midnight_ms(today - Duration::days(2));
    let range_end = local_midnight_ms(today + Duration::days(9));
    let mut out = Vec::new();
    for event in events {
        let Some(offset) = event.reminder_offset_min else {
            continue;
        };
        for occ in event_occurrences(event, range_start, range_end) {
            if event.reminded_for_ms == Some(occ.start_ms) {
                continue;
            }
            let remind_at = reminder_at_ms(&occ, offset);
            if now_ms >= remind_at && now_ms <= occ.start_ms.saturating_add(60_000) {
                out.push((event.id, occ));
                break;
            }
        }
    }
    out
}

pub fn reminder_label(offset: Option<i32>, all_day: bool) -> String {
    match offset {
        None => "No reminder".into(),
        Some(0) if all_day => "At 09:00 on the day".into(),
        Some(0) => "At start time".into(),
        Some(minutes) if all_day => {
            if minutes >= 1440 {
                let days = minutes / 1440;
                format!(
                    "{days} {} before, 09:00",
                    if days == 1 { "day" } else { "days" }
                )
            } else if minutes >= 60 {
                format!("{}h before, 09:00", minutes / 60)
            } else {
                format!("{minutes} min before, 09:00")
            }
        }
        Some(minutes) if minutes >= 1440 => {
            let days = minutes / 1440;
            format!("{days} {} before", if days == 1 { "day" } else { "days" })
        }
        Some(minutes) if minutes >= 60 && minutes % 60 == 0 => {
            format!(
                "{} {} before",
                minutes / 60,
                if minutes == 60 { "hour" } else { "hours" }
            )
        }
        Some(minutes) => format!("{minutes} min before"),
    }
}

pub fn month_grid(year: i32, month: u32) -> Vec<NaiveDate> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or_default());
    let offset = first.weekday().num_days_from_monday() as i64;
    let grid_start = first - Duration::days(offset);
    let days = days_in_month(year, month) as i64;
    let total_cells = ((offset + days + 6) / 7) * 7;
    (0..total_cells.max(35))
        .map(|i| grid_start + Duration::days(i))
        .collect()
}

pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year as i64 * 12 + (month as i64 - 1) + delta as i64;
    let y = total.div_euclid(12) as i32;
    let m = (total.rem_euclid(12) + 1) as u32;
    (y, m)
}

// ----- iCalendar (ICS) ---------------------------------------------------------------------

fn ics_escape(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            other => out.push(other),
        }
    }
    out
}

fn ics_unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn fold_ics_line(line: &str) -> String {
    if line.len() <= 75 {
        return line.to_string();
    }
    let mut out = String::new();
    let mut count = 0;
    for ch in line.chars() {
        let len = ch.len_utf8();
        if count + len > 73 {
            out.push_str("\r\n ");
            count = 0;
        }
        out.push(ch);
        count += len;
    }
    out
}

fn format_utc(ms: i64) -> String {
    let dt = Utc.timestamp_millis_opt(ms).single();
    match dt {
        Some(dt) => dt.format("%Y%m%dT%H%M%SZ").to_string(),
        None => "19700101T000000Z".into(),
    }
}

fn format_date(date: NaiveDate) -> String {
    date.format("%Y%m%d").to_string()
}

fn repeat_rrule(repeat: CalendarRepeat) -> Option<&'static str> {
    match repeat {
        CalendarRepeat::None => None,
        CalendarRepeat::Daily => Some("FREQ=DAILY"),
        CalendarRepeat::Weekly => Some("FREQ=WEEKLY"),
        CalendarRepeat::Monthly => Some("FREQ=MONTHLY"),
        CalendarRepeat::Yearly => Some("FREQ=YEARLY"),
    }
}

pub fn export_ics(events: &[CalendarEvent], stamp_ms: i64) -> String {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//Sol//Calendar//EN".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "METHOD:PUBLISH".to_string(),
        "X-WR-CALNAME:Sol".to_string(),
    ];
    for event in events {
        lines.push("BEGIN:VEVENT".into());
        lines.push(format!("UID:sol-event-{}@sol", event.id));
        lines.push(format!(
            "DTSTAMP:{}",
            format_utc(event.updated_ms.max(stamp_ms))
        ));
        if event.all_day {
            let start_date = local_date_of(event.start_ms);
            let end_date = local_date_of(event.end_ms.max(event.start_ms + 1));
            let end_date = if end_date <= start_date {
                start_date + Duration::days(1)
            } else {
                end_date
            };
            lines.push(format!("DTSTART;VALUE=DATE:{}", format_date(start_date)));
            lines.push(format!("DTEND;VALUE=DATE:{}", format_date(end_date)));
        } else {
            lines.push(format!("DTSTART:{}", format_utc(event.start_ms)));
            lines.push(format!(
                "DTEND:{}",
                format_utc(event.end_ms.max(event.start_ms + 1))
            ));
        }
        if let Some(rule) = repeat_rrule(event.repeat) {
            lines.push(format!("RRULE:{rule}"));
        }
        lines.push(format!("SUMMARY:{}", ics_escape(event.title.trim())));
        lines.push(format!("CATEGORIES:{}", event.color.label()));
        if !event.location.trim().is_empty() {
            lines.push(format!("LOCATION:{}", ics_escape(event.location.trim())));
        }
        if !event.notes.trim().is_empty() {
            lines.push(format!("DESCRIPTION:{}", ics_escape(event.notes.trim())));
        }
        if let Some(offset) = event.reminder_offset_min {
            lines.push("BEGIN:VALARM".into());
            lines.push("ACTION:DISPLAY".into());
            lines.push(format!("TRIGGER:-PT{}M", offset.max(0)));
            lines.push(format!("DESCRIPTION:{}", ics_escape(event.title.trim())));
            lines.push("END:VALARM".into());
        }
        lines.push("END:VEVENT".into());
    }
    lines.push("END:VCALENDAR".into());
    lines
        .into_iter()
        .map(|line| fold_ics_line(&line))
        .collect::<Vec<_>>()
        .join("\r\n")
        + "\r\n"
}

fn parse_ics_date(value: &str, params: &str, all_day: &mut bool) -> Option<i64> {
    let value = value.trim();
    if params.to_ascii_uppercase().contains("VALUE=DATE") || value.len() == 8 {
        let date = NaiveDate::parse_from_str(value, "%Y%m%d").ok()?;
        *all_day = true;
        return Some(local_midnight_ms(date));
    }
    if let Some(stripped) = value.strip_suffix('Z') {
        let naive = NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M%S").ok()?;
        let dt = Utc.from_utc_datetime(&naive);
        return Some(dt.timestamp_millis());
    }
    let naive = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok()?;
    alarm::resolve_local(&Local, naive)
}

fn parse_ics_event(block: &[(String, String, String)], now_ms: i64) -> Option<CalendarEvent> {
    let mut title = String::new();
    let mut notes = String::new();
    let mut location = String::new();
    let mut start_ms = None;
    let mut end_ms = None;
    let mut all_day = false;
    let mut repeat = CalendarRepeat::None;
    let mut reminder = None;
    let mut color = CalendarColor::Blue;
    let mut in_alarm = false;
    let mut alarm_trigger: Option<i32> = None;
    for (name, params, value) in block {
        let name = name.to_ascii_uppercase();
        if name == "BEGIN" && value.eq_ignore_ascii_case("VALARM") {
            in_alarm = true;
            continue;
        }
        if name == "END" && value.eq_ignore_ascii_case("VALARM") {
            in_alarm = false;
            if let Some(offset) = alarm_trigger.take() {
                reminder = Some(offset);
            }
            continue;
        }
        if in_alarm {
            if name == "TRIGGER"
                && let Some(minutes) = parse_trigger_minutes(value)
            {
                alarm_trigger = Some(minutes);
            }
            continue;
        }
        match name.as_str() {
            "SUMMARY" => title = ics_unescape(value).trim().to_string(),
            "DESCRIPTION" => notes = ics_unescape(value).trim().to_string(),
            "LOCATION" => location = ics_unescape(value).trim().to_string(),
            "DTSTART" => {
                let mut is_date = false;
                start_ms = parse_ics_date(value, params, &mut is_date);
                if is_date {
                    all_day = true;
                }
            }
            "DTEND" => {
                let mut is_date = false;
                end_ms = parse_ics_date(value, params, &mut is_date);
                if is_date {
                    all_day = true;
                }
            }
            "RRULE" => {
                for part in value.split(';') {
                    if let Some(freq) = part.strip_prefix("FREQ=") {
                        repeat = match freq.to_ascii_uppercase().as_str() {
                            "DAILY" => CalendarRepeat::Daily,
                            "WEEKLY" => CalendarRepeat::Weekly,
                            "MONTHLY" => CalendarRepeat::Monthly,
                            "YEARLY" => CalendarRepeat::Yearly,
                            _ => CalendarRepeat::None,
                        };
                    }
                }
            }
            "CATEGORIES" | "COLOR" => {
                let lower = ics_unescape(value).to_ascii_lowercase();
                if lower.contains("green") {
                    color = CalendarColor::Green;
                } else if lower.contains("amber")
                    || lower.contains("yellow")
                    || lower.contains("orange")
                {
                    color = CalendarColor::Amber;
                } else if lower.contains("rose") || lower.contains("red") || lower.contains("pink")
                {
                    color = CalendarColor::Rose;
                } else if lower.contains("violet") || lower.contains("purple") {
                    color = CalendarColor::Violet;
                }
            }
            _ => {}
        }
    }
    let start_ms = start_ms?;
    if title.trim().is_empty() {
        title = "Imported event".into();
    }
    let end_ms = end_ms.unwrap_or_else(|| {
        if all_day {
            start_ms + 24 * 60 * 60 * 1000
        } else {
            start_ms + 60 * 60 * 1000
        }
    });
    let (start_ms, end_ms) = if end_ms <= start_ms {
        (start_ms, start_ms + 60 * 60 * 1000)
    } else {
        (start_ms, end_ms)
    };
    Some(CalendarEvent {
        id: 0,
        title: title.chars().take(300).collect(),
        notes: notes.chars().take(20_000).collect(),
        location: location.chars().take(500).collect(),
        start_ms,
        end_ms,
        all_day,
        repeat,
        reminder_offset_min: reminder.map(|value| value.clamp(0, 10_080)),
        color,
        created_ms: now_ms,
        updated_ms: now_ms,
        reminded_for_ms: None,
        excluded_ms: Vec::new(),
    })
}

fn parse_trigger_minutes(value: &str) -> Option<i32> {
    let value = value.trim().to_ascii_uppercase();
    let negative = value.starts_with('-');
    if !negative {
        // Positive TRIGGER means after start; we only schedule before/at start.
        return None;
    }
    let body = value.trim_start_matches(['-', '+']);
    // Supports -PT10M, -PT1H, -P1D and combined durations.
    let mut total = 0i32;
    let mut digits = String::new();
    for ch in body.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            continue;
        }
        if digits.is_empty() {
            if matches!(ch, 'P' | 'T') {
                continue;
            }
            return None;
        }
        let n: i32 = digits.parse().ok()?;
        digits.clear();
        match ch {
            'D' => total += n * 1440,
            'H' => total += n * 60,
            'M' => total += n,
            'S' => {}
            _ => return None,
        }
    }
    Some(total.clamp(0, 10_080))
}

/// Imports events from an ICS file into the store. Returns how many events were added.
pub fn import_ics(store: &mut Store, text: &str, now_ms: i64) -> Result<usize, String> {
    let text = text.trim_start_matches('\u{feff}');
    let mut logical: Vec<String> = Vec::new();
    for raw in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        if (raw.starts_with(' ') || raw.starts_with('\t')) && !logical.is_empty() {
            if let Some(last) = logical.last_mut() {
                last.push_str(&raw[1..]);
            }
        } else {
            logical.push(raw.to_string());
        }
    }
    let mut stack: Vec<Vec<(String, String, String)>> = Vec::new();
    let mut parsed: Vec<CalendarEvent> = Vec::new();
    let mut in_event = false;
    for line in logical {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let Some((left, value)) = line.split_once(':') else {
            continue;
        };
        let mut parts = left.split(';');
        let name = parts.next().unwrap_or("").trim().to_string();
        let params = parts.collect::<Vec<_>>().join(";");
        let value = value.to_string();
        let upper = name.to_ascii_uppercase();
        if upper == "BEGIN" && value.eq_ignore_ascii_case("VEVENT") {
            in_event = true;
            stack.push(Vec::new());
            continue;
        }
        if upper == "END" && value.eq_ignore_ascii_case("VEVENT") {
            if let Some(block) = stack.pop()
                && let Some(event) = parse_ics_event(&block, now_ms)
            {
                parsed.push(event);
            }
            in_event = stack.last().is_some() && in_event;
            if stack.is_empty() {
                in_event = false;
            }
            continue;
        }
        if in_event && let Some(block) = stack.last_mut() {
            block.push((name, params, value));
        }
    }
    // If END:VEVENT was missing, still salvage blocks with DTSTART.
    for block in stack {
        if let Some(event) = parse_ics_event(&block, now_ms) {
            parsed.push(event);
        }
    }
    if parsed.is_empty() {
        return Err("No calendar events were found in that file.".into());
    }
    let count = parsed.len();
    for mut event in parsed {
        let id = store.alloc_id();
        event.id = id;
        store.events.push(event);
    }
    Ok(count)
}

/// Small helper to read one property from a serialized event (shared workspace tests/views).
pub fn event_preview_text(value: &Value) -> String {
    value
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Untitled event")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Repeat;

    fn local_ms(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        local_datetime_ms(
            NaiveDate::from_ymd_opt(y, m, d).unwrap(),
            h as u8,
            min as u8,
        )
    }

    fn event(start: i64, end: i64, repeat: CalendarRepeat, all_day: bool) -> CalendarEvent {
        CalendarEvent {
            id: 1,
            title: "Planning".into(),
            notes: String::new(),
            location: String::new(),
            start_ms: start,
            end_ms: end,
            all_day,
            repeat,
            reminder_offset_min: None,
            color: CalendarColor::Blue,
            created_ms: 0,
            updated_ms: 0,
            reminded_for_ms: None,
            excluded_ms: Vec::new(),
        }
    }

    #[test]
    fn month_grid_starts_on_monday_and_covers_the_month() {
        let days = month_grid(2026, 12);
        assert_eq!(days.len() % 7, 0);
        assert_eq!(days[0].weekday(), chrono::Weekday::Mon);
        assert!(days.contains(&NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()));
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
    }

    #[test]
    fn repeating_events_expand_and_respect_range() {
        let start = local_ms(2026, 12, 28, 10, 0);
        let end = start + 3_600_000;
        let ev = event(start, end, CalendarRepeat::Daily, false);
        let range_start = local_midnight_ms(NaiveDate::from_ymd_opt(2026, 12, 30).unwrap());
        let range_end = local_midnight_ms(NaiveDate::from_ymd_opt(2027, 1, 2).unwrap());
        let occ = event_occurrences(&ev, range_start, range_end);
        let dates: Vec<NaiveDate> = occ.iter().map(Occurrence::start_date).collect();
        assert_eq!(
            dates,
            vec![
                NaiveDate::from_ymd_opt(2026, 12, 30).unwrap(),
                NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
                NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
            ]
        );
        assert!(occ.iter().all(|o| o.series_start_ms == start));
        // A weekly repeat lands on the same weekday each week.
        let weekly = event(start, end, CalendarRepeat::Weekly, false);
        let occ = event_occurrences(
            &weekly,
            local_midnight_ms(NaiveDate::from_ymd_opt(2026, 12, 28).unwrap()),
            local_midnight_ms(NaiveDate::from_ymd_opt(2027, 1, 25).unwrap()),
        );
        assert_eq!(occ.len(), 4);
        assert!(
            occ.iter()
                .all(|o| o.start_date().weekday() == chrono::Weekday::Mon)
        );
    }

    #[test]
    fn multi_day_all_day_occurrence_covers_each_day() {
        let start_date = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let start = local_midnight_ms(start_date);
        let end = local_midnight_ms(start_date + Duration::days(3));
        let ev = event(start, end, CalendarRepeat::None, true);
        let occ = event_occurrences(
            &ev,
            local_midnight_ms(start_date - Duration::days(2)),
            local_midnight_ms(start_date + Duration::days(10)),
        );
        assert_eq!(occ.len(), 1);
        for offset in 0..3 {
            assert!(occ[0].covers_date(start_date + Duration::days(offset)));
        }
        assert!(!occ[0].covers_date(start_date + Duration::days(3)));
    }

    #[test]
    fn monthly_repeat_clamps_short_months() {
        let start = local_ms(2026, 1, 31, 9, 0);
        let ev = event(start, start + 1_800_000, CalendarRepeat::Monthly, false);
        let occ = event_occurrences(
            &ev,
            local_midnight_ms(NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()),
            local_midnight_ms(NaiveDate::from_ymd_opt(2026, 4, 1).unwrap()),
        );
        let dates: Vec<NaiveDate> = occ.iter().map(Occurrence::start_date).collect();
        assert_eq!(
            dates,
            vec![
                NaiveDate::from_ymd_opt(2026, 2, 28).unwrap(),
                NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
            ]
        );
    }

    #[test]
    fn reminder_fires_once_for_the_occurrence_and_marks_anchor() {
        let now = local_ms(2026, 12, 30, 9, 48);
        let start = local_ms(2026, 12, 30, 10, 0);
        let mut ev = event(start, start + 3_600_000, CalendarRepeat::Daily, false);
        ev.reminder_offset_min = Some(15);
        let due = due_reminders(std::slice::from_ref(&ev), now);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].1.start_ms, start);
        ev.reminded_for_ms = Some(start);
        assert!(due_reminders(std::slice::from_ref(&ev), now).is_empty());
        // Repeating event reminds for the next day's occurrence too.
        let tomorrow = local_ms(2026, 12, 31, 9, 48);
        let due = due_reminders(&[ev], tomorrow);
        assert_eq!(due.len(), 1);
        assert_eq!(
            due[0].1.start_date(),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        );
    }

    #[test]
    fn alarm_occurrences_cover_one_shot_weekly_and_legacy() {
        let start = local_ms(2026, 12, 28, 9, 30);
        let weekly = Alarm {
            id: 1,
            label: "Standup".into(),
            hour: 9,
            minute: 30,
            priority: crate::model::Priority::Medium,
            repeat: Repeat(Repeat::WEEKDAYS),
            once_date: Some(NaiveDate::from_ymd_opt(2026, 12, 28).unwrap()),
            monthly_day: None,
            enabled: true,
            snooze_until_ms: None,
            created_ms: 0,
            group_id: None,
        };
        let range_start = local_midnight_ms(NaiveDate::from_ymd_opt(2026, 12, 28).unwrap());
        let range_end = local_midnight_ms(NaiveDate::from_ymd_opt(2027, 1, 2).unwrap());
        let occ = alarm_occurrences(&weekly, range_start, range_end, start);
        assert_eq!(occ.len(), 5); // Mon-Fri

        let once = Alarm {
            repeat: Repeat::NONE,
            once_date: Some(NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()),
            monthly_day: None,
            ..weekly.clone()
        };
        let occ = alarm_occurrences(&once, range_start, range_end, start);
        assert_eq!(occ.len(), 1);
        assert_eq!(occ[0].start_ms, local_ms(2026, 12, 30, 9, 30));

        let legacy = Alarm {
            repeat: Repeat::NONE,
            once_date: None,
            monthly_day: None,
            ..weekly
        };
        let occ = alarm_occurrences(
            &legacy,
            range_start,
            range_end,
            local_ms(2026, 12, 28, 8, 0),
        );
        assert_eq!(occ.len(), 1);
        assert_eq!(occ[0].start_ms, local_ms(2026, 12, 28, 9, 30));
    }

    #[test]
    fn alarm_occurrences_include_monthly_clamped_days() {
        let alarm = Alarm {
            id: 9,
            label: "Rent".into(),
            hour: 9,
            minute: 30,
            priority: crate::model::Priority::High,
            repeat: Repeat::NONE,
            once_date: Some(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()),
            monthly_day: Some(31),
            enabled: true,
            snooze_until_ms: None,
            created_ms: 0,
            group_id: None,
        };
        let range_start = local_midnight_ms(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
        let range_end = local_midnight_ms(NaiveDate::from_ymd_opt(2027, 4, 1).unwrap());
        let occ = alarm_occurrences(&alarm, range_start, range_end, range_start);
        let starts: Vec<i64> = occ.iter().map(|o| o.start_ms).collect();
        assert_eq!(
            starts,
            vec![
                local_ms(2027, 1, 31, 9, 30),
                local_ms(2027, 2, 28, 9, 30),
                local_ms(2027, 3, 31, 9, 30),
            ]
        );
    }

    #[test]
    fn ics_round_trip_preserves_core_fields_and_repeat() {
        let start = local_ms(2026, 12, 30, 14, 30);
        let mut ev = event(start, start + 5_400_000, CalendarRepeat::Weekly, false);
        ev.id = 7;
        ev.notes = "Bring notes\nand a snack".into();
        ev.location = "Studio 2".into();
        ev.reminder_offset_min = Some(10);
        ev.color = CalendarColor::Violet;
        let ics = export_ics(&[ev.clone()], start);
        assert!(ics.contains("BEGIN:VEVENT"));
        assert!(ics.contains("RRULE:FREQ=WEEKLY"));
        assert!(ics.contains("SUMMARY:Planning"));
        let mut store = Store::empty();
        let count = import_ics(&mut store, &ics, start + 1000).unwrap();
        assert_eq!(count, 1);
        let imported = &store.events[0];
        assert_eq!(imported.title, "Planning");
        assert_eq!(imported.notes, "Bring notes\nand a snack");
        assert_eq!(imported.location, "Studio 2");
        assert_eq!(imported.start_ms, start);
        assert_eq!(imported.end_ms, start + 5_400_000);
        assert_eq!(imported.repeat, CalendarRepeat::Weekly);
        assert_eq!(imported.reminder_offset_min, Some(10));
        assert_eq!(imported.color, CalendarColor::Violet);

        let all_day = CalendarEvent {
            all_day: true,
            repeat: CalendarRepeat::None,
            start_ms: local_midnight_ms(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()),
            end_ms: local_midnight_ms(NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()),
            ..ev
        };
        let ics = export_ics(&[all_day], start);
        assert!(ics.contains("DTSTART;VALUE=DATE:20261231"));
        assert!(ics.contains("DTEND;VALUE=DATE:20270102"));
        let mut store = Store::empty();
        import_ics(&mut store, &ics, start).unwrap();
        assert!(store.events[0].all_day);
        assert_eq!(
            local_date_of(store.events[0].end_ms),
            NaiveDate::from_ymd_opt(2027, 1, 2).unwrap()
        );
    }

    #[test]
    fn ics_import_rejects_empty_files() {
        let mut store = Store::empty();
        assert!(import_ics(&mut store, "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n", 0).is_err());
    }
}
