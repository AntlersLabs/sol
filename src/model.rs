//! Pure data model for Sol: notes, to-dos, alarms, settings and the store that owns them.
//! No UI, filesystem or audio code lives here, so everything is cheap to unit-test.

use std::collections::BTreeMap;

use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike, Weekday};
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;
/// Snooze duration offered by the ring overlay.
pub const SNOOZE_MS: i64 = 5 * 60 * 1000;

/// Alarm urgency. Ordering is Low < Medium < High < Critical.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Priority {
    Low,
    #[default]
    Medium,
    High,
    Critical,
}

impl Priority {
    pub const ALL: [Priority; 4] = [
        Priority::Low,
        Priority::Medium,
        Priority::High,
        Priority::Critical,
    ];

    pub fn index(self) -> usize {
        match self {
            Priority::Low => 0,
            Priority::Medium => 1,
            Priority::High => 2,
            Priority::Critical => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Priority::Low => "Low",
            Priority::Medium => "Medium",
            Priority::High => "High",
            Priority::Critical => "Critical",
        }
    }

    /// Next priority in the picker cycle: Low → Medium → High → Critical → Low.
    pub fn next(self) -> Priority {
        match self {
            Priority::Low => Priority::Medium,
            Priority::Medium => Priority::High,
            Priority::High => Priority::Critical,
            Priority::Critical => Priority::Low,
        }
    }

    /// Short description of the sound, shown next to the priority picker.
    pub fn sound_hint(self) -> &'static str {
        match self {
            Priority::Low => "Soft two-note chime",
            Priority::Medium => "Warm rising arpeggio",
            Priority::High => "Urgent triple beeps",
            Priority::Critical => "Alternating siren",
        }
    }

    /// How often the phrase repeats while an alarm is ringing.
    pub fn cadence_ms(self) -> u64 {
        match self {
            Priority::Low => 10_000,
            Priority::Medium => 6_000,
            Priority::High => 3_000,
            Priority::Critical => 1_500,
        }
    }
}

/// Weekly repeat mask. Bit 0 = Monday … bit 6 = Sunday. An empty mask means "once".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Repeat(pub u8);

impl Repeat {
    pub const NONE: Repeat = Repeat(0);
    pub const ALL_DAYS: u8 = 0b0111_1111;
    pub const WEEKDAYS: u8 = 0b0001_1111;
    pub const WEEKEND: u8 = 0b0110_0000;

    pub fn once(self) -> bool {
        self.0 & Self::ALL_DAYS == 0
    }

    pub fn has(self, day: Weekday) -> bool {
        self.0 & (1 << day.num_days_from_monday()) != 0
    }

    pub fn with(mut self, day: Weekday, on: bool) -> Self {
        let bit = 1 << day.num_days_from_monday();
        if on {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
        self.0 &= Self::ALL_DAYS;
        self
    }

    pub fn toggle(self, day: Weekday) -> Self {
        self.with(day, !self.has(day))
    }

    /// Days of week in display order, Monday first.
    pub fn days(self) -> Vec<Weekday> {
        DAYS.into_iter().filter(|d| self.has(*d)).collect()
    }

    /// Human description for an alarm card, e.g. "Every day", "Weekdays", "Mon, Wed, Fri", "Once".
    pub fn label(self) -> String {
        let mask = self.0 & Self::ALL_DAYS;
        if mask == 0 {
            return "Once".into();
        }
        if mask == Self::ALL_DAYS {
            return "Every day".into();
        }
        if mask == Self::WEEKDAYS {
            return "Weekdays".into();
        }
        if mask == Self::WEEKEND {
            return "Weekends".into();
        }
        self.days()
            .into_iter()
            .map(short_day)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Monday-first week order used by the repeat-day chips.
pub const DAYS: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

pub fn short_day(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

/// Single-letter weekday for the compact chips in the editor.
pub fn day_initial(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "M",
        Weekday::Tue => "T",
        Weekday::Wed => "W",
        Weekday::Thu => "T",
        Weekday::Fri => "F",
        Weekday::Sat => "S",
        Weekday::Sun => "S",
    }
}

/// A named folder in the sidebar that pages can belong to. Deleting a group never deletes pages;
/// they simply become ungrouped.
/// Which list a group belongs to: pages in the sidebar, to-dos or alarms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    Pages,
    Todos,
    Alarms,
}

impl GroupKind {
    pub fn plural(self) -> &'static str {
        match self {
            GroupKind::Pages => "pages",
            GroupKind::Todos => "to-dos",
            GroupKind::Alarms => "alarms",
        }
    }
}

/// A named, collapsible, reorderable group for pages, to-dos or alarms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: u64,
    pub name: String,
    /// Collapsed in its list (persisted with the store).
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default)]
    pub created_ms: i64,
}

/// Backwards-compatible name for page groups.
pub type PageGroup = Group;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub pinned: bool,
    pub created_ms: i64,
    pub updated_ms: i64,
    /// Optional sidebar group id; None = ungrouped. Missing in older files defaults to None.
    #[serde(default)]
    pub group_id: Option<u64>,
    /// Manual sidebar order within its group (lower first). All-zero default keeps the original
    /// pinned-first, most-recently-edited ordering until the user reorders pages.
    #[serde(default)]
    pub order: i64,
    /// When set, the page sits in Trash instead of the sidebar/search/shared pages.
    #[serde(default)]
    pub trashed_ms: Option<i64>,
    /// Display name of who moved the page to Trash (owner or a shared recipient).
    #[serde(default)]
    pub trashed_by: Option<String>,
}

impl Note {
    pub fn is_trashed(&self) -> bool {
        self.trashed_ms.is_some()
    }
}

/// How a repeating to-do advances when completed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TodoRepeat {
    Daily,
    Weekdays,
    /// Bitmask of weekdays (Monday = bit 0 .. Sunday = bit 6).
    Weekly {
        #[serde(default = "default_weekly_days")]
        days: u8,
    },
    Monthly,
    Yearly,
}

fn default_weekly_days() -> u8 {
    1 << 0
}

impl TodoRepeat {
    pub fn label(&self) -> String {
        match self {
            TodoRepeat::Daily => "Every day".into(),
            TodoRepeat::Weekdays => "Weekdays".into(),
            TodoRepeat::Weekly { days } => {
                let names: Vec<&str> = (0..7u8)
                    .filter(|d| days & (1 << d) != 0)
                    .map(|d| {
                        short_day(match d {
                            0 => Weekday::Mon,
                            1 => Weekday::Tue,
                            2 => Weekday::Wed,
                            3 => Weekday::Thu,
                            4 => Weekday::Fri,
                            5 => Weekday::Sat,
                            _ => Weekday::Sun,
                        })
                    })
                    .collect();
                if names.is_empty() {
                    "Weekly".into()
                } else {
                    format!("Weekly · {}", names.join(", "))
                }
            }
            TodoRepeat::Monthly => "Every month".into(),
            TodoRepeat::Yearly => "Every year".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub id: u64,
    pub title: String,
    pub done: bool,
    /// Priority badge and sort key. `#[serde(default)]` loads older files as Medium.
    #[serde(default)]
    pub priority: Priority,
    pub created_ms: i64,
    pub completed_ms: Option<i64>,
    /// Optional to-do group id; None = ungrouped. Missing in older files defaults to None.
    #[serde(default)]
    pub group_id: Option<u64>,
    /// Optional due date/time in Unix milliseconds.
    #[serde(default)]
    pub due_ms: Option<i64>,
    /// Next reminder instant in Unix milliseconds (derived from due_ms + offset).
    #[serde(default)]
    pub remind_ms: Option<i64>,
    /// Minutes before due_ms to remind; None = no reminder, 0 = at due time.
    #[serde(default)]
    pub reminder_offset_min: Option<i32>,
    /// Dedupe key: the remind instant already announced for this to-do.
    #[serde(default)]
    pub reminded_for_ms: Option<i64>,
    /// Recurrence pattern for repeating tasks.
    #[serde(default)]
    pub repeat: Option<TodoRepeat>,
    /// Stable id shared by all occurrences spawned from one repeating task.
    #[serde(default)]
    pub series_id: Option<String>,
    /// The due instant of the occurrence this to-do represents.
    #[serde(default)]
    pub occurrence_due_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    pub id: u64,
    pub label: String,
    pub hour: u8,
    pub minute: u8,
    pub priority: Priority,
    pub repeat: Repeat,
    /// For one-shot alarms, the local date chosen in the calendar. `None` keeps the legacy
    /// "today if still ahead, else tomorrow" behavior; weekly alarms ignore it.
    #[serde(default)]
    pub once_date: Option<NaiveDate>,
    /// When set (1–31), rings monthly on this day of the month; shorter months clamp to their
    /// last day (e.g. 31 → Feb 28/29). Monthly alarms keep `Repeat::NONE`.
    #[serde(default)]
    pub monthly_day: Option<u8>,
    pub enabled: bool,
    /// While set, the alarm rings at this instant regardless of its weekly schedule.
    pub snooze_until_ms: Option<i64>,
    pub created_ms: i64,
    /// Optional alarm group id; None = ungrouped. Missing in older files defaults to None.
    #[serde(default)]
    pub group_id: Option<u64>,
}

impl Alarm {
    pub fn time_text(&self) -> String {
        format_time_hm(self.hour, self.minute)
    }

    /// True when this alarm repeats monthly rather than on a weekly mask.
    pub fn is_monthly(&self) -> bool {
        self.monthly_day.is_some()
    }

    /// True for an alarm that rings only once (neither weekly nor monthly).
    pub fn is_once(&self) -> bool {
        self.monthly_day.is_none() && self.repeat.once()
    }

    /// Human repeat description used on cards, search, palette and the ring overlay.
    pub fn repeat_label(&self) -> String {
        match self.monthly_day {
            Some(day) => format!("Monthly on the {}", ordinal_day(day)),
            None => self.repeat.label(),
        }
    }
}

/// English ordinal day of month (1st, 2nd, 3rd, 4th, … 31st), clamped to 1–31.
pub fn ordinal_day(day: u8) -> String {
    let day = day.clamp(1, 31);
    let suffix = match day % 100 {
        11..=13 => "th",
        _ => match day % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        },
    };
    format!("{day}{suffix}")
}

/// Recurrence for calendar events (anchored at the event's start date/time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CalendarRepeat {
    #[default]
    None,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl CalendarRepeat {
    pub const ALL: [CalendarRepeat; 5] = [
        CalendarRepeat::None,
        CalendarRepeat::Daily,
        CalendarRepeat::Weekly,
        CalendarRepeat::Monthly,
        CalendarRepeat::Yearly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CalendarRepeat::None => "Does not repeat",
            CalendarRepeat::Daily => "Every day",
            CalendarRepeat::Weekly => "Every week",
            CalendarRepeat::Monthly => "Every month",
            CalendarRepeat::Yearly => "Every year",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            CalendarRepeat::None => "Once",
            CalendarRepeat::Daily => "Daily",
            CalendarRepeat::Weekly => "Weekly",
            CalendarRepeat::Monthly => "Monthly",
            CalendarRepeat::Yearly => "Yearly",
        }
    }

