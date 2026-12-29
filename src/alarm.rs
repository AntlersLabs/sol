//! Pure alarm scheduling: next occurrence, snooze, dismiss and choosing what rings next.
//!
//! Everything here takes a `TimeZone` (`chrono::Local` in the app, a fixed offset in tests) and
//! wall-clock milliseconds, so results are deterministic and DST-safe at the boundary.

use std::collections::HashMap;

use chrono::{Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, TimeZone};

use crate::model::{Alarm, Repeat, SNOOZE_MS};

/// First scheduled occurrence of `hour:minute` with `repeat` strictly after `after` (local time).
///
/// One-shot alarms (`Repeat::NONE`) use the next occurrence: today if still ahead, else tomorrow.
/// Weekly alarms scan forward up to seven days.
pub fn next_occurrence(
    hour: u8,
    minute: u8,
    repeat: Repeat,
    after: NaiveDateTime,
) -> NaiveDateTime {
    let (h, m) = (hour.min(23) as u32, minute.min(59) as u32);
    let today = after.date();
    let at = |date: chrono::NaiveDate| date.and_hms_opt(h, m, 0).unwrap_or(after);

    if repeat.once() {
        let candidate = at(today);
        return if candidate > after {
            candidate
        } else {
            at(today + Duration::days(1))
        };
    }
    for offset in 0..=7 {
        let date = today + Duration::days(offset);
        if repeat.has(date.weekday()) {
            let candidate = at(date);
            if candidate > after {
                return candidate;
            }
        }
    }
    // The same weekday next week always matches a non-empty mask.
    at(today + Duration::days(7))
}

/// Like [`next_occurrence`], plus support for the date chosen in the calendar.
///
/// - One-shot alarm with `once_date`: that exact date/time is the only occurrence — `None` once it
///   is at or before `after` (an expired one-shot never rolls over to another day).
/// - Repeating alarm with `once_date`: the date is the **start date**; the weekly schedule only
///   begins on or after it (e.g. a Mon/Wed/Fri alarm starting next Monday skips this week).
/// - `once_date == None`: defer to [`next_occurrence`].
pub fn next_occurrence_dated(
    hour: u8,
    minute: u8,
    repeat: Repeat,
    once_date: Option<NaiveDate>,
    after: NaiveDateTime,
) -> Option<NaiveDateTime> {
    let (h, m) = (hour.min(23) as u32, minute.min(59) as u32);
    if repeat.once() {
        if let Some(date) = once_date {
            let candidate = date.and_hms_opt(h, m, 0)?;
            return (candidate > after).then_some(candidate);
        }
        return Some(next_occurrence(hour, minute, repeat, after));
    }
    // Repeating alarm: scan weekdays starting from the start date (when it is later than today).
    let mut first_day = after.date();
    if let Some(start) = once_date
        && start > first_day
    {
        first_day = start;
    }
    for offset in 0..=7 {
        let date = first_day + Duration::days(offset);
        if repeat.has(date.weekday())
            && let Some(candidate) = date.and_hms_opt(h, m, 0)
            && candidate > after
        {
            return Some(candidate);
        }
    }
    None
}

/// Next monthly occurrence of `day` (1–31) at `hour:minute` strictly after `after`.
///
/// Days beyond a month's length clamp to its last day (31 → Feb 28/29, Apr 30). When
/// `start_date` is set, occurrences before that local date are skipped (the monthly start date).
pub fn next_monthly_occurrence(
    hour: u8,
    minute: u8,
    day: u8,
    start_date: Option<NaiveDate>,
    after: NaiveDateTime,
) -> Option<NaiveDateTime> {
    let (h, m) = (hour.min(23) as u32, minute.min(59) as u32);
    let day = day.clamp(1, 31);
    let anchor = match start_date {
        Some(start) if start > after.date() => start,
        _ => after.date(),
    };
    let mut year = anchor.year();
    let mut month = anchor.month();
    for _ in 0..=24 {
        let last = days_in_month(year, month) as u8;
        let clamped = day.min(last);
        if let Some(date) = NaiveDate::from_ymd_opt(year, month, clamped as u32) {
            let after_start = start_date.is_none_or(|start| date >= start);
            if after_start
                && let Some(candidate) = date.and_hms_opt(h, m, 0)
                && candidate > after
            {
                return Some(candidate);
            }
        }
        month += 1;
        if month > 12 {
            month = 1;
            year += 1;
        }
    }
    None
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(year, month, 1);
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    match (first, next) {
        (Some(first), Some(next)) => (next - first).num_days().max(1) as u32,
        _ => 31,
    }
}

