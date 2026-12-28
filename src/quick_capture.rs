//! Quick Capture input state + light natural-language date/time hints. Pure parsing so it can be
//! unit tested without a runtime; the overlay in `views/capture.rs` renders the result.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rune::TextEdit;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickCaptureMode {
    Note,
    Todo,
    Event,
}

impl QuickCaptureMode {
    pub fn label(self) -> &'static str {
        match self {
            QuickCaptureMode::Note => "Note",
            QuickCaptureMode::Todo => "To-do",
            QuickCaptureMode::Event => "Event",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            QuickCaptureMode::Note => "Write a quick note…",
            QuickCaptureMode::Todo => "Task — try · tomorrow 15:00",
            QuickCaptureMode::Event => "Event title — try · fri 10am",
        }
    }

    pub fn save_label(self) -> &'static str {
        match self {
            QuickCaptureMode::Note => "Add page",
            QuickCaptureMode::Todo => "Add to-do",
            QuickCaptureMode::Event => "Add event",
        }
    }
}

pub struct QuickCapture {
    pub mode: QuickCaptureMode,
    pub text: TextEdit,
    pub error: Option<String>,
}

impl QuickCapture {
    pub fn new() -> Self {
        Self {
            mode: QuickCaptureMode::Note,
            text: TextEdit::default(),
            error: None,
        }
    }
}