    pub fn next(self) -> Self {
        match self {
            CalendarRepeat::None => CalendarRepeat::Daily,
            CalendarRepeat::Daily => CalendarRepeat::Weekly,
            CalendarRepeat::Weekly => CalendarRepeat::Monthly,
            CalendarRepeat::Monthly => CalendarRepeat::Yearly,
            CalendarRepeat::Yearly => CalendarRepeat::None,
        }
    }
}

/// Calm, palette-mapped event tints. Stored as a short key so sync payloads stay stable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CalendarColor {
    #[default]
    Blue,
    Green,
    Amber,
    Rose,
    Violet,
}

impl CalendarColor {
    pub const ALL: [CalendarColor; 5] = [
        CalendarColor::Blue,
        CalendarColor::Green,
        CalendarColor::Amber,
        CalendarColor::Rose,
        CalendarColor::Violet,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CalendarColor::Blue => "Blue",
            CalendarColor::Green => "Green",
            CalendarColor::Amber => "Amber",
            CalendarColor::Rose => "Rose",
            CalendarColor::Violet => "Violet",
        }
    }

    pub fn next(self) -> Self {
        match self {
            CalendarColor::Blue => CalendarColor::Green,
            CalendarColor::Green => CalendarColor::Amber,
            CalendarColor::Amber => CalendarColor::Rose,
            CalendarColor::Rose => CalendarColor::Violet,
            CalendarColor::Violet => CalendarColor::Blue,
        }
    }
}

/// A personal calendar event. Timed events store exact Unix milliseconds; all-day events store
/// local-midnight boundaries in start_ms/end_ms (end exclusive, at least one day).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub location: String,
    pub start_ms: i64,
    pub end_ms: i64,
    #[serde(default)]
    pub all_day: bool,
    #[serde(default)]
    pub repeat: CalendarRepeat,
    /// Minutes before the occurrence starts to remind; None = no reminder, 0 = at start.
    #[serde(default)]
    pub reminder_offset_min: Option<i32>,
    #[serde(default)]
    pub color: CalendarColor,
    pub created_ms: i64,
    pub updated_ms: i64,
    /// Most recent occurrence start already announced (prevents repeat notifications).
    #[serde(default)]
    pub reminded_for_ms: Option<i64>,
    /// Individual occurrence start instants excluded from a repeating series (This occurrence).
    #[serde(default)]
    pub excluded_ms: Vec<i64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    System,
    #[default]
    Dark,
    Light,
}

impl ThemePref {
    pub fn label(self) -> &'static str {
        match self {
            ThemePref::System => "System",
            ThemePref::Dark => "Dark",
            ThemePref::Light => "Light",
        }
    }

    pub fn next(self) -> Self {
        match self {
            ThemePref::Dark => ThemePref::Light,
            ThemePref::Light => ThemePref::System,
            ThemePref::System => ThemePref::Dark,
        }
    }
}

/// How the To-dos page orders its rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TodoSort {
    /// Highest priority first (Critical → Low), ties keep manual order.
    #[default]
    Priority,
    /// The order you arrange with the up/down buttons.
    Manual,
}

impl TodoSort {
    pub fn label(self) -> &'static str {
        match self {
            TodoSort::Priority => "Priority",
            TodoSort::Manual => "Manual",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemePref,
    /// Alarm volume 0..=100.
    pub volume: u8,
    pub muted: bool,
    /// Open Sol automatically when the user signs in (Windows Run key / Linux XDG autostart).
    #[serde(default = "default_true")]
    pub open_at_startup: bool,
    /// Closing the window hides Sol to the system tray instead of quitting, so alarms keep ringing.
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    /// Ordering of the To-dos list.
    #[serde(default)]
    pub todo_sort: TodoSort,
    /// Send reminders and desktop notifications for to-dos with a due time.
    #[serde(default = "default_true")]
    pub todo_reminders: bool,
    /// Desktop notifications for new comments, mentions and invitations while hidden.
    #[serde(default = "default_true")]
    pub desktop_social_notifications: bool,
    /// Download new releases automatically and install them when Sol quits or next launches.
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// Show the MCP connection address and personal key management in Settings.
    #[serde(default)]
    pub mcp_enabled: bool,
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemePref::Dark,
            volume: 70,
            muted: false,
            open_at_startup: true,
            close_to_tray: true,
            todo_sort: TodoSort::Priority,
            todo_reminders: true,
            desktop_social_notifications: true,
            auto_update: true,
            mcp_enabled: false,
        }
    }
}

/// A local file/image inserted into a page. Content lives in the attachment store under its
/// sha256; remote fields track the backend copy once uploaded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentMeta {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub created_ms: i64,
    #[serde(default)]
    pub remote_id: Option<String>,
    #[serde(default)]
    pub remote_owner_user_id: Option<i64>,
    #[serde(default)]
    pub remote_page_id: Option<String>,
}

/// The whole persisted application state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Store {
    pub schema: u32,
    pub next_id: u64,
    pub notes: Vec<Note>,
    /// Page groups (the original group list; field name kept for old stores).
    #[serde(default)]
    pub groups: Vec<Group>,
    pub todos: Vec<Todo>,
    #[serde(default)]
    pub todo_groups: Vec<Group>,
    pub alarms: Vec<Alarm>,
    #[serde(default)]
    pub alarm_groups: Vec<Group>,
    /// Personal calendar events. Missing in older files defaults to empty.
    #[serde(default)]
    pub events: Vec<CalendarEvent>,
    pub settings: Settings,
    /// Local attachment metadata keyed by attachment id. Missing in older files → empty.
    #[serde(default)]
    pub attachments: BTreeMap<String, AttachmentMeta>,
}

impl Store {
    /// An empty store with no seed content.
    pub fn empty() -> Self {
        Store {
            schema: SCHEMA_VERSION,
            next_id: 1,
            notes: Vec::new(),
            groups: Vec::new(),
            todos: Vec::new(),
            todo_groups: Vec::new(),
            alarms: Vec::new(),
            alarm_groups: Vec::new(),
            events: Vec::new(),
            settings: Settings::default(),
            attachments: BTreeMap::new(),
        }
    }

    /// Fresh-install content: just one welcome page explaining the basics. No demo to-dos or
    /// alarms are pre-filled — real sessions start clean (Store::seeded is the demo fixture).
    pub fn fresh(now_ms: i64) -> Self {
        let mut s = Store::empty();
        s.notes.push(Note {
            id: 1,
            title: "Welcome to Sol".into(),
            body: "Sol keeps your notes, to-dos and alarms in one calm place.

## Start here
- Write in **Notes** — choose **Edit** to format text with the toolbar and shortcuts, then switch back to **Preview**.
- Add a **to-do** and give it a priority that fits.
- Set an **alarm** with its own sound, date or repeat days.

## Good to know
- Closing the window hides Sol in the system tray, so alarms keep ringing.
- Press **Ctrl+Shift+P** to switch between Preview and Edit in Notes.
- Check **What's New** for release notes and credits.
"
                .into(),
            pinned: true,
            created_ms: now_ms,
            updated_ms: now_ms,
            group_id: None,
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        });
        s.next_id = 2;
        s
    }

    /// Demo fixture content: a rich welcome note plus sample notes, to-dos and alarms covering
    /// every priority. Used by headless snapshots, the demo showcase and tests — never by real
    /// first-run sessions.
    pub fn seeded(now_ms: i64) -> Self {
        let mut s = Store::empty();
        let min = 60_000i64;
        let hour = 60 * min;
        let day = 24 * hour;

        s.notes.push(Note {
            id: 1,
            title: "Welcome to Sol".into(),
            body: "Sol is a quiet place to think, plan and remember.\n\n\
## Why Sol\n\
- **Notes** that open as a clean formatted page, with **Edit** one click away\n\
- **To-dos** you can actually finish\n\
- **Alarms** that sound different when they matter more\n\n\
## A tiny checklist\n\
- [x] Write the first note\n\
- [x] Add a to-do\n\
- [ ] Schedule an alarm and pick a priority\n\n\
> Good tools disappear while you use them.\n\n\
You're reading the formatted **Preview**. Choose **Edit** in the top-right (or press Ctrl+Shift+P) to change this page — the formatting bar has buttons and shortcuts, so there is no Markdown to memorise.\n\n\
```\ncargo run --release\n```\n"
                .into(),
            pinned: true,
            created_ms: now_ms - 30 * day,
            updated_ms: now_ms - 4 * min,
            group_id: None,
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        });
        s.notes.push(Note {
            id: 2,
            title: "Product sync — Dec 18".into(),
            body: "## Decisions\n\
- Ship notes, to-dos and alarms as one calm workspace\n\
- Make alarm priority audible, not just visual\n\
- Keep everything local-first and fast\n\n\
## Follow-ups\n\
- [ ] Review keyboard shortcuts with the team\n\
- [ ] Share the light theme with design\n"
                .into(),
            pinned: false,
            created_ms: now_ms - 7 * day,
            updated_ms: now_ms - 3 * hour,
            group_id: None,
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        });
        s.notes.push(Note {
            id: 3,
            title: "Reading list".into(),
            body: "- **The Design of Everyday Things** — Don Norman\n\
- **Designing Data-Intensive Applications** — Martin Kleppmann\n\
- **A Philosophy of Software Design** — John Ousterhout\n\n\
> Simplicity is prerequisite for reliability. — Edsger Dijkstra\n"
                .into(),
            pinned: false,
            created_ms: now_ms - 20 * day,
            updated_ms: now_ms - 2 * day,
            group_id: None,
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        });
        s.notes.push(Note {
            id: 4,
            title: "Kyoto trip".into(),
            body: "## Before we go\n\
- [x] Book the ryokan\n\
- [ ] Reserve the rail passes\n\
- [ ] Pack a rain jacket\n\n\
## Places\n\
1. Fushimi Inari at sunrise\n\
2. Philosopher's Path\n\
3. Nishiki Market for lunch\n"
                .into(),
            pinned: false,
            created_ms: now_ms - 14 * day,
            updated_ms: now_ms - 5 * day,
            group_id: None,
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        });
        s.notes.push(Note {
            id: 5,
            title: "Scratchpad".into(),
            body: "Ideas, fragments, things to look up later.\n".into(),
            pinned: false,
            created_ms: now_ms - 16 * day,
            updated_ms: now_ms - 16 * day,
            group_id: None,
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        });
        s.next_id = 6;

        for (title, done, priority, age_h, done_age_h) in [
            (
                "Review launch checklist for Sol",
                false,
                Priority::Critical,
                20,
                0,
            ),
            ("Book dentist appointment", false, Priority::High, 30, 0),
            ("Send November invoice", true, Priority::Medium, 50, 24),
            ("Buy coffee beans", false, Priority::Low, 30, 0),
            ("Plan Saturday hike", false, Priority::Medium, 8, 0),
            ("Return library books", true, Priority::Low, 70, 49),
            (
                "Try Edit mode in Welcome to Sol",
                false,
                Priority::Medium,
                4,
                0,
            ),
        ] {
            let id = s.alloc_id();
            s.todos.push(Todo {
                id,
                title: title.into(),
                done,
                priority,
                created_ms: now_ms - age_h * hour,
                completed_ms: done.then_some(now_ms - done_age_h * hour),
                group_id: None,
                due_ms: None,
                remind_ms: None,
                reminder_offset_min: None,
                reminded_for_ms: None,
                repeat: None,
                series_id: None,
                occurrence_due_ms: None,
            });
        }

        for (label, hour, minute, priority, repeat, enabled) in [
            (
                "Morning stretch",
                7,
                15,
                Priority::Medium,
                Repeat(Repeat::ALL_DAYS),
                true,
            ),
            (
                "Team standup",
                9,
                30,
                Priority::High,
                Repeat(Repeat::WEEKDAYS),
                true,
            ),
            (
                "Evening walk",
                18,
                30,
                Priority::Low,
                Repeat(0b0001_0101),
                true,
            ),
            (
                "Flight check-in opens",
                14,
                15,
                Priority::Critical,
                Repeat::NONE,
                true,
            ),
            ("Call mom", 11, 0, Priority::Medium, Repeat(1 << 5), false),
        ] {
            let id = s.alloc_id();
            s.alarms.push(Alarm {
                id,
                label: label.into(),
                hour,
                minute,
                priority,
                repeat,
                once_date: None,
                monthly_day: None,
                enabled,
                snooze_until_ms: None,
                created_ms: now_ms - 9 * day,
                group_id: None,
            });
        }

        s
    }