/// Converts a local civil time to Unix milliseconds. Ambiguous fall-back times pick the earlier
/// instant; times inside a spring-forward gap move forward to the first valid instant.
pub fn resolve_local<Tz: TimeZone>(tz: &Tz, naive: NaiveDateTime) -> Option<i64> {
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(dt) => Some(dt.timestamp_millis()),
        LocalResult::Ambiguous(a, b) => Some(a.timestamp_millis().min(b.timestamp_millis())),
        LocalResult::None => {
            for minutes in [30, 60, 90, 120, 150, 180] {
                let shifted = naive + Duration::minutes(minutes);
                if let Some(dt) = tz.from_local_datetime(&shifted).earliest() {
                    return Some(dt.timestamp_millis());
                }
            }
            None
        }
    }
}

/// Next scheduled occurrence strictly after `after_ms`, ignoring enabled state and snooze.
pub fn occurrence_after<Tz: TimeZone>(alarm: &Alarm, after_ms: i64, tz: &Tz) -> Option<i64> {
    let local_now = tz.timestamp_millis_opt(after_ms).single()?.naive_local();
    let next = if let Some(day) = alarm.monthly_day {
        next_monthly_occurrence(alarm.hour, alarm.minute, day, alarm.once_date, local_now)?
    } else {
        next_occurrence_dated(
            alarm.hour,
            alarm.minute,
            alarm.repeat,
            alarm.once_date,
            local_now,
        )?
    };
    resolve_local(tz, next)
}

/// When this alarm will next ring, for display and for arming wakes:
/// a pending snooze wins; otherwise the next scheduled occurrence strictly after `now_ms`.
pub fn next_ring_ms<Tz: TimeZone>(alarm: &Alarm, now_ms: i64, tz: &Tz) -> Option<i64> {
    if !alarm.enabled {
        return None;
    }
    if let Some(snooze) = alarm.snooze_until_ms {
        return Some(snooze);
    }
    occurrence_after(alarm, now_ms, tz)
}

/// Baseline after which occurrences count: the per-alarm handled mark, else the app session start.
pub fn baseline_ms(alarm: &Alarm, handled: &HashMap<u64, i64>, session_start_ms: i64) -> i64 {
    handled.get(&alarm.id).copied().unwrap_or(session_start_ms)
}

/// Whether an enabled alarm has an unhandled ring at or before `now_ms`.
///
/// A pending snooze rings once its instant arrives. Otherwise the first occurrence strictly after
/// the alarm's baseline (last handled mark or session start) rings if it is not in the future.
pub fn is_due<Tz: TimeZone>(alarm: &Alarm, baseline_ms: i64, now_ms: i64, tz: &Tz) -> bool {
    if !alarm.enabled {
        return false;
    }
    if let Some(snooze) = alarm.snooze_until_ms {
        return snooze <= now_ms;
    }
    occurrence_after(alarm, baseline_ms, tz).is_some_and(|at| at <= now_ms)
}

/// Enabled alarms that are due, highest priority first, then earliest, then lowest id.
pub fn due_alarms<'a, Tz: TimeZone>(
    alarms: &'a [Alarm],
    handled: &HashMap<u64, i64>,
    session_start_ms: i64,
    now_ms: i64,
    tz: &Tz,
) -> Vec<&'a Alarm> {
    let mut due: Vec<&Alarm> = alarms
        .iter()
        .filter(|a| is_due(a, baseline_ms(a, handled, session_start_ms), now_ms, tz))
        .collect();
    due.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| {
                let at = |alarm: &Alarm| {
                    if let Some(s) = alarm.snooze_until_ms {
                        return s;
                    }
                    occurrence_after(alarm, baseline_ms(alarm, handled, session_start_ms), tz)
                        .unwrap_or(i64::MAX)
                };
                at(a).cmp(&at(b))
            })
            .then(a.id.cmp(&b.id))
    });
    due
}