impl Default for QuickCapture {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedCapture {
    /// Title with the parsed date/time tokens removed.
    pub title: String,
    pub date: Option<NaiveDate>,
    /// Explicit time (24-hour). `None` means the user only typed a date.
    pub time: Option<(u8, u8)>,
}

fn clean_token(token: &str) -> String {
    token
        .trim_matches(|c: char| matches!(c, ',' | '.' | ';'))
        .to_lowercase()
}

fn weekday_from_word(word: &str) -> Option<Weekday> {
    match word {
        "mon" | "monday" => Some(Weekday::Mon),
        "tue" | "tues" | "tuesday" => Some(Weekday::Tue),
        "wed" | "wednesday" => Some(Weekday::Wed),
        "thu" | "thur" | "thurs" | "thursday" => Some(Weekday::Thu),
        "fri" | "friday" => Some(Weekday::Fri),
        "sat" | "saturday" => Some(Weekday::Sat),
        "sun" | "sunday" => Some(Weekday::Sun),
        _ => None,
    }
}

fn month_from_word(word: &str) -> Option<u32> {
    match word {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

fn parse_time_token(token: &str) -> Option<(u8, u8)> {
    let token = clean_token(token);
    let (core, suffix) = if let Some(core) = token.strip_suffix("am") {
        (core, Some("am"))
    } else if let Some(core) = token.strip_suffix("pm") {
        (core, Some("pm"))
    } else {
        (token.as_str(), None)
    };
    let (hour, minute) = if let Some((h, m)) = core.split_once(':') {
        if h.is_empty() || m.len() != 2 {
            return None;
        }
        (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?)
    } else {
        if core.is_empty() || core.len() > 2 || !core.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        // Bare numbers are only times when an am/pm marker was supplied.
        suffix?;
        (core.parse::<u8>().ok()?, 0)
    };
    if minute >= 60 {
        return None;
    }
    let hour = match suffix {
        Some("am") => {
            if !(1..=12).contains(&hour) {
                return None;
            }
            if hour == 12 { 0 } else { hour }
        }
        Some("pm") => {
            if !(1..=12).contains(&hour) {
                return None;
            }
            if hour == 12 { 12 } else { hour + 12 }
        }
        _ => {
            if hour >= 24 {
                return None;
            }
            hour
        }
    };
    Some((hour, minute))
}

fn next_weekday(today: NaiveDate, weekday: Weekday, include_today: bool) -> NaiveDate {
    let today_idx = today.weekday().num_days_from_monday() as i64;
    let target = weekday.num_days_from_monday() as i64;
    let mut delta = (target - today_idx).rem_euclid(7);
    if delta == 0 && !include_today {
        delta = 7;
    }
    today + Duration::days(delta)
}

/// Pulls a date and/or time out of a short title ("Dentist tomorrow 3pm"). Unknown words stay in
/// the title untouched.
pub fn parse_natural(input: &str, today: NaiveDate) -> ParsedCapture {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    let mut used = vec![false; tokens.len()];
    let mut date: Option<NaiveDate> = None;
    let mut time: Option<(u8, u8)> = None;
    let mut tonight = false;

    // First pass: explicit date expressions and weekdays, month names, ISO dates, relative words.
    let mut i = 0usize;
    while i < tokens.len() {
        if used[i] {
            i += 1;
            continue;
        }
        let word = clean_token(tokens[i]);
        if word.is_empty() {
            i += 1;
            continue;
        }
        if (word == "next" || word == "this") && i + 1 < tokens.len() {
            let next_word = clean_token(tokens[i + 1]);
            if let Some(weekday) = weekday_from_word(&next_word) {
                date = Some(next_weekday(today, weekday, word == "this"));
                used[i] = true;
                used[i + 1] = true;
                i += 2;
                continue;
            }
            if word == "next" && next_word == "week" {
                date = Some(today + Duration::days(7));
                used[i] = true;
                used[i + 1] = true;
                i += 2;
                continue;
            }
        }
        if word == "today" {
            date = Some(today);
            used[i] = true;
            i += 1;
            continue;
        }
        if word == "tomorrow" {
            date = Some(today + Duration::days(1));
            used[i] = true;
            i += 1;
            continue;
        }
        if word == "tonight" {
            date = Some(today);
            tonight = true;
            used[i] = true;
            i += 1;
            continue;
        }
        if let Some(weekday) = weekday_from_word(&word) {
            date = Some(next_weekday(today, weekday, true));
            used[i] = true;
            i += 1;
            continue;
        }
        if let Ok(parsed) = NaiveDate::parse_from_str(&word, "%Y-%m-%d") {
            date = Some(parsed);
            used[i] = true;
            i += 1;
            continue;
        }
        if let Some(month) = month_from_word(&word) {
            // "Dec 25" or "25 Dec"
            if i + 1 < tokens.len()
                && let Ok(day) = clean_token(tokens[i + 1]).parse::<u32>()
                && (1..=31).contains(&day)
                && let Some(candidate) = resolve_month_day(today, month, day)
            {
                date = Some(candidate);
                used[i] = true;
                used[i + 1] = true;
                i += 2;
                continue;
            }
            if i > 0
                && !used[i - 1]
                && let Ok(day) = clean_token(tokens[i - 1]).parse::<u32>()
                && (1..=31).contains(&day)
                && let Some(candidate) = resolve_month_day(today, month, day)
            {
                date = Some(candidate);
                used[i - 1] = true;
                used[i] = true;
                i += 1;
                continue;
            }
        }
        if word == "in" && i + 2 < tokens.len() {
            let amount = clean_token(tokens[i + 1]).parse::<i64>().ok();
            let unit = clean_token(tokens[i + 2]);
            if let Some(amount) = amount.filter(|amount| *amount > 0) {
                let days = match unit.as_str() {
                    "day" | "days" => Some(amount),
                    "week" | "weeks" => Some(amount * 7),
                    _ => None,
                };
                if let Some(days) = days {
                    date = Some(today + Duration::days(days));
                    used[i] = true;
                    used[i + 1] = true;
                    used[i + 2] = true;
                    i += 3;
                    continue;
                }
            }
        }
        i += 1;
    }

    // Second pass: times ("15:00", "3pm", "9:30 am" with the marker as its own token).
    i = 0;
    while i < tokens.len() {
        if used[i] {
            i += 1;
            continue;
        }
        let word = clean_token(tokens[i]);
        if word == "at"
            && i + 1 < tokens.len()
            && !used[i + 1]
            && let Some(hm) = parse_time_token(tokens[i + 1])
        {
            time = Some(hm);
            used[i] = true;
            used[i + 1] = true;
            i += 2;
            continue;
        }
        if let Some(hm) = parse_time_token(tokens[i]) {
            time = Some(hm);
            used[i] = true;
            i += 1;
            continue;
        }
        // Bare hour followed by am/pm as a separate token: "3 pm"
        if i + 1 < tokens.len() {
            let next = clean_token(tokens[i + 1]);
            if (next == "am" || next == "pm")
                && word.bytes().all(|b| b.is_ascii_digit())
                && word.len() <= 2
                && let Some(hm) = parse_time_token(&format!("{word}{next}"))
            {
                time = Some(hm);
                used[i] = true;
                used[i + 1] = true;
                i += 2;
                continue;
            }
        }
        i += 1;
    }

    if time.is_none() && tonight {
        time = Some((19, 0));
    }

    let title = tokens
        .iter()
        .enumerate()
        .filter(|(index, _)| !used[*index])
        .map(|(_, token)| *token)
        .collect::<Vec<_>>()
        .join(" ");
    ParsedCapture {
        title: title.trim().to_string(),
        date,
        time,
    }
}

fn resolve_month_day(today: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
    let year = today.year();
    if let Some(date) = NaiveDate::from_ymd_opt(year, month, day)
        && date >= today
    {
        return Some(date);
    }
    NaiveDate::from_ymd_opt(year + 1, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 25).unwrap()
    }

    #[test]
    fn extracts_title_date_and_time() {
        let parsed = parse_natural("Dentist tomorrow 3pm", today());
        assert_eq!(parsed.title, "Dentist");
        assert_eq!(
            parsed.date,
            Some(NaiveDate::from_ymd_opt(2026, 12, 26).unwrap())
        );
        assert_eq!(parsed.time, Some((15, 0)));
    }

    #[test]
    fn understands_weekdays_months_and_tonight() {
        let friday = today(); // 2026-12-25 is a Friday
        let parsed = parse_natural("Coffee next monday 09:30", friday);
        assert_eq!(parsed.title, "Coffee");
        assert_eq!(
            parsed.date,
            Some(NaiveDate::from_ymd_opt(2026, 12, 28).unwrap())
        );
        assert_eq!(parsed.time, Some((9, 30)));

        let parsed = parse_natural("Party Dec 31 8 pm", friday);
        assert_eq!(parsed.title, "Party");
        assert_eq!(
            parsed.date,
            Some(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap())
        );
        assert_eq!(parsed.time, Some((20, 0)));

        let parsed = parse_natural("Movie tonight", friday);
        assert_eq!(parsed.title, "Movie");
        assert_eq!(parsed.date, Some(friday));
        assert_eq!(parsed.time, Some((19, 0)));
    }

    #[test]
    fn plain_titles_stay_untouched_without_hints() {
        let parsed = parse_natural("Buy oat milk", today());
        assert_eq!(parsed.title, "Buy oat milk");
        assert!(parsed.date.is_none());
        assert!(parsed.time.is_none());
    }

    #[test]
    fn understands_relative_dates_month_rollover_and_bare_times() {
        let parsed = parse_natural("Dentist in 2 weeks", today());
        assert_eq!(parsed.title, "Dentist");
        assert_eq!(
            parsed.date,
            Some(NaiveDate::from_ymd_opt(2027, 1, 8).unwrap())
        );
        assert!(parsed.time.is_none());

        let parsed = parse_natural("Taxes Jan 2", today());
        assert_eq!(parsed.title, "Taxes");
        assert_eq!(
            parsed.date,
            Some(NaiveDate::from_ymd_opt(2027, 1, 2).unwrap())
        );

        let parsed = parse_natural("Call mom at 09:30", today());
        assert_eq!(parsed.title, "Call mom");
        assert_eq!(parsed.time, Some((9, 30)));
        assert!(parsed.date.is_none());

        let parsed = parse_natural("Standup 2027-01-04 8:15", today());
        assert_eq!(parsed.title, "Standup");
        assert_eq!(
            parsed.date,
            Some(NaiveDate::from_ymd_opt(2027, 1, 4).unwrap())
        );
        assert_eq!(parsed.time, Some((8, 15)));
    }

    #[test]
    fn rejects_invalid_times_and_leaves_them_in_the_title() {
        let parsed = parse_natural("Lunch 25:99", today());
        assert_eq!(parsed.title, "Lunch 25:99");
        assert!(parsed.time.is_none());

        let parsed = parse_natural("Lunch 13pm", today());
        assert_eq!(parsed.title, "Lunch 13pm");
        assert!(parsed.time.is_none());
    }
}