    /// Makes a loaded store safe to use: repairs the id counter, clamps settings and drops
    /// malformed alarm times / repeat bits. Returns true when anything had to change.
    pub fn repair(&mut self) -> bool {
        let before = self.clone();
        if self.schema == 0 {
            self.schema = SCHEMA_VERSION;
        }
        self.settings.volume = self.settings.volume.min(100);
        self.todos.retain(|t| !t.title.trim().is_empty());
        self.alarms.retain(|a| a.hour < 24 && a.minute < 60);
        for alarm in &mut self.alarms {
            alarm.repeat.0 &= Repeat::ALL_DAYS;
            if let Some(day) = alarm.monthly_day {
                alarm.monthly_day = Some(day.clamp(1, 31));
                alarm.repeat = Repeat::NONE;
            }
        }
        self.events.retain(|event| !event.title.trim().is_empty());
        for event in &mut self.events {
            if event.end_ms <= event.start_ms {
                event.end_ms = event.start_ms.saturating_add(60 * 60 * 1000);
            }
            if let Some(offset) = event.reminder_offset_min {
                event.reminder_offset_min = Some(offset.clamp(0, 10_080));
            }
        }
        // Groups: unique ids across all three lists, non-empty names, and items only point at
        // groups that exist in their own list.
        fn clean_groups(
            groups: &mut Vec<Group>,
            seen: &mut std::collections::HashSet<u64>,
        ) -> std::collections::HashSet<u64> {
            groups.retain(|g| seen.insert(g.id));
            let mut valid = std::collections::HashSet::new();
            for group in groups.iter_mut() {
                let trimmed = group.name.trim().to_string();
                group.name = if trimmed.is_empty() {
                    "Group".to_string()
                } else {
                    trimmed
                };
                valid.insert(group.id);
            }
            valid
        }
        let mut seen_groups = std::collections::HashSet::new();
        let valid_pages = clean_groups(&mut self.groups, &mut seen_groups);
        let valid_todos = clean_groups(&mut self.todo_groups, &mut seen_groups);
        let valid_alarms = clean_groups(&mut self.alarm_groups, &mut seen_groups);
        for note in &mut self.notes {
            if note.group_id.is_some_and(|id| !valid_pages.contains(&id)) {
                note.group_id = None;
            }
        }
        for todo in &mut self.todos {
            if todo.group_id.is_some_and(|id| !valid_todos.contains(&id)) {
                todo.group_id = None;
            }
        }
        for alarm in &mut self.alarms {
            if alarm.group_id.is_some_and(|id| !valid_alarms.contains(&id)) {
                alarm.group_id = None;
            }
        }
        let max_id = self
            .notes
            .iter()
            .map(|n| n.id)
            .chain(self.groups.iter().map(|g| g.id))
            .chain(self.todo_groups.iter().map(|g| g.id))
            .chain(self.alarm_groups.iter().map(|g| g.id))
            .chain(self.todos.iter().map(|t| t.id))
            .chain(self.alarms.iter().map(|a| a.id))
            .chain(self.events.iter().map(|e| e.id))
            .max()
            .unwrap_or(0);
        self.next_id = self.next_id.max(max_id + 1).max(1);
        *self != before
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    // ----- notes -----------------------------------------------------------

    pub fn note(&self, id: u64) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    pub fn note_mut(&mut self, id: u64) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id)
    }

    pub fn add_note(
        &mut self,
        now_ms: i64,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> u64 {
        let id = self.alloc_id();
        self.notes.push(Note {
            id,
            title: title.into(),
            body: body.into(),
            pinned: false,
            created_ms: now_ms,
            updated_ms: now_ms,
            group_id: None,
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        });
        id
    }

    pub fn delete_note(&mut self, id: u64) -> Option<Note> {
        let idx = self.notes.iter().position(|n| n.id == id)?;
        Some(self.notes.remove(idx))
    }

    /// Pinned notes first, then manual order (default 0), then most recently edited. Ties keep
    /// creation order.
    pub fn notes_in_sidebar_order(&self) -> Vec<&Note> {
        let mut out: Vec<&Note> = self.notes.iter().filter(|n| !n.is_trashed()).collect();
        out.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(a.order.cmp(&b.order))
                .then(b.updated_ms.cmp(&a.updated_ms))
                .then(a.id.cmp(&b.id))
        });
        out
    }

    /// Whether the page can move up/down among its current group's pages. Pinned pages stay
    /// above unpinned ones, so reordering never crosses the pinned boundary.
    pub fn can_move_note(&self, note_id: u64, delta: i32) -> bool {
        let Some(note) = self.note(note_id) else {
            return false;
        };
        let ids: Vec<u64> = self
            .notes_in_group(note.group_id)
            .iter()
            .map(|n| n.id)
            .collect();
        let Some(pos) = ids.iter().position(|&id| id == note_id) else {
            return false;
        };
        let target = pos as isize + delta as isize;
        if target < 0 || target >= ids.len() as isize {
            return false;
        }
        self.note(ids[target as usize])
            .is_some_and(|neighbor| neighbor.pinned == note.pinned)
    }

    /// Moves a page up (-1) or down (+1) in its group's visible order, persisting explicit
    /// order values for that group. Returns false at the ends or across the pinned boundary.
    pub fn move_note_in_group(&mut self, note_id: u64, delta: i32) -> bool {
        if !self.can_move_note(note_id, delta) {
            return false;
        }
        let group = self.note(note_id).and_then(|n| n.group_id);
        let mut ids: Vec<u64> = self.notes_in_group(group).iter().map(|n| n.id).collect();
        let Some(pos) = ids.iter().position(|&id| id == note_id) else {
            return false;
        };
        let target = (pos as isize + delta as isize) as usize;
        ids.swap(pos, target);
        for (index, id) in ids.into_iter().enumerate() {
            if let Some(note) = self.note_mut(id) {
                note.order = index as i64;
            }
        }
        true
    }

    /// Reorders `note_id` before or after `target_id` in the target's group (or Ungrouped),
    /// moving the page across groups when dropped on another group's page. Pinned pages remain
    /// above unpinned pages; order values are compacted for the affected groups.
    pub fn reorder_note_relative(&mut self, note_id: u64, target_id: u64, after: bool) -> bool {
        if note_id == target_id {
            return false;
        }
        let Some((pinned, old_group)) = self.note(note_id).map(|n| (n.pinned, n.group_id)) else {
            return false;
        };
        let Some(target_group) = self.note(target_id).map(|n| n.group_id) else {
            return false;
        };
        let mut ids: Vec<u64> = self
            .notes_in_group(target_group)
            .into_iter()
            .filter(|n| n.id != note_id)
            .map(|n| n.id)
            .collect();
        let Some(target_pos) = ids.iter().position(|&id| id == target_id) else {
            return false;
        };
        let pinned_count = ids
            .iter()
            .filter(|&&id| self.note(id).is_some_and(|n| n.pinned))
            .count();
        let mut index = if after { target_pos + 1 } else { target_pos };
        if pinned {
            index = index.min(pinned_count);
        } else {
            index = index.max(pinned_count);
        }
        ids.insert(index, note_id);
        if let Some(note) = self.note_mut(note_id) {
            note.group_id = target_group;
        }
        for (index, id) in ids.into_iter().enumerate() {
            if let Some(note) = self.note_mut(id) {
                note.order = index as i64;
            }
        }
        if old_group != target_group {
            let old_ids: Vec<u64> = self
                .notes_in_group(old_group)
                .into_iter()
                .map(|n| n.id)
                .collect();
            for (index, id) in old_ids.into_iter().enumerate() {
                if let Some(note) = self.note_mut(id) {
                    note.order = index as i64;
                }
            }
        }
        true
    }

    /// Moves a page into a group (or Ungrouped) and appends it at the end of the matching
    /// pinned/unpinned section of that list (used when dropping a page on a group header).
    pub fn move_note_to_group_end(&mut self, note_id: u64, group: Option<u64>) -> bool {
        if let Some(group_id) = group
            && self.page_group(group_id).is_none()
        {
            return false;
        }
        let Some((pinned, old_group)) = self.note(note_id).map(|n| (n.pinned, n.group_id)) else {
            return false;
        };
        let mut ids: Vec<u64> = self
            .notes_in_group(group)
            .into_iter()
            .filter(|n| n.id != note_id)
            .map(|n| n.id)
            .collect();
        let pinned_count = ids
            .iter()
            .filter(|&&id| self.note(id).is_some_and(|n| n.pinned))
            .count();
        let index = if pinned { pinned_count } else { ids.len() };
        ids.insert(index, note_id);
        if let Some(note) = self.note_mut(note_id) {
            note.group_id = group;
        }
        for (index, id) in ids.into_iter().enumerate() {
            if let Some(note) = self.note_mut(id) {
                note.order = index as i64;
            }
        }
        if old_group != group {
            let old_ids: Vec<u64> = self
                .notes_in_group(old_group)
                .into_iter()
                .map(|n| n.id)
                .collect();
            for (index, id) in old_ids.into_iter().enumerate() {
                if let Some(note) = self.note_mut(id) {
                    note.order = index as i64;
                }
            }
        }
        true
    }

    /// Notes directly inside one group (or ungrouped when group is None), in sidebar order.
    pub fn notes_in_group(&self, group: Option<u64>) -> Vec<&Note> {
        self.notes_in_sidebar_order()
            .into_iter()
            .filter(|n| n.group_id == group)
            .collect()
    }

    // ----- groups (pages, to-dos, alarms) ------------------------------------

    fn groups_ref(&self, kind: GroupKind) -> &Vec<Group> {
        match kind {
            GroupKind::Pages => &self.groups,
            GroupKind::Todos => &self.todo_groups,
            GroupKind::Alarms => &self.alarm_groups,
        }
    }

    fn groups_mut(&mut self, kind: GroupKind) -> &mut Vec<Group> {
        match kind {
            GroupKind::Pages => &mut self.groups,
            GroupKind::Todos => &mut self.todo_groups,
            GroupKind::Alarms => &mut self.alarm_groups,
        }
    }

    pub fn groups_of(&self, kind: GroupKind) -> &[Group] {
        self.groups_ref(kind)
    }

    pub fn group(&self, kind: GroupKind, id: u64) -> Option<&Group> {
        self.groups_ref(kind).iter().find(|g| g.id == id)
    }

    pub fn add_group(&mut self, kind: GroupKind, now_ms: i64, name: impl Into<String>) -> u64 {
        let id = self.alloc_id();
        let name = name.into().trim().to_string();
        self.groups_mut(kind).push(Group {
            id,
            name: if name.is_empty() {
                "Group".to_string()
            } else {
                name
            },
            collapsed: false,
            created_ms: now_ms,
        });
        id
    }

    pub fn rename_group(&mut self, kind: GroupKind, id: u64, name: &str) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return false;
        }
        match self.groups_mut(kind).iter_mut().find(|g| g.id == id) {
            Some(group) if group.name != trimmed => {
                group.name = trimmed.to_string();
                true
            }
            _ => false,
        }
    }

    /// Deletes a group; items in it are kept and become ungrouped.
    pub fn delete_group(&mut self, kind: GroupKind, id: u64) -> bool {
        let Some(index) = self.groups_ref(kind).iter().position(|g| g.id == id) else {
            return false;
        };
        self.groups_mut(kind).remove(index);
        match kind {
            GroupKind::Pages => {
                for note in &mut self.notes {
                    if note.group_id == Some(id) {
                        note.group_id = None;
                    }
                }
            }
            GroupKind::Todos => {
                for todo in &mut self.todos {
                    if todo.group_id == Some(id) {
                        todo.group_id = None;
                    }
                }
            }
            GroupKind::Alarms => {
                for alarm in &mut self.alarms {
                    if alarm.group_id == Some(id) {
                        alarm.group_id = None;
                    }
                }
            }
        }
        true
    }

    pub fn set_group_collapsed(&mut self, kind: GroupKind, id: u64, collapsed: bool) -> bool {
        match self.groups_mut(kind).iter_mut().find(|g| g.id == id) {
            Some(group) if group.collapsed != collapsed => {
                group.collapsed = collapsed;
                true
            }
            _ => false,
        }
    }

    /// Moves a group up (-1) or down (+1) among groups of its kind. Returns false at the ends.
    pub fn move_group(&mut self, kind: GroupKind, id: u64, delta: i32) -> bool {
        let groups = self.groups_mut(kind);
        let Some(index) = groups.iter().position(|g| g.id == id) else {
            return false;
        };
        let target = index as isize + delta as isize;
        if target < 0 || target >= groups.len() as isize {
            return false;
        }
        groups.swap(index, target as usize);
        true
    }

    /// Moves group `id` before or after `target_id` among groups of the same kind.
    pub fn reorder_group_relative(
        &mut self,
        kind: GroupKind,
        id: u64,
        target_id: u64,
        after: bool,
    ) -> bool {
        if id == target_id {
            return false;
        }
        let groups = self.groups_mut(kind);
        let Some(from) = groups.iter().position(|g| g.id == id) else {
            return false;
        };
        if !groups.iter().any(|g| g.id == target_id) {
            return false;
        }
        let moved = groups.remove(from);
        let Some(mut index) = groups.iter().position(|g| g.id == target_id) else {
            return false;
        };
        if after {
            index += 1;
        }
        groups.insert(index, moved);
        true
    }

    /// Page-group wrapper for drag-and-drop group reordering.
    pub fn reorder_page_group_relative(&mut self, id: u64, target_id: u64, after: bool) -> bool {
        self.reorder_group_relative(GroupKind::Pages, id, target_id, after)
    }

    // ----- page groups -----------------------------------------------------

    pub fn page_group(&self, id: u64) -> Option<&Group> {
        self.group(GroupKind::Pages, id)
    }

    pub fn add_page_group(&mut self, now_ms: i64, name: impl Into<String>) -> u64 {
        self.add_group(GroupKind::Pages, now_ms, name)
    }

    pub fn rename_page_group(&mut self, id: u64, name: &str) -> bool {
        self.rename_group(GroupKind::Pages, id, name)
    }

    pub fn delete_page_group(&mut self, id: u64) -> bool {
        self.delete_group(GroupKind::Pages, id)
    }

    pub fn set_page_group_collapsed(&mut self, id: u64, collapsed: bool) -> bool {
        self.set_group_collapsed(GroupKind::Pages, id, collapsed)
    }

    pub fn move_page_group(&mut self, id: u64, delta: i32) -> bool {
        self.move_group(GroupKind::Pages, id, delta)
    }

    /// Moves a note into a group (or out when group is None). Returns true only if it changed.
    pub fn move_note_to_group(&mut self, note_id: u64, group: Option<u64>) -> bool {
        if let Some(group_id) = group
            && self.page_group(group_id).is_none()
        {
            return false;
        }
        match self.note_mut(note_id) {
            Some(note) if note.group_id != group => {
                note.group_id = group;
                note.order = 0;
                true
            }
            _ => false,
        }
    }

    pub fn pinned_count(&self) -> usize {
        self.notes
            .iter()
            .filter(|n| n.pinned && !n.is_trashed())
            .count()
    }

    pub fn trashed_notes(&self) -> Vec<&Note> {
        let mut out: Vec<&Note> = self.notes.iter().filter(|n| n.is_trashed()).collect();
        out.sort_by(|a, b| {
            b.trashed_ms
                .cmp(&a.trashed_ms)
                .then(b.updated_ms.cmp(&a.updated_ms))
                .then(a.id.cmp(&b.id))
        });
        out
    }

    pub fn trashed_count(&self) -> usize {
        self.notes.iter().filter(|n| n.is_trashed()).count()
    }

    /// Moves a page to Trash without destroying it. Returns the updated page when it changed.
    pub fn trash_note(&mut self, id: u64, now_ms: i64, by: Option<&str>) -> Option<Note> {
        let note = self.note_mut(id)?;
        if note.trashed_ms.is_some() {
            return None;
        }
        note.trashed_ms = Some(now_ms);
        note.trashed_by = by.map(str::to_string).filter(|s| !s.trim().is_empty());
        note.updated_ms = now_ms;
        Some(note.clone())
    }

    /// Restores a page from Trash, preserving its group (or moving to Ungrouped if gone).
    pub fn restore_note(&mut self, id: u64, now_ms: i64) -> bool {
        let Some(current) = self.note(id) else {
            return false;
        };
        if current.trashed_ms.is_none() {
            return false;
        }
        let group = current
            .group_id
            .filter(|gid| self.page_group(*gid).is_some());
        if let Some(note) = self.note_mut(id) {
            note.trashed_ms = None;
            note.trashed_by = None;
            note.group_id = group;
            note.updated_ms = now_ms;
        }
        true
    }

    /// Permanently removes every trashed page; returns how many were removed.
    pub fn empty_trash(&mut self) -> usize {
        let before = self.notes.len();
        self.notes.retain(|n| !n.is_trashed());
        before - self.notes.len()
    }

    /// Permanently removes trashed pages older than the retention window; returns their ids.
    pub fn purge_trash_older_than(&mut self, cutoff_ms: i64) -> Vec<u64> {
        let removed: Vec<u64> = self
            .notes
            .iter()
            .filter(|n| n.trashed_ms.is_some_and(|at| at <= cutoff_ms))
            .map(|n| n.id)
            .collect();
        if !removed.is_empty() {
            self.notes.retain(|n| !removed.contains(&n.id));
        }
        removed
    }

    /// Computes the next due instant for a repeating task, preserving local time-of-day.
    pub fn next_repeat_due(repeat: &TodoRepeat, due_ms: i64) -> i64 {
        use chrono::{Duration as ChronoDuration, Local, NaiveDateTime, TimeZone};
        let local = Local
            .timestamp_millis_opt(due_ms)
            .earliest()
            .unwrap_or_else(|| Local.timestamp_millis_opt(0).earliest().unwrap());
        let naive = local.naive_local();
        let date = naive.date();
        let time = naive.time();
        let next_date = match repeat {
            TodoRepeat::Daily => date + ChronoDuration::days(1),
            TodoRepeat::Weekdays => {
                let mut d = date + ChronoDuration::days(1);
                while matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
                    d += ChronoDuration::days(1);
                }
                d
            }
            TodoRepeat::Weekly { days } => {
                let mask = days & 0x7f;
                let mut d = date + ChronoDuration::days(1);
                if mask == 0 {
                    date + ChronoDuration::days(7)
                } else {
                    for _ in 0..7 {
                        let idx = d.weekday().num_days_from_monday() as u8;
                        if mask & (1 << idx) != 0 {
                            break;
                        }
                        d += ChronoDuration::days(1);
                    }
                    d
                }
            }
            TodoRepeat::Monthly => add_months_clamped(date, 1),
            TodoRepeat::Yearly => add_months_clamped(date, 12),
        };
        let next_naive = NaiveDateTime::new(next_date, time);
        Local
            .from_local_datetime(&next_naive)
            .earliest()
            .or_else(|| {
                Local
                    .from_local_datetime(&(next_naive + ChronoDuration::hours(1)))
                    .earliest()
            })
            .map(|dt| dt.timestamp_millis())
            .unwrap_or(due_ms + 86_400_000)
    }

    /// Marks a to-do complete or active. Completing a repeating task spawns one next occurrence;
    /// returns the spawned to-do id when one was created.
    pub fn set_todo_done(&mut self, id: u64, done: bool, now_ms: i64) -> Option<u64> {
        let snapshot = self.todo(id)?.clone();
        let was_done = snapshot.done;
        if was_done == done {
            return None;
        }
        if let Some(todo) = self.todo_mut(id) {
            todo.done = done;
            todo.completed_ms = done.then_some(now_ms);
            if done {
                crate::reminders::clear_on_complete(todo);
            }
        }
        if !done || snapshot.repeat.is_none() {
            return None;
        }
        let repeat = snapshot.repeat.clone().unwrap();
        let base_due = snapshot
            .due_ms
            .or(snapshot.occurrence_due_ms)
            .unwrap_or(now_ms);
        let next_due = Store::next_repeat_due(&repeat, base_due);
        let series_id = snapshot
            .series_id
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        if let Some(todo) = self.todo_mut(id) {
            todo.series_id = Some(series_id.clone());
            if todo.occurrence_due_ms.is_none() {
                todo.occurrence_due_ms = Some(base_due);
            }
        }
        let next_remind = snapshot.reminder_offset_min.and_then(|offset| {
            if snapshot.remind_ms.is_some() {
                Some(next_due - offset as i64 * 60_000)
            } else {
                None
            }
        });
        let new_id = self.alloc_id();
        self.todos.push(Todo {
            id: new_id,
            title: snapshot.title,
            done: false,
            priority: snapshot.priority,
            created_ms: now_ms,
            completed_ms: None,
            group_id: snapshot.group_id,
            due_ms: Some(next_due),
            remind_ms: next_remind,
            reminder_offset_min: snapshot.reminder_offset_min,
            reminded_for_ms: None,
            repeat: Some(repeat),
            series_id: Some(series_id),
            occurrence_due_ms: Some(next_due),
        });
        Some(new_id)
    }

    // ----- to-dos ----------------------------------------------------------

    pub fn todo(&self, id: u64) -> Option<&Todo> {
        self.todos.iter().find(|t| t.id == id)
    }

    pub fn todo_mut(&mut self, id: u64) -> Option<&mut Todo> {
        self.todos.iter_mut().find(|t| t.id == id)
    }

    /// Adds an active to-do with the default priority (Medium).
    pub fn add_todo(&mut self, title: impl Into<String>, now_ms: i64) -> u64 {
        self.add_todo_with_priority(title, Priority::Medium, now_ms)
    }

    /// Adds an active to-do with an explicit priority.
    pub fn add_todo_with_priority(
        &mut self,
        title: impl Into<String>,
        priority: Priority,
        now_ms: i64,
    ) -> u64 {
        let id = self.alloc_id();
        self.todos.push(Todo {
            id,
            title: title.into(),
            done: false,
            priority,
            created_ms: now_ms,
            completed_ms: None,
            group_id: None,
            due_ms: None,
            remind_ms: None,
            reminder_offset_min: None,
            reminded_for_ms: None,
            repeat: None,
            series_id: None,
            occurrence_due_ms: None,
        });
        id
    }

    /// Cycles a to-do's priority (Low → Medium → High → Critical → Low).
    pub fn cycle_todo_priority(&mut self, id: u64) -> Option<Priority> {
        let todo = self.todo_mut(id)?;
        todo.priority = todo.priority.next();
        Some(todo.priority)
    }

    pub fn delete_todo(&mut self, id: u64) -> Option<Todo> {
        let idx = self.todos.iter().position(|t| t.id == id)?;
        Some(self.todos.remove(idx))
    }

    pub fn toggle_todo(&mut self, id: u64, now_ms: i64) -> bool {
        let Some(done) = self.todo(id).map(|t| !t.done) else {
            return false;
        };
        self.set_todo_done(id, done, now_ms);
        done
    }

    /// Removes every completed to-do; returns how many were removed.
    /// Moves a to-do into a to-do group (or out when group is None). Returns true only if changed.
    pub fn move_todo_to_group(&mut self, todo_id: u64, group: Option<u64>) -> bool {
        if let Some(group_id) = group
            && !self.todo_groups.iter().any(|g| g.id == group_id)
        {
            return false;
        }
        match self.todo_mut(todo_id) {
            Some(todo) if todo.group_id != group => {
                todo.group_id = group;
                true
            }
            _ => false,
        }
    }

    pub fn clear_completed(&mut self) -> usize {
        let before = self.todos.len();
        self.todos.retain(|t| !t.done);
        before - self.todos.len()
    }

    pub fn active_todo_count(&self) -> usize {
        self.todos.iter().filter(|t| !t.done).count()
    }

    pub fn completed_todo_count(&self) -> usize {
        self.todos.iter().filter(|t| t.done).count()
    }

    // ----- alarms ----------------------------------------------------------

    pub fn alarm(&self, id: u64) -> Option<&Alarm> {
        self.alarms.iter().find(|a| a.id == id)
    }

    pub fn alarm_mut(&mut self, id: u64) -> Option<&mut Alarm> {
        self.alarms.iter_mut().find(|a| a.id == id)
    }

    pub fn add_alarm(&mut self, now_ms: i64, alarm: Alarm) -> u64 {
        let id = self.alloc_id();
        self.alarms.push(Alarm {
            id,
            created_ms: now_ms,
            snooze_until_ms: None,
            ..alarm
        });
        id
    }

    pub fn delete_alarm(&mut self, id: u64) -> Option<Alarm> {
        let idx = self.alarms.iter().position(|a| a.id == id)?;
        Some(self.alarms.remove(idx))
    }

    /// Moves an alarm into an alarm group (or out when group is None). Returns true only if changed.
    pub fn move_alarm_to_group(&mut self, alarm_id: u64, group: Option<u64>) -> bool {
        if let Some(group_id) = group
            && !self.alarm_groups.iter().any(|g| g.id == group_id)
        {
            return false;
        }
        match self.alarm_mut(alarm_id) {
            Some(alarm) if alarm.group_id != group => {
                alarm.group_id = group;
                true
            }
            _ => false,
        }
    }

    /// Enables or disables an alarm. Disabling clears any pending snooze.
    pub fn set_alarm_enabled(&mut self, id: u64, enabled: bool) {
        if let Some(alarm) = self.alarm_mut(id) {
            alarm.enabled = enabled;
            if !enabled {
                alarm.snooze_until_ms = None;
            }
        }
    }

    // ----- calendar events --------------------------------------------------

    pub fn event(&self, id: u64) -> Option<&CalendarEvent> {
        self.events.iter().find(|event| event.id == id)
    }

    pub fn event_mut(&mut self, id: u64) -> Option<&mut CalendarEvent> {
        self.events.iter_mut().find(|event| event.id == id)
    }

    pub fn add_event(&mut self, event: CalendarEvent) -> u64 {
        let id = self.alloc_id();
        self.events.push(CalendarEvent { id, ..event });
        id
    }

    pub fn delete_event(&mut self, id: u64) -> Option<CalendarEvent> {
        let index = self.events.iter().position(|event| event.id == id)?;
        Some(self.events.remove(index))
    }
}