/// Snoozes an alarm for the standard five minutes from `now_ms`.
pub fn snooze(alarm: &mut Alarm, now_ms: i64) {
    alarm.snooze_until_ms = Some(now_ms + SNOOZE_MS);
}

/// Dismisses the current ring: clears any snooze, and disables one-shot alarms.
pub fn dismiss(alarm: &mut Alarm) {
    alarm.snooze_until_ms = None;
    if alarm.is_once() {
        alarm.enabled = false;
    }
}

/// Lowest next-ring instant across all enabled alarms (used to arm the single wake timer).
pub fn soonest_ring<Tz: TimeZone>(alarms: &[Alarm], now_ms: i64, tz: &Tz) -> Option<i64> {
    alarms
        .iter()
        .filter_map(|a| next_ring_ms(a, now_ms, tz))
        .min()
}

/// Priority summary counts: (enabled, total).
pub fn alarm_counts(alarms: &[Alarm]) -> (usize, usize) {
    (alarms.iter().filter(|a| a.enabled).count(), alarms.len())
}

/// Display order for the alarm list: earliest next ring first; disabled alarms last by time.
pub fn alarms_in_display_order<'a, Tz: TimeZone>(
    alarms: &'a [Alarm],
    now_ms: i64,
    tz: &Tz,
) -> Vec<&'a Alarm> {
    let mut out: Vec<&Alarm> = alarms.iter().collect();
    out.sort_by(|a, b| {
        let key = |alarm: &Alarm| {
            (
                !alarm.enabled,
                next_ring_ms(alarm, now_ms, tz).unwrap_or(i64::MAX),
                alarm.hour,
                alarm.minute,
                alarm.id,
            )
        };
        key(a).cmp(&key(b))
    });
    out
}