/// Which to-dos the list shows. Completing an active to-do removes it from the Active list and
/// moves it to Completed; un-completing a completed to-do moves it back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TodoFilter {
    #[default]
    Active,
    Completed,
}

impl TodoFilter {
    pub fn label(self) -> &'static str {
        match self {
            TodoFilter::Active => "Active",
            TodoFilter::Completed => "Completed",
        }
    }

    pub fn matches(self, done: bool) -> bool {
        match self {
            TodoFilter::Active => !done,
            TodoFilter::Completed => done,
        }
    }
}

// ----- formatting helpers ----------------------------------------------------

fn add_months_clamped(date: NaiveDate, months: i32) -> NaiveDate {
    let total = date.year() * 12 + (date.month0() as i32) + months;
    let year = total.div_euclid(12);
    let month0 = total.rem_euclid(12) as u32;
    let month = month0 + 1;
    let last = days_in_month(year, month);
    NaiveDate::from_ymd_opt(year, month, date.day().min(last)).unwrap_or(date)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(28)
}

/// Converts a local date at 00:00 to Unix milliseconds (DST-safe via alarm::resolve_local).
pub fn local_midnight_ms(date: NaiveDate) -> i64 {
    local_datetime_ms(date, 0, 0)
}

/// Converts a local wall-clock date/time to Unix milliseconds.
pub fn local_datetime_ms(date: NaiveDate, hour: u8, minute: u8) -> i64 {
    let naive = date.and_hms_opt(hour.min(23) as u32, minute.min(59) as u32, 0);
    let Some(naive) = naive else {
        return 0;
    };
    crate::alarm::resolve_local(&Local, naive).unwrap_or_else(|| {
        Local
            .from_local_datetime(&naive)
            .single()
            .map(|dt| dt.timestamp_millis())
            .unwrap_or(0)
    })
}

/// Local calendar date for a Unix-millisecond instant.
pub fn local_date_of(ms: i64) -> NaiveDate {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.date_naive())
        .unwrap_or_else(|| Local::now().date_naive())
}

pub fn format_time_hm(hour: u8, minute: u8) -> String {
    format!("{:02}:{:02}", hour.min(23), minute.min(59))
}

/// Local noon-ish anchor used for deterministic demo snapshots. Uses the real local time zone.
pub fn demo_now_ms() -> i64 {
    let date = chrono::NaiveDate::from_ymd_opt(2026, 12, 25).unwrap_or_default();
    let naive = date.and_hms_opt(8, 30, 30).unwrap_or_default();
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

pub fn current_unix_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// "just now", "4 min ago", "3 hr ago", "2 days ago", then "Dec 18" / "Dec 18, 2025".
pub fn format_updated(updated_ms: i64, now_ms: i64) -> String {
    let diff = (now_ms - updated_ms).max(0);
    let min = 60_000;
    let hour = 60 * min;
    let day = 24 * hour;
    if diff < min {
        return "just now".into();
    }
    if diff < hour {
        return format!("{} min ago", diff / min);
    }
    if diff < day {
        return format!("{} hr ago", diff / hour);
    }
    if diff < 7 * day {
        let d = diff / day;
        return if d == 1 {
            "yesterday".into()
        } else {
            format!("{d} days ago")
        };
    }
    let Some(dt) = Local.timestamp_millis_opt(updated_ms).single() else {
        return "a while ago".into();
    };
    let month = month_name(dt.month());
    let now_year = Local
        .timestamp_millis_opt(now_ms)
        .single()
        .map(|d| d.year());
    if now_year == Some(dt.year()) {
        format!("{} {}", month, dt.day())
    } else {
        format!("{} {}, {}", month, dt.day(), dt.year())
    }
}

pub fn month_name(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => "—",
    }
}

/// Live countdown for an upcoming instant. Under an hour it includes seconds ("in 45s",
/// "in 14m 05s") so the text ticks every second; longer waits show hours/minutes ("in 3h 12m")
/// or days/hours ("in 2d 3h").
pub fn format_countdown(due_ms: i64, now_ms: i64) -> String {
    let diff = due_ms - now_ms;
    if diff <= 0 {
        return "now".into();
    }
    let sec = diff / 1000;
    if sec < 60 {
        return format!("in {}s", sec.max(1));
    }
    let min = sec / 60;
    if min < 60 {
        let rem = sec % 60;
        return if rem == 0 {
            format!("in {min}m")
        } else {
            format!("in {min}m {rem:02}s")
        };
    }
    let hour = min / 60;
    if hour < 24 {
        let rem = min % 60;
        return if rem == 0 {
            format!("in {hour}h")
        } else {
            format!("in {hour}h {rem:02}m")
        };
    }
    let day = hour / 24;
    let rem = hour % 24;
    if rem == 0 {
        format!("in {day}d")
    } else {
        format!("in {day}d {rem}h")
    }
}

/// Long form of an upcoming local time: "Today, 09:30", "Tomorrow, 14:15", "Mon, 07:15", "Dec 28, 08:00".
pub fn format_due(due_ms: i64, now_ms: i64) -> String {
    let (Some(due), Some(now)) = (
        Local.timestamp_millis_opt(due_ms).single(),
        Local.timestamp_millis_opt(now_ms).single(),
    ) else {
        return "soon".into();
    };
    let clock = format_time_hm(due.hour() as u8, due.minute() as u8);
    let days = (due.date_naive() - now.date_naive()).num_days();
    if days == 0 {
        format!("Today, {clock}")
    } else if days == 1 {
        format!("Tomorrow, {clock}")
    } else if (2..=6).contains(&days) {
        format!("{}, {clock}", short_day(due.weekday()))
    } else if due.year() != now.year() {
        format!(
            "{} {}, {}, {clock}",
            month_name(due.month()),
            due.day(),
            due.year()
        )
    } else {
        format!("{} {}, {clock}", month_name(due.month()), due.day())
    }
}

/// Short human date for the date picker and alarm hints: `Fri, Dec 25, 2026`.
pub fn format_date_medium(date: NaiveDate) -> String {
    format!(
        "{}, {} {}, {}",
        short_day(date.weekday()),
        month_name(date.month()),
        date.day(),
        date.year()
    )
}

/// Full weekday date for accessible labels: `Friday, December 25, 2026`.
pub fn format_date_long(date: NaiveDate) -> String {
    format!(
        "{}, {} {}, {}",
        long_day(date.weekday()),
        long_month_name(date.month()),
        date.day(),
        date.year()
    )
}