/// Result of evaluating the clock once: which alarm (if any) should start ringing now.
pub fn pick_due<'a, Tz: TimeZone>(
    alarms: &'a [Alarm],
    handled: &HashMap<u64, i64>,
    session_start_ms: i64,
    now_ms: i64,
    tz: &Tz,
    skip: Option<u64>,
) -> Option<&'a Alarm> {
    due_alarms(alarms, handled, session_start_ms, now_ms, tz)
        .into_iter()
        .find(|a| Some(a.id) != skip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Priority;
    use chrono::{FixedOffset, NaiveDate, TimeZone, Timelike, Weekday};

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(2 * 3600).unwrap()
    }

    fn dt(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_opt(h, mi, s)
            .unwrap()
    }

    fn alarm(hour: u8, minute: u8, repeat: Repeat) -> Alarm {
        Alarm {
            id: 1,
            label: "Test".into(),
            hour,
            minute,
            priority: Priority::Medium,
            repeat,
            once_date: None,
            monthly_day: None,
            enabled: true,
            snooze_until_ms: None,
            created_ms: 0,
            group_id: None,
        }
    }

    // 2026-12-25 is a Friday.
    #[test]
    fn one_shot_uses_today_if_ahead_else_tomorrow() {
        let a = dt(2026, 12, 25, 8, 0, 0);
        let occ = next_occurrence(9, 30, Repeat::NONE, a);
        assert_eq!(occ, dt(2026, 12, 25, 9, 30, 0));
        let later = dt(2026, 12, 25, 9, 30, 0);
        let occ = next_occurrence(9, 30, Repeat::NONE, later);
        assert_eq!(occ, dt(2026, 12, 26, 9, 30, 0), "strictly after");
    }

    #[test]
    fn weekly_occurrence_today_if_ahead_and_next_weekday_otherwise() {
        let fri_8 = dt(2026, 12, 25, 8, 0, 0);
        // Daily: today still ahead.
        assert_eq!(
            next_occurrence(9, 30, Repeat(Repeat::ALL_DAYS), fri_8),
            dt(2026, 12, 25, 9, 30, 0)
        );
        // Weekdays at 09:30, just after Friday 09:30 → Monday.
        let fri_930 = dt(2026, 12, 25, 9, 30, 0);
        assert_eq!(
            next_occurrence(9, 30, Repeat(Repeat::WEEKDAYS), fri_930),
            dt(2026, 12, 28, 9, 30, 0)
        );
        // Friday evening → Monday morning for weekdays.
        let fri_22 = dt(2026, 12, 25, 22, 0, 0);
        assert_eq!(
            next_occurrence(9, 30, Repeat(Repeat::WEEKDAYS), fri_22),
            dt(2026, 12, 28, 9, 30, 0)
        );
        // Sunday → Monday.
        let sun = dt(2026, 12, 27, 12, 0, 0);
        let next = next_occurrence(8, 0, Repeat(Repeat::WEEKDAYS), sun);
        assert_eq!(next, dt(2026, 12, 28, 8, 0, 0));
        assert_eq!(next.weekday(), Weekday::Mon);
        // Mon/Wed/Fri at 18:30, Friday 19:00 → Monday.
        let mwf = Repeat(0)
            .with(Weekday::Mon, true)
            .with(Weekday::Wed, true)
            .with(Weekday::Fri, true);
        let next = next_occurrence(18, 30, mwf, dt(2026, 12, 25, 19, 0, 0));
        assert_eq!(next, dt(2026, 12, 28, 18, 30, 0));
        // Same mask, Friday 08:00 → today 18:30.
        let next = next_occurrence(18, 30, mwf, fri_8);
        assert_eq!(next, dt(2026, 12, 25, 18, 30, 0));
        // Midnight rollover.
        let next = next_occurrence(0, 0, Repeat(Repeat::ALL_DAYS), dt(2026, 12, 25, 23, 59, 59));
        assert_eq!(next, dt(2026, 12, 26, 0, 0, 0));
    }

    #[test]
    fn one_shot_with_once_date_uses_exactly_that_date() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let before = dt(2026, 12, 25, 8, 0, 0);
        assert_eq!(
            next_occurrence_dated(9, 30, Repeat::NONE, Some(date), before),
            Some(dt(2026, 12, 28, 9, 30, 0))
        );
        // At or after the chosen moment there is no further occurrence.
        assert_eq!(
            next_occurrence_dated(9, 30, Repeat::NONE, Some(date), dt(2026, 12, 28, 9, 30, 0)),
            None
        );
        assert_eq!(
            next_occurrence_dated(9, 30, Repeat::NONE, Some(date), dt(2026, 12, 29, 0, 0, 0)),
            None
        );
        // Weekly alarms ignore once_date and keep repeating.
        assert_eq!(
            next_occurrence_dated(
                9,
                30,
                Repeat(Repeat::WEEKDAYS),
                Some(date),
                dt(2026, 12, 28, 9, 30, 0)
            ),
            Some(dt(2026, 12, 29, 9, 30, 0))
        );

        let z = tz();
        let mut a = alarm(9, 30, Repeat::NONE);
        a.once_date = Some(date);
        let start = z
            .with_ymd_and_hms(2026, 12, 25, 8, 0, 0)
            .unwrap()
            .timestamp_millis();
        let due_at = z
            .with_ymd_and_hms(2026, 12, 28, 9, 30, 0)
            .unwrap()
            .timestamp_millis();
        assert!(!is_due(&a, start, due_at - 1, &z));
        assert!(is_due(&a, start, due_at, &z));
        assert!(is_due(&a, start, due_at + 60_000, &z));
        assert!(!is_due(&a, due_at + 60_000, due_at + 61_000, &z));
        // If the app only starts after the chosen moment, the expired one-shot does not fire late.
        let late_start = due_at + 10 * 60_000;
        assert!(!is_due(&a, late_start, late_start + 1_000, &z));
        assert_eq!(next_ring_ms(&a, late_start, &z), None);
    }

    #[test]
    fn weekly_alarm_with_start_date_skips_earlier_days() {
        // A Mon/Wed/Fri alarm whose start date is Monday Jan 4 2027 must not ring in Dec 2026.
        let start = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
        let after = dt(2026, 12, 25, 8, 0, 0); // Friday
        assert_eq!(
            next_occurrence_dated(9, 30, Repeat(Repeat::WEEKDAYS), Some(start), after),
            Some(dt(2027, 1, 4, 9, 30, 0))
        );
        // A start date on a non-matching weekday (Saturday) shifts to the next matching day.
        let sat = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        assert_eq!(
            next_occurrence_dated(9, 30, Repeat(Repeat::WEEKDAYS), Some(sat), after),
            Some(dt(2027, 1, 4, 9, 30, 0))
        );
        // Start date today: keeps today if the time is still ahead, otherwise next matching day.
        let fri = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        assert_eq!(
            next_occurrence_dated(
                9,
                30,
                Repeat(Repeat::WEEKDAYS),
                Some(fri),
                dt(2026, 12, 25, 8, 0, 0)
            ),
            Some(dt(2026, 12, 25, 9, 30, 0))
        );
        assert_eq!(
            next_occurrence_dated(
                9,
                30,
                Repeat(Repeat::WEEKDAYS),
                Some(fri),
                dt(2026, 12, 25, 10, 0, 0)
            ),
            Some(dt(2026, 12, 28, 9, 30, 0))
        );
        // Timezone due check: a repeating alarm with a future start date is not due before it.
        let z = tz();
        let mut a = alarm(9, 30, Repeat(Repeat::WEEKDAYS));
        a.once_date = Some(start);
        let base = z
            .with_ymd_and_hms(2026, 12, 25, 8, 0, 0)
            .unwrap()
            .timestamp_millis();
        let dec28_ten = z
            .with_ymd_and_hms(2026, 12, 28, 10, 0, 0)
            .unwrap()
            .timestamp_millis();
        assert!(
            !is_due(&a, base, dec28_ten, &z),
            "start date blocks December occurrences"
        );
        let jan4 = z
            .with_ymd_and_hms(2027, 1, 4, 9, 30, 0)
            .unwrap()
            .timestamp_millis();
        assert!(is_due(&a, base, jan4, &z));
    }

    #[test]
    fn monthly_occurrence_repeats_on_day_and_rolls_year() {
        let after_dec = dt(2026, 12, 15, 9, 30, 0);
        assert_eq!(
            next_monthly_occurrence(9, 30, 15, None, after_dec),
            Some(dt(2027, 1, 15, 9, 30, 0))
        );
        let before = dt(2026, 12, 15, 8, 0, 0);
        assert_eq!(
            next_monthly_occurrence(9, 30, 15, None, before),
            Some(dt(2026, 12, 15, 9, 30, 0))
        );
        // Start date bounds earlier occurrences, even when the day already passed this month.
        let start = NaiveDate::from_ymd_opt(2027, 1, 20).unwrap();
        assert_eq!(
            next_monthly_occurrence(9, 30, 5, Some(start), dt(2026, 12, 25, 8, 0, 0)),
            Some(dt(2027, 2, 5, 9, 30, 0))
        );
        let start_mid = NaiveDate::from_ymd_opt(2027, 1, 10).unwrap();
        assert_eq!(
            next_monthly_occurrence(9, 30, 15, Some(start_mid), dt(2026, 12, 25, 8, 0, 0)),
            Some(dt(2027, 1, 15, 9, 30, 0))
        );
    }

    #[test]
    fn monthly_day_clamps_to_last_day_of_shorter_months() {
        // 31st → Jan 31, then Feb 28 (2027 non-leap), Mar 31, Apr 30.
        assert_eq!(
            next_monthly_occurrence(8, 0, 31, None, dt(2027, 1, 31, 8, 0, 0)),
            Some(dt(2027, 2, 28, 8, 0, 0))
        );
        assert_eq!(
            next_monthly_occurrence(8, 0, 31, None, dt(2027, 2, 28, 8, 0, 0)),
            Some(dt(2027, 3, 31, 8, 0, 0))
        );
        assert_eq!(
            next_monthly_occurrence(8, 0, 31, None, dt(2027, 3, 31, 8, 0, 0)),
            Some(dt(2027, 4, 30, 8, 0, 0))
        );
        // Leap year: 30 clamps to Feb 29 in 2028 and 29 exists there.
        assert_eq!(
            next_monthly_occurrence(8, 0, 30, None, dt(2028, 1, 30, 8, 0, 0)),
            Some(dt(2028, 2, 29, 8, 0, 0))
        );
        // 29 in a non-leap year clamps to Feb 28.
        assert_eq!(
            next_monthly_occurrence(8, 0, 29, None, dt(2027, 1, 29, 8, 0, 0)),
            Some(dt(2027, 2, 28, 8, 0, 0))
        );
        // 30 in February clamps to the 28th.
        assert_eq!(
            next_monthly_occurrence(8, 0, 30, None, dt(2027, 1, 30, 8, 0, 0)),
            Some(dt(2027, 2, 28, 8, 0, 0))
        );
    }

    #[test]
    fn monthly_alarm_due_dismiss_and_snooze_behavior() {
        let z = tz();
        let mut a = alarm(9, 30, Repeat::NONE);
        a.monthly_day = Some(31);
        let start = z
            .with_ymd_and_hms(2027, 1, 30, 9, 0, 0)
            .unwrap()
            .timestamp_millis();
        let jan31 = z
            .with_ymd_and_hms(2027, 1, 31, 9, 30, 0)
            .unwrap()
            .timestamp_millis();
        assert!(!is_due(&a, start, jan31 - 1, &z));
        assert!(is_due(&a, start, jan31, &z));
        assert_eq!(
            next_ring_ms(&a, jan31, &z),
            Some(
                z.with_ymd_and_hms(2027, 2, 28, 9, 30, 0)
                    .unwrap()
                    .timestamp_millis()
            )
        );
        // Dismissing a monthly alarm keeps it enabled for next month.
        snooze(&mut a, jan31);
        dismiss(&mut a);
        assert!(a.enabled);
        assert!(a.monthly_day.is_some());
        assert!(!a.is_once());
        assert_eq!(a.repeat_label(), "Monthly on the 31st");
    }

    #[test]
    fn occurrence_after_converts_through_time_zone() {
        let z = tz();
        let a = alarm(9, 30, Repeat::NONE);
        let after = z
            .with_ymd_and_hms(2026, 12, 25, 8, 0, 0)
            .unwrap()
            .timestamp_millis();
        let at = occurrence_after(&a, after, &z).unwrap();
        let local = z.timestamp_millis_opt(at).unwrap();
        assert_eq!((local.hour(), local.minute()), (9, 30));
        assert_eq!((local.day(), local.month()), (25, 12));
    }

    #[test]
    fn due_uses_baseline_and_strict_future_after_handling() {
        let z = tz();
        let a = alarm(9, 30, Repeat(Repeat::WEEKDAYS));
        let start = z
            .with_ymd_and_hms(2026, 12, 25, 9, 0, 0)
            .unwrap()
            .timestamp_millis();
        let due_at = z
            .with_ymd_and_hms(2026, 12, 25, 9, 30, 0)
            .unwrap()
            .timestamp_millis();
        assert!(!is_due(&a, start, due_at - 1, &z));
        assert!(is_due(&a, start, due_at, &z));
        assert!(is_due(&a, start, due_at + 5_000, &z));
        // After marking handled at the ring, the same occurrence is not due again.
        let mut handled = HashMap::new();
        handled.insert(a.id, due_at + 5_000);
        assert!(!is_due(
            &a,
            baseline_ms(&a, &handled, start),
            due_at + 5_000,
            &z
        ));
        assert!(!is_due(
            &a,
            baseline_ms(&a, &handled, start),
            due_at + 60_000,
            &z
        ));
        // Next Friday it is due again.
        let next_friday = z
            .with_ymd_and_hms(2027, 1, 1, 9, 30, 0)
            .unwrap()
            .timestamp_millis();
        assert!(is_due(
            &a,
            baseline_ms(&a, &handled, start),
            next_friday,
            &z
        ));
    }

    #[test]
    fn disabled_alarms_never_ring() {
        let z = tz();
        let mut a = alarm(9, 30, Repeat::NONE);
        a.enabled = false;
        let start = z
            .with_ymd_and_hms(2026, 12, 25, 9, 0, 0)
            .unwrap()
            .timestamp_millis();
        let later = start + 60 * 60 * 1000;
        assert!(!is_due(&a, start, later, &z));
        assert!(next_ring_ms(&a, start, &z).is_none());
    }

    #[test]
    fn snooze_suppresses_schedule_and_rings_after_five_minutes() {
        let z = tz();
        let mut a = alarm(9, 30, Repeat(Repeat::WEEKDAYS));
        let start = z
            .with_ymd_and_hms(2026, 12, 25, 9, 0, 0)
            .unwrap()
            .timestamp_millis();
        let due_at = z
            .with_ymd_and_hms(2026, 12, 25, 9, 30, 0)
            .unwrap()
            .timestamp_millis();
        snooze(&mut a, due_at);
        assert_eq!(a.snooze_until_ms, Some(due_at + 300_000));
        assert_eq!(next_ring_ms(&a, due_at, &z), Some(due_at + 300_000));
        assert!(
            !is_due(&a, start, due_at + 299_999, &z),
            "snooze suppresses the original moment"
        );
        assert!(is_due(&a, start, due_at + 300_000, &z));
        // Dismiss after the snooze ring clears it and the weekly alarm stays enabled.
        dismiss(&mut a);
        assert_eq!(a.snooze_until_ms, None);
        assert!(a.enabled);
        let handled = HashMap::from([(a.id, due_at + 300_000)]);
        assert!(!is_due(
            &a,
            baseline_ms(&a, &handled, start),
            due_at + 300_000,
            &z
        ));
    }

    #[test]
    fn dismiss_disables_one_shot_alarms() {
        let mut a = alarm(9, 30, Repeat::NONE);
        a.snooze_until_ms = Some(123);
        dismiss(&mut a);
        assert!(!a.enabled);
        assert_eq!(a.snooze_until_ms, None);
    }

    #[test]
    fn due_list_prefers_higher_priority_then_earlier() {
        let z = tz();
        let start = z
            .with_ymd_and_hms(2026, 12, 25, 9, 0, 0)
            .unwrap()
            .timestamp_millis();
        let now = start + 3 * 3600 * 1000 + 10 * 60 * 1000; // 12:10
        let mk = |id, hour, minute, priority, repeat| Alarm {
            id,
            label: format!("alarm {id}"),
            hour,
            minute,
            priority,
            repeat: Repeat(repeat),
            once_date: None,
            monthly_day: None,
            enabled: true,
            snooze_until_ms: None,
            created_ms: 0,
            group_id: None,
        };
        let alarms = vec![
            mk(1, 10, 0, Priority::Low, 0),       // due at 10:00
            mk(2, 11, 0, Priority::Critical, 0),  // due at 11:00
            mk(3, 9, 30, Priority::High, 0),      // due at 9:30
            mk(4, 12, 30, Priority::Critical, 0), // not yet due
            mk(5, 11, 0, Priority::Critical, 0),  // tie with 2, higher id
        ];
        let handled = HashMap::new();
        let due: Vec<u64> = due_alarms(&alarms, &handled, start, now, &z)
            .iter()
            .map(|a| a.id)
            .collect();
        assert_eq!(
            due,
            vec![2, 5, 3, 1],
            "critical first (earlier then id), then high, then low"
        );
        let picked = pick_due(&alarms, &handled, start, now, &z, Some(2)).unwrap();
        assert_eq!(picked.id, 5, "skip the alarm already ringing");
        assert!(soonest_ring(&alarms, start, &z).is_some());
    }

    #[test]
    fn display_order_sorts_enabled_first_by_next_ring() {
        let z = tz();
        let now = z
            .with_ymd_and_hms(2026, 12, 25, 8, 0, 0)
            .unwrap()
            .timestamp_millis();
        let mut a = alarm(18, 0, Repeat::NONE);
        a.id = 1;
        let mut b = alarm(9, 0, Repeat::NONE);
        b.id = 2;
        let mut c = alarm(7, 0, Repeat::NONE);
        c.id = 3;
        c.enabled = false;
        let order: Vec<u64> = alarms_in_display_order(&[a, b, c], now, &z)
            .iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(order, vec![2, 1, 3]);
    }
}