pub fn long_day(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

pub fn long_month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "—",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_store_starts_with_one_welcome_page_and_no_demo_data() {
        let s = Store::fresh(demo_now_ms());
        assert_eq!(s.notes.len(), 1);
        assert_eq!(s.notes[0].title, "Welcome to Sol");
        assert!(s.notes[0].pinned);
        assert!(
            s.todos.is_empty(),
            "fresh installs should not ship demo to-dos"
        );
        assert!(
            s.alarms.is_empty(),
            "fresh installs should not ship demo alarms"
        );
        assert_eq!(s.next_id, 2);
        let mut copy = s.clone();
        assert!(!copy.repair(), "fresh store must already be valid");
    }

    #[test]
    fn seeded_store_has_content_for_every_area_and_all_priorities() {
        let s = Store::seeded(demo_now_ms());
        assert!(s.notes.len() >= 4);
        assert!(s.todos.len() >= 5);
        assert!(s.alarms.len() >= 4);
        for p in Priority::ALL {
            assert!(
                s.alarms.iter().any(|a| a.priority == p),
                "missing priority {p:?}"
            );
        }
        assert!(s.notes.iter().any(|n| n.pinned));
        assert!(s.todos.iter().any(|t| t.done) && s.todos.iter().any(|t| !t.done));
        let mut copy = s.clone();
        assert!(!copy.repair(), "seeded store must already be valid");
    }

    #[test]
    fn repeat_mask_labels_and_toggling() {
        assert_eq!(Repeat::NONE.label(), "Once");
        assert_eq!(Repeat(Repeat::ALL_DAYS).label(), "Every day");
        assert_eq!(Repeat(Repeat::WEEKDAYS).label(), "Weekdays");
        assert_eq!(Repeat(Repeat::WEEKEND).label(), "Weekends");
        let mwf = Repeat(0)
            .with(Weekday::Mon, true)
            .with(Weekday::Wed, true)
            .with(Weekday::Fri, true);
        assert_eq!(mwf.label(), "Mon, Wed, Fri");
        assert_eq!(mwf.toggle(Weekday::Wed).label(), "Mon, Fri");
        assert!(mwf.has(Weekday::Fri) && !mwf.has(Weekday::Sun));
        assert!(mwf.days().len() == 3);
        assert!(Repeat(0xFF).with(Weekday::Mon, false).0 & !Repeat::ALL_DAYS == 0);
    }

    #[test]
    fn notes_order_pins_first_then_recent() {
        let mut s = Store::empty();
        let a = s.add_note(100, "Old", "");
        let b = s.add_note(200, "New", "");
        let c = s.add_note(50, "Pinned", "");
        s.note_mut(c).unwrap().pinned = true;
        let ids: Vec<u64> = s.notes_in_sidebar_order().iter().map(|n| n.id).collect();
        assert_eq!(ids, vec![c, b, a]);
        assert_eq!(s.notes_in_sidebar_order()[0].title, "Pinned");
    }

    #[test]
    fn note_and_todo_crud() {
        let mut s = Store::empty();
        let n = s.add_note(10, "Title", "Body");
        assert_eq!(s.note(n).unwrap().title, "Title");
        s.note_mut(n).unwrap().title = "Renamed".into();
        assert_eq!(s.note(n).unwrap().title, "Renamed");
        assert_eq!(s.delete_note(n).unwrap().title, "Renamed");
        assert!(s.note(n).is_none());

        let t1 = s.add_todo("One", 10);
        let t2 = s.add_todo("Two", 20);
        assert_eq!(s.active_todo_count(), 2);
        assert!(s.toggle_todo(t1, 30));
        assert_eq!(s.todo(t1).unwrap().completed_ms, Some(30));
        assert_eq!((s.active_todo_count(), s.completed_todo_count()), (1, 1));
        assert!(!s.toggle_todo(t1, 40));
        assert_eq!(s.todo(t1).unwrap().completed_ms, None);
        s.toggle_todo(t2, 50);
        assert_eq!(s.clear_completed(), 1);
        assert_eq!(s.todos.len(), 1);
        assert!(s.delete_todo(t1).is_some());
        assert!(s.todos.is_empty());
    }

    #[test]
    fn ids_keep_increasing_across_types() {
        let mut s = Store::empty();
        let n = s.add_note(0, "n", "");
        let t = s.add_todo("t", 0);
        let a = s.add_alarm(
            0,
            Alarm {
                id: 0,
                label: "a".into(),
                hour: 8,
                minute: 0,
                priority: Priority::Low,
                repeat: Repeat::NONE,
                once_date: None,
                monthly_day: None,
                enabled: true,
                snooze_until_ms: None,
                created_ms: 0,
                group_id: None,
            },
        );
        assert!(n < t && t < a);
        s.next_id = 1;
        s.repair();
        assert!(s.alloc_id() > a);
    }

    #[test]
    fn repair_clamps_and_removes_invalid_entries() {
        let mut s = Store::seeded(demo_now_ms());
        s.next_id = 0;
        s.settings.volume = 250;
        s.alarms[0].hour = 42;
        s.alarms[1].repeat = Repeat(0xFF);
        assert!(s.repair());
        assert!(s.next_id > 5);
        assert_eq!(s.settings.volume, 100);
        assert!(s.alarms.iter().all(|a| a.hour < 24));
        assert_eq!(s.alarms[0].repeat.0, Repeat::ALL_DAYS);
        assert_eq!(s.notes.len(), 5);
    }

    #[test]
    fn page_groups_create_rename_move_collapse_and_delete_keeps_pages() {
        let mut s = Store::seeded(demo_now_ms());
        let work = s.add_page_group(1000, "  Work  ");
        let personal = s.add_page_group(1001, "Personal");
        assert_eq!(s.page_group(work).unwrap().name, "Work");
        assert_eq!(s.page_group(personal).unwrap().name, "Personal");
        assert!(!s.page_group(work).unwrap().collapsed);

        // Move pages in and out; invalid groups are rejected; no-op moves report false.
        assert!(s.move_note_to_group(2, Some(work)));
        assert!(!s.move_note_to_group(2, Some(work)));
        assert!(!s.move_note_to_group(2, Some(999_999)));
        assert!(s.move_note_to_group(4, Some(personal)));
        assert_eq!(
            s.notes_in_group(Some(work))
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![2]
        );
        assert_eq!(
            s.notes_in_group(Some(personal))
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![4]
        );
        assert_eq!(s.notes_in_group(None).len(), 3);

        // Rename (trimmed; empty names rejected), collapse, expand.
        assert!(s.rename_page_group(work, "  Projects  "));
        assert_eq!(s.page_group(work).unwrap().name, "Projects");
        assert!(!s.rename_page_group(work, "   "));
        assert!(!s.rename_page_group(work, "Projects"));
        assert!(s.set_page_group_collapsed(work, true));
        assert!(s.page_group(work).unwrap().collapsed);
        assert!(!s.set_page_group_collapsed(work, true));
        assert!(s.set_page_group_collapsed(work, false));

        // Round-trips through JSON (groups, notes' group ids, collapsed state).
        let json = serde_json::to_string(&s).unwrap();
        let loaded: Store = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, s);

        // Deleting a group keeps its pages and makes them ungrouped.
        assert!(s.delete_page_group(work));
        assert!(s.page_group(work).is_none());
        assert_eq!(s.note(2).unwrap().group_id, None);
        assert_eq!(s.notes.len(), 5, "pages are never deleted with a group");
        assert!(!s.delete_page_group(work));
    }

    #[test]
    fn groups_and_pages_reorder_and_persist_their_manual_order() {
        let mut s = Store::empty();
        let one = s.add_page_group(0, "One");
        let two = s.add_page_group(0, "Two");
        let three = s.add_page_group(0, "Three");
        assert!(s.move_page_group(two, -1));
        assert_eq!(
            s.groups.iter().map(|g| g.id).collect::<Vec<_>>(),
            vec![two, one, three]
        );
        assert!(!s.move_page_group(two, -1));
        assert!(s.move_page_group(one, 1));
        assert_eq!(
            s.groups.iter().map(|g| g.id).collect::<Vec<_>>(),
            vec![two, three, one]
        );
        assert!(!s.move_page_group(one, 1));

        // Three pages moved into group one (newest edited first until reordered).
        let a = s.add_note(10, "A", "");
        let b = s.add_note(20, "B", "");
        let c = s.add_note(30, "C", "");
        for id in [a, b, c] {
            assert!(s.move_note_to_group(id, Some(one)));
        }
        let ids = |s: &Store| {
            s.notes_in_group(Some(one))
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&s), vec![c, b, a]);
        assert!(!s.can_move_note(c, -1));
        assert!(s.can_move_note(c, 1));
        assert!(s.move_note_in_group(a, -1));
        assert_eq!(ids(&s), vec![c, a, b]);
        assert_eq!(s.note(c).unwrap().order, 0);
        assert_eq!(s.note(a).unwrap().order, 1);
        assert_eq!(s.note(b).unwrap().order, 2);
        assert!(s.move_note_in_group(c, 1));
        assert_eq!(ids(&s), vec![a, c, b]);

        // Reordering does not touch updated_ms and survives JSON round-trip.
        let updated_before = s.note(a).unwrap().updated_ms;
        s.note_mut(a).unwrap().pinned = true;
        assert!(!s.move_note_in_group(a, 1)); // pinned boundary: blocked
        // (a is pinned and alone at the top; moving it down crosses to unpinned => no-op)
        assert_eq!(ids(&s), vec![a, c, b]);
        assert_eq!(s.note(a).unwrap().updated_ms, updated_before);
        // Unpinned pages still swap freely.
        assert!(s.move_note_in_group(b, -1));
        assert_eq!(ids(&s), vec![a, b, c]);

        let json = serde_json::to_string(&s).unwrap();
        let loaded: Store = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, s);
        assert_eq!(
            loaded
                .notes_in_group(Some(one))
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, b, c]
        );
        assert_eq!(
            loaded.groups.iter().map(|g| g.id).collect::<Vec<_>>(),
            vec![two, three, one]
        );

        // Old notes without an order field default to 0.
        let old =
            r#"{"id":9,"title":"Old","body":"","pinned":false,"created_ms":0,"updated_ms":0}"#;
        let note: Note = serde_json::from_str(old).unwrap();
        assert_eq!(note.order, 0);
        assert_eq!(note.group_id, None);
    }

    #[test]
    fn old_stores_load_without_groups_and_repair_fixes_orphans() {
        // Files written before page groups existed have no groups array and no note group_id.
        let old = r#"{"schema":1,"next_id":2,"notes":[{"id":1,"title":"Old","body":"","pinned":false,"created_ms":0,"updated_ms":0}],"todos":[],"alarms":[],"settings":{"theme":"dark","volume":50,"muted":false}}"#;
        let mut store: Store = serde_json::from_str(old).expect("old store parses");
        assert!(store.groups.is_empty());
        assert_eq!(store.notes[0].group_id, None);
        assert!(!store.repair());

        // Repair deduplicates group ids, fixes empty names and clears orphaned note references.
        let mut s = Store::empty();
        let gid = s.add_page_group(0, "   ");
        let page = s.add_note(0, "Page", "");
        s.note_mut(page).unwrap().group_id = Some(999_999);
        s.groups.push(PageGroup {
            id: gid,
            name: "Duplicate".into(),
            collapsed: false,
            created_ms: 0,
        });
        assert!(s.repair());
        assert_eq!(s.groups.len(), 1);
        assert_eq!(s.groups[0].name, "Group");
        assert_eq!(s.note(page).unwrap().group_id, None);
        assert!(s.next_id > gid);
    }

    #[test]
    fn alarm_enable_toggle_clears_snooze() {
        let mut s = Store::empty();
        let id = s.add_alarm(
            0,
            Alarm {
                id: 0,
                label: "x".into(),
                hour: 8,
                minute: 0,
                priority: Priority::High,
                repeat: Repeat(Repeat::ALL_DAYS),
                once_date: None,
                monthly_day: None,
                enabled: true,
                snooze_until_ms: None,
                created_ms: 0,
                group_id: None,
            },
        );
        s.alarm_mut(id).unwrap().snooze_until_ms = Some(1234);
        s.set_alarm_enabled(id, false);
        assert_eq!(s.alarm(id).unwrap().snooze_until_ms, None);
        s.set_alarm_enabled(id, true);
        assert!(s.alarm(id).unwrap().enabled);
    }

    #[test]
    fn once_date_round_trips_and_old_alarm_json_defaults_to_none() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let mut store = Store::empty();
        let id = store.add_alarm(
            0,
            Alarm {
                id: 0,
                label: "Dentist".into(),
                hour: 9,
                minute: 30,
                priority: Priority::High,
                repeat: Repeat::NONE,
                once_date: Some(date),
                monthly_day: None,
                enabled: true,
                snooze_until_ms: None,
                created_ms: 0,
                group_id: None,
            },
        );
        let json = serde_json::to_string(&store).unwrap();
        assert!(
            json.contains("2026-12-28"),
            "NaiveDate serializes as an ISO date: {json}"
        );
        let back: Store = serde_json::from_str(&json).unwrap();
        assert_eq!(back.alarm(id).unwrap().once_date, Some(date));
        // Alarm JSON written before once_date existed still parses (field defaults to None).
        let old = r#"{"schema":1,"next_id":2,"notes":[],"todos":[],"alarms":[{"id":1,"label":"Old","hour":7,"minute":0,"priority":"Low","repeat":0,"enabled":true,"snooze_until_ms":null,"created_ms":0}],"settings":{"theme":"dark","volume":70,"muted":false}}"#;
        let store: Store = serde_json::from_str(old).expect("old alarm JSON still parses");
        assert_eq!(store.alarms[0].once_date, None);
        assert_eq!(store.alarms[0].label, "Old");
    }

    #[test]
    fn open_at_startup_and_close_to_tray_default_to_true_and_migrate_old_settings() {
        assert!(Settings::default().open_at_startup);
        assert!(Settings::default().close_to_tray);
        assert!(Settings::default().auto_update);
        assert!(Store::empty().settings.open_at_startup);
        assert!(Store::empty().settings.close_to_tray);
        // A store written before the startup preference existed still loads, defaulting to on.
        let old = r#"{"schema":1,"next_id":6,"notes":[],"todos":[],"alarms":[],"settings":{"theme":"light","volume":40,"muted":true}}"#;
        let store: Store = serde_json::from_str(old).expect("old store parses");
        assert_eq!(store.settings.theme, ThemePref::Light);
        assert_eq!(store.settings.volume, 40);
        assert!(store.settings.muted);
        assert!(
            store.settings.open_at_startup,
            "missing field defaults to enabled"
        );
        assert!(
            store.settings.close_to_tray,
            "missing close-to-tray field defaults to enabled"
        );
        assert!(
            store.settings.auto_update,
            "missing auto-update field defaults to enabled"
        );
        // Explicitly disabled survives a JSON round-trip.
        let mut store = Store::empty();
        store.settings.open_at_startup = false;
        let json = serde_json::to_string(&store).unwrap();
        assert!(
            !serde_json::from_str::<Store>(&json)
                .unwrap()
                .settings
                .open_at_startup
        );
        store.settings.close_to_tray = false;
        let json = serde_json::to_string(&store).unwrap();
        assert!(
            !serde_json::from_str::<Store>(&json)
                .unwrap()
                .settings
                .close_to_tray
        );
    }

    #[test]
    fn date_formatting_helpers() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        assert_eq!(format_date_medium(d), "Fri, Dec 25, 2026");
        assert_eq!(format_date_long(d), "Friday, December 25, 2026");
        // A due date in a later year includes the year; same-year dates stay compact.
        let now = Local
            .with_ymd_and_hms(2026, 12, 25, 8, 0, 0)
            .single()
            .unwrap();
        let same_year = Local
            .with_ymd_and_hms(2026, 12, 28, 9, 30, 0)
            .single()
            .unwrap();
        let next_year = Local
            .with_ymd_and_hms(2027, 1, 5, 9, 30, 0)
            .single()
            .unwrap();
        assert_eq!(
            format_due(same_year.timestamp_millis(), now.timestamp_millis()),
            "Mon, 09:30"
        );
        assert_eq!(
            format_due(next_year.timestamp_millis(), now.timestamp_millis()),
            "Jan 5, 2027, 09:30"
        );
    }

    #[test]
    fn todo_and_alarm_groups_crud_assign_reorder_and_persist() {
        let mut s = Store::empty();
        let todo_a = s.add_todo("a", 0);
        let todo_b = s.add_todo("b", 0);
        let alarm_a = s.add_alarm(
            0,
            Alarm {
                id: 0,
                label: "Morning".into(),
                hour: 7,
                minute: 0,
                priority: Priority::Medium,
                repeat: Repeat(Repeat::ALL_DAYS),
                once_date: None,
                monthly_day: None,
                enabled: true,
                snooze_until_ms: None,
                created_ms: 0,
                group_id: None,
            },
        );
        let alarm_b = s.add_alarm(
            0,
            Alarm {
                id: 0,
                label: "Night".into(),
                hour: 22,
                minute: 0,
                priority: Priority::Low,
                repeat: Repeat::NONE,
                once_date: None,
                monthly_day: None,
                enabled: false,
                snooze_until_ms: None,
                created_ms: 0,
                group_id: None,
            },
        );
        let work = s.add_group(GroupKind::Todos, 1, "Work");
        let errands = s.add_group(GroupKind::Todos, 2, "Errands");
        let mornings = s.add_group(GroupKind::Alarms, 3, "Mornings");
        let nights = s.add_group(GroupKind::Alarms, 4, "Nights");
        assert_eq!(s.groups_of(GroupKind::Todos).len(), 2);
        assert_eq!(s.groups_of(GroupKind::Alarms).len(), 2);
        // Group ids are globally unique across kinds and items.
        let ids = [
            todo_a, todo_b, alarm_a, alarm_b, work, errands, mornings, nights,
        ];
        let mut uniq = ids.to_vec();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), ids.len());

        assert!(s.rename_group(GroupKind::Todos, work, "Office"));
        assert_eq!(s.group(GroupKind::Todos, work).unwrap().name, "Office");
        assert!(!s.rename_group(GroupKind::Todos, work, "   "));
        assert!(s.move_group(GroupKind::Todos, work, 1));
        assert_eq!(
            s.groups_of(GroupKind::Todos)
                .iter()
                .map(|g| g.id)
                .collect::<Vec<_>>(),
            vec![errands, work]
        );
        assert!(!s.move_group(GroupKind::Todos, work, 1));
        assert!(s.set_group_collapsed(GroupKind::Alarms, mornings, true));
        assert!(s.group(GroupKind::Alarms, mornings).unwrap().collapsed);

        // Assignment validates the target group's kind.
        assert!(!s.move_todo_to_group(todo_a, Some(mornings)));
        assert!(!s.move_alarm_to_group(alarm_a, Some(work)));
        assert!(s.move_todo_to_group(todo_a, Some(work)));
        assert!(s.move_todo_to_group(todo_b, Some(work)));
        assert!(s.move_alarm_to_group(alarm_a, Some(mornings)));
        assert!(s.move_alarm_to_group(alarm_b, Some(nights)));
        assert_eq!(s.todo(todo_a).unwrap().group_id, Some(work));
        assert_eq!(s.alarm(alarm_a).unwrap().group_id, Some(mornings));
        assert!(
            !s.move_todo_to_group(todo_a, Some(work)),
            "no-op returns false"
        );

        let json = serde_json::to_string(&s).unwrap();
        let loaded: Store = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, s);

        // Deleting a group keeps its items and ungroups them; other kinds are untouched.
        assert!(s.delete_group(GroupKind::Todos, work));
        assert_eq!(s.todo(todo_a).unwrap().group_id, None);
        assert_eq!(s.todo(todo_b).unwrap().group_id, None);
        assert!(s.todo(todo_a).is_some() && s.todo(todo_b).is_some());
        assert_eq!(s.alarm(alarm_a).unwrap().group_id, Some(mornings));
        assert!(s.delete_group(GroupKind::Alarms, mornings));
        assert_eq!(s.alarm(alarm_a).unwrap().group_id, None);

        // Repair clears orphaned group references and duplicate ids across kinds.
        s.todo_mut(todo_a).unwrap().group_id = Some(nights);
        s.alarm_mut(alarm_a).unwrap().group_id = Some(999_999);
        s.todo_groups.push(Group {
            id: errands,
            name: "Duplicate".into(),
            collapsed: false,
            created_ms: 0,
        });
        s.todo_groups.push(Group {
            id: 500,
            name: "  ".into(),
            collapsed: false,
            created_ms: 0,
        });
        assert!(s.repair());
        assert_eq!(s.todo(todo_a).unwrap().group_id, None);
        assert_eq!(s.alarm(alarm_a).unwrap().group_id, None);
        assert_eq!(s.todo_groups.len(), 2);
        assert_eq!(s.todo_groups[1].name, "Group");
        assert!(s.next_id > 500);
    }

    #[test]
    fn old_stores_default_todo_and_alarm_groups_to_empty() {
        let old = r#"{"schema":2,"next_id":3,"notes":[],"todos":[{"id":1,"title":"Old todo","done":false,"priority":"Medium","created_ms":0,"completed_ms":null}],"alarms":[{"id":2,"label":"Old alarm","hour":7,"minute":0,"priority":"Low","repeat":0,"enabled":true,"snooze_until_ms":null,"created_ms":0}],"settings":{"theme":"dark","volume":70,"muted":false}}"#;
        let mut store: Store = serde_json::from_str(old).expect("old store parses");
        assert!(store.todo_groups.is_empty());
        assert!(store.alarm_groups.is_empty());
        assert_eq!(store.todos[0].group_id, None);
        assert_eq!(store.alarms[0].group_id, None);
        assert!(!store.repair());
    }

    #[test]
    fn formatting_helpers() {
        let now = 1_000_000_000_000i64;
        let min = 60_000;
        assert_eq!(format_updated(now - 10_000, now), "just now");
        assert_eq!(format_updated(now - 4 * min, now), "4 min ago");
        assert_eq!(format_updated(now - 3 * 60 * min, now), "3 hr ago");
        assert_eq!(format_updated(now - 26 * 60 * min, now), "yesterday");
        assert_eq!(format_updated(now - 3 * 24 * 60 * min, now), "3 days ago");
        assert_eq!(format_countdown(now + 45_000, now), "in 45s");
        assert_eq!(format_countdown(now + 45_000, now + 1_000), "in 44s");
        assert_eq!(format_countdown(now + 59 * min + 30_000, now), "in 59m 30s");
        assert_eq!(
            format_countdown(now + 59 * min + 30_000, now + 1_000),
            "in 59m 29s"
        );
        assert_eq!(format_countdown(now + 14 * min + 5_000, now), "in 14m 05s");
        assert_eq!(format_countdown(now + 14 * min, now), "in 14m");
        assert_eq!(format_countdown(now + 60_000, now), "in 1m");
        assert_eq!(format_countdown(now + 59_999, now), "in 59s");
        assert_eq!(format_countdown(now + 500, now), "in 1s");
        assert_eq!(format_countdown(now + 1_000, now), "in 1s");
        assert_eq!(
            format_countdown(now + 3 * 60 * min + 12 * min, now),
            "in 3h 12m"
        );
        assert_eq!(
            format_countdown(now + 2 * 24 * 60 * min + 3 * 60 * min, now),
            "in 2d 3h"
        );
        assert_eq!(format_countdown(now, now), "now");
        assert_eq!(format_time_hm(7, 5), "07:05");
        assert_eq!(format_time_hm(23, 59), "23:59");
    }

    #[test]
    fn relative_reorder_supports_drag_drop_pages_groups_and_pinned_boundaries() {
        let mut s = Store::empty();
        let work = s.add_page_group(1, "Work");
        let personal = s.add_page_group(2, "Personal");
        let archive = s.add_page_group(3, "Archive");
        let a = s.add_note(10, "A", "");
        let b = s.add_note(11, "B", "");
        let c = s.add_note(12, "C", "");
        let d = s.add_note(13, "D", "");
        for id in [a, b, c] {
            assert!(s.move_note_to_group(id, Some(work)));
        }
        let ids = |s: &Store, group: Option<u64>| {
            s.notes_in_group(group)
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&s, Some(work)), vec![c, b, a]);
        assert!(s.reorder_note_relative(a, c, false));
        assert_eq!(ids(&s, Some(work)), vec![a, c, b]);
        assert!(s.reorder_note_relative(b, a, false));
        assert_eq!(ids(&s, Some(work)), vec![b, a, c]);
        assert!(s.reorder_note_relative(c, a, false));
        assert_eq!(ids(&s, Some(work)), vec![b, c, a]);
        assert!(!s.reorder_note_relative(a, a, true));

        // Dropping onto a group appends at the end of the matching pinned section.
        assert!(s.move_note_to_group_end(d, Some(work)));
        assert_eq!(ids(&s, Some(work)), vec![b, c, a, d]);
        s.note_mut(b).unwrap().pinned = true;
        // Pinned page can't be dropped below unpinned pages; unpinned can't go above pinned.
        assert!(s.reorder_note_relative(d, b, false));
        assert_eq!(ids(&s, Some(work)), vec![b, d, c, a]);
        s.note_mut(c).unwrap().pinned = true;
        assert!(s.reorder_note_relative(c, b, false));
        assert_eq!(ids(&s, Some(work)), vec![c, b, d, a]);

        // Moving a page to another group compacts both groups and supports relative drops.
        assert!(s.move_note_to_group_end(c, Some(personal)));
        assert_eq!(ids(&s, Some(work)), vec![b, d, a]);
        assert_eq!(ids(&s, Some(personal)), vec![c]);
        assert!(s.reorder_note_relative(a, c, true));
        assert_eq!(ids(&s, Some(work)), vec![b, d]);
        assert_eq!(ids(&s, Some(personal)), vec![c, a]);

        // Group drops reorder relative to a target group.
        assert!(s.reorder_page_group_relative(archive, work, false));
        assert_eq!(
            s.groups.iter().map(|g| g.id).collect::<Vec<_>>(),
            vec![archive, work, personal]
        );
        assert!(s.reorder_page_group_relative(archive, personal, true));
        assert_eq!(
            s.groups.iter().map(|g| g.id).collect::<Vec<_>>(),
            vec![work, personal, archive]
        );
        assert!(!s.reorder_page_group_relative(archive, archive, true));
    }
    #[cfg(test)]
    mod new_feature_tests {
        use super::*;
        use chrono::{Datelike, TimeZone, Timelike};

        fn local_ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
            Local
                .with_ymd_and_hms(y, mo, d, h, mi, 0)
                .single()
                .expect("unambiguous local time")
                .timestamp_millis()
        }

        fn local_parts(ms: i64) -> (i32, u32, u32, u32, u32) {
            let dt = Local.timestamp_millis_opt(ms).earliest().unwrap();
            (dt.year(), dt.month(), dt.day(), dt.hour(), dt.minute())
        }

        #[test]
        fn trash_hides_restores_and_purges_pages() {
            let now = 1_767_000_000_000i64;
            let mut s = Store::seeded(now);
            let gid = s.add_page_group(now, "Work");
            s.move_note_to_group(2, Some(gid));
            assert_eq!(s.notes_in_group(Some(gid)).len(), 1);
            assert!(s.trash_note(2, now + 10, Some("Jane")).is_some());
            assert!(s.note(2).unwrap().is_trashed());
            assert_eq!(s.note(2).unwrap().trashed_by.as_deref(), Some("Jane"));
            assert!(s.notes_in_sidebar_order().iter().all(|n| n.id != 2));
            assert!(s.notes_in_group(Some(gid)).is_empty());
            assert_eq!(s.trashed_count(), 1);
            assert_eq!(s.trashed_notes()[0].id, 2);
            assert_eq!(s.notes.len(), 5, "trashed page still stored");

            // Restoring to a missing group moves the page to Ungrouped.
            s.delete_group(GroupKind::Pages, gid);
            assert!(s.restore_note(2, now + 20));
            let restored = s.note(2).unwrap();
            assert!(!restored.is_trashed());
            assert_eq!(restored.trashed_by, None);
            assert_eq!(restored.group_id, None);
            assert!(s.notes_in_sidebar_order().iter().any(|n| n.id == 2));

            // Trash again, verify retention purge keeps recent and drops old pages.
            s.trash_note(2, now + 100, None);
            s.trash_note(3, now + 200, None);
            let removed = s.purge_trash_older_than(now + 150);
            assert_eq!(removed, vec![2]);
            assert!(s.note(2).is_none());
            assert!(s.note(3).unwrap().is_trashed());
            assert_eq!(s.empty_trash(), 1);
            assert!(s.note(3).is_none());
            assert_eq!(s.trashed_count(), 0);
        }

        #[test]
        fn todo_repeat_math_handles_month_end_leap_weekdays_and_dst_time() {
            let jan31 = local_ms(2024, 1, 31, 9, 30);
            assert_eq!(
                local_parts(Store::next_repeat_due(&TodoRepeat::Monthly, jan31)),
                (2024, 2, 29, 9, 30),
                "Jan 31 monthly clamps to leap Feb 29"
            );
            let feb29 = local_ms(2024, 2, 29, 8, 15);
            assert_eq!(
                local_parts(Store::next_repeat_due(&TodoRepeat::Yearly, feb29)),
                (2025, 2, 28, 8, 15)
            );
            // 2026-12-25 is a Friday; weekdays jumps to Monday.
            let friday = local_ms(2026, 12, 25, 7, 45);
            assert_eq!(
                local_parts(Store::next_repeat_due(&TodoRepeat::Weekdays, friday)),
                (2026, 12, 28, 7, 45)
            );
            // Weekly mask Mon + Wed from Friday -> Monday.
            let next = Store::next_repeat_due(&TodoRepeat::Weekly { days: 0b0000_0101 }, friday);
            assert_eq!(local_parts(next), (2026, 12, 28, 7, 45));
            // Daily preserves local clock time across the spring DST change.
            let before_dst = local_ms(2026, 3, 28, 9, 30);
            assert_eq!(
                local_parts(Store::next_repeat_due(&TodoRepeat::Daily, before_dst)),
                (2026, 3, 29, 9, 30)
            );
            // Empty weekly mask falls back to the same weekday next week.
            assert_eq!(
                local_parts(Store::next_repeat_due(
                    &TodoRepeat::Weekly { days: 0 },
                    friday
                )),
                (2027, 1, 1, 7, 45)
            );
        }

        #[test]
        fn completing_a_repeating_todo_spawns_one_next_occurrence() {
            let mut s = Store::empty();
            let due = local_ms(2026, 12, 21, 9, 0); // Monday
            let id = s.add_todo_with_priority("Water plants", Priority::Medium, 1);
            {
                let t = s.todo_mut(id).unwrap();
                t.due_ms = Some(due);
                t.repeat = Some(TodoRepeat::Weekly {
                    days: (1 << 0) | (1 << 2),
                });
                t.reminder_offset_min = Some(15);
                t.remind_ms = Some(due - 15 * 60_000);
            }
            let now = due + 60_000;
            let spawned = s.set_todo_done(id, true, now).expect("spawns next");
            let done = s.todo(id).unwrap();
            assert!(done.done);
            assert_eq!(done.occurrence_due_ms, Some(due));
            assert!(done.series_id.is_some());
            assert_eq!(
                done.remind_ms, None,
                "completed occurrence clears pending reminder"
            );
            let next = s.todo(spawned).unwrap();
            assert!(!next.done);
            assert_eq!(next.completed_ms, None);
            assert_eq!(next.series_id, done.series_id);
            assert_eq!(
                local_parts(next.due_ms.unwrap()),
                (2026, 12, 23, 9, 0),
                "Mon/Wed repeat advances to Wednesday 9:00"
            );
            assert_eq!(next.occurrence_due_ms, next.due_ms);
            assert_eq!(next.reminder_offset_min, Some(15));
            assert_eq!(next.remind_ms, Some(next.due_ms.unwrap() - 15 * 60_000));
            assert_eq!(next.repeat, done.repeat);

            // Un-completing does not spawn another task.
            assert_eq!(s.set_todo_done(id, false, now + 10), None);
            assert_eq!(s.todos.len(), 2);
            // Completing a non-repeating task spawns nothing.
            let plain = s.add_todo("Plain", now);
            assert_eq!(s.set_todo_done(plain, true, now), None);
        }

        #[test]
        fn old_json_defaults_new_todo_trash_and_settings_fields() {
            let old = r#"{"schema":1,"next_id":4,"notes":[{"id":1,"title":"Old","body":"Body","pinned":false,"created_ms":1,"updated_ms":2}],"todos":[{"id":2,"title":"Old todo","done":false,"priority":"High","created_ms":1,"completed_ms":null}],"alarms":[],"settings":{"theme":"dark","volume":70,"muted":false,"open_at_startup":true,"close_to_tray":true,"todo_sort":"priority"}}"#;
            let mut store: Store = serde_json::from_str(old).expect("old store parses");
            assert_eq!(store.notes[0].trashed_ms, None);
            assert_eq!(store.notes[0].trashed_by, None);
            assert_eq!(store.todos[0].due_ms, None);
            assert!(store.todos[0].repeat.is_none());
            assert!(store.attachments.is_empty());
            assert!(store.settings.todo_reminders);
            assert!(store.settings.desktop_social_notifications);
            assert!(store.settings.auto_update);
            assert!(!store.repair());
        }
    }
}
