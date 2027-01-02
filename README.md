# Sol

<img src="assets/icons/sol-256.png" width="88" height="88" alt="Sol app icon — blue rounded square with a white S">

[![CI](https://github.com/AntlersLabs/sol/actions/workflows/ci.yml/badge.svg)](https://github.com/AntlersLabs/sol/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/AntlersLabs/sol?color=5b8def&label=release)](https://github.com/AntlersLabs/sol/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-5b8def.svg)](LICENSE)
[![Platforms: Windows & Linux](https://img.shields.io/badge/platforms-Windows%20%26%20Linux-5b8def.svg)](#download)
[![Built with Rust & Rune](https://img.shields.io/badge/built%20with-Rust%20%26%20Rune-f0b04a.svg)](https://github.com/anomalyco/rune)
[![Website](https://img.shields.io/badge/website-antlerslabs.github.io%2Fsol-5b8def.svg)](https://antlerslabs.github.io/sol/)

**Sol is a free, open-source, local-first Notion-style notes, to-do list and alarm app for Windows and Linux — built in Rust on [Rune](https://github.com/anomalyco/rune).**

Sol is a single-window desktop app for **Windows and Linux** that keeps notes, to-dos and alarms in
one calm workspace — local-first and fully usable offline with no account required and no telemetry,
plus optional end-to-end sync through an **Ocean** account. It pairs Notion-style Markdown
pages (formatted **Preview** by default, with a visual **Edit** toolbar and keyboard shortcuts) with
a checklist page that is a joy to finish, collapsible groups for pages, to-dos and alarms, and real
alarms whose **priority is something you can hear**: Low, Medium, High and Critical each have their
own synthesized sound, cadence, loudness and colour. Safe editing comes built in — undo/redo,
recoverable Trash and page history — alongside scheduled/repeating to-dos with reminders, inline
images, pasted files and file attachments, Markdown/zip/PDF import-export, page comments with
@mentions and a notification inbox, a **Ctrl/Cmd+K command palette**, tray/shortcut **Quick
Capture**, calendar drag-and-drop with **This occurrence / All events** repeat editing, inline
**Undo** toasts and **Ctrl/Cmd+F** in-page find, plus an installable mobile-friendly PWA companion
at `/app` on the sync backend and optional **MCP access** so AI clients can work with your Sol
workspace through personal keys managed in Settings.

**Quick links:** [Website](https://antlerslabs.github.io/sol/) · [Download the latest release](https://github.com/AntlersLabs/sol/releases/latest) · [Features](#features) · [Download](#download) · [Build & run](#build-and-run) · [FAQ](#frequently-asked-questions-faq)

![Sol notes app in dark mode — Welcome to Sol page open in formatted Preview](docs/screenshots/notes-dark.png)

| Notes — Preview (default) | Notes — Edit with compact formatting toolbar |
| --- | --- |
| ![Notes preview](docs/screenshots/notes-preview.png) | ![Notes edit mode](docs/screenshots/notes-edit.png) |
| **To-dos** | **Alarms** |
| ![To-dos](docs/screenshots/todos-dark.png) | ![Alarms](docs/screenshots/alarms-dark.png) |
| **To-do groups** | **Alarm groups** |
| ![To-do groups](docs/screenshots/todo-groups-dark.png) | ![Alarm groups](docs/screenshots/alarms-groups-dark.png) |
| **Shared to-dos** | **Shared alarms** |
| ![Shared to-do group and individual to-do with owner badges](docs/screenshots/todos-shared-dark.png) | ![Shared alarm group and individual alarm with owner badges](docs/screenshots/alarms-shared-dark.png) |
| **Share a to-do** | **Share an alarm** |
| ![Share to-do dialog with view/edit/delete permissions](docs/screenshots/share-todo.png) | ![Share alarm dialog with collaborative access and no permission levels](docs/screenshots/share-alarm.png) |
| **Ringing — Critical priority** | **Update available** |
| ![Critical alarm ringing](docs/screenshots/ring-critical.png) | ![Update banner](docs/screenshots/update-available.png) |
| **What's New — release notes & author** | **Settings** |
| ![What's New tab](docs/screenshots/releases-dark.png) | ![Settings](docs/screenshots/settings-dark.png) |
| **MCP access in Settings** | **Generated key & revocable keys** |
| ![Settings MCP section with Enable MCP switch, MCP address and Copy address button](docs/screenshots/flow-settings-mcp.png) | ![New MCP key with Copy key button and personal keys with Revoke actions](docs/screenshots/flow-settings-mcp-keys.png) |
| **Account window** | **Clickable links in Preview** |
| ![Account window with Ocean profile, sync status and signed-in devices](docs/screenshots/account.png) | ![Clickable links in Preview](docs/screenshots/links-dark.png) |
| **Trash** | **Page history** |
| ![Trash view with restore and delete forever](docs/screenshots/trash-dark.png) | ![Page history drawer with revisions and restore](docs/screenshots/history-dark.png) |
| **Due dates, reminders & repeats** | **Schedule a to-do** |
| ![To-dos with due date pills, reminders and repeat markers](docs/screenshots/todo-due-dark.png) | ![Schedule to-do dialog with calendar, reminder and repeat choices](docs/screenshots/todo-schedule-dark.png) |
| **Images in pages** | **Comments & @mentions** |
| ![Local image rendered inside a page preview](docs/screenshots/image-preview-dark.png) | ![Comments drawer with threaded replies and composer](docs/screenshots/comments-dark.png) |
| **Markdown tables, lists & highlighted code** | **Same page in light theme** |
| ![Markdown preview with nested lists, a table and highlighted Rust and SQL code blocks](docs/screenshots/markdown-dark.png) | ![Markdown preview in the light theme with the same highlighted code blocks](docs/screenshots/markdown-light.png) |
| **Calendar — Month** | **Calendar — Upcoming** |
| ![Native month calendar with events, dated to-dos, alarms and shared events](docs/screenshots/calendar-dark.png) | ![Upcoming list grouped by day](docs/screenshots/calendar-upcoming-dark.png) |
| **Command palette** | **Quick Capture** |
| ![Command palette searching actions, pages, to-dos and events](docs/screenshots/command-palette.png) | ![Quick Capture overlay with natural date parsing preview](docs/screenshots/quick-capture.png) |
| **Find in page** | **Search across Sol** |
| ![In-page find bar highlighting matches in Preview](docs/screenshots/note-find.png) | ![Sidebar search matching pages, to-dos and events](docs/screenshots/search.png) |
| **Repeat event scope** | **Undo toast** |
| ![Repeat scope prompt for editing a repeating event](docs/screenshots/calendar-scope.png) | ![Toast with inline Undo button after deleting a to-do](docs/screenshots/undo-toast.png) |
| **Notification inbox** | **Shared page with live presence** |
| ![Notification inbox popover with mentions and invitations](docs/screenshots/notifications-dark.png) | ![Shared page with inline collaborator flags, colored cursor bars and a compact live cluster](docs/screenshots/shared-page-dark.png) |
| **Share a page or page group** | **Page groups** |
| ![Share group dialog with people who have access](docs/screenshots/sharing-dark.png) | ![Page groups in the sidebar](docs/screenshots/groups-dark.png) |
| [Accounts, sharing & local-first sync guide](docs/SYNC.md) | Optional Ocean sign-in, local-first sync with WebSocket push and polling fallback, sharing permissions, live presence, comments and notifications. |

More renders live in [`docs/screenshots/`](docs/screenshots): light theme, empty states, the alarm
editor, **the shared-alarm ringing overlay (`ring-shared.png`)**, **the calendar date picker (`alarm-calendar.png`)**, **the compact single-row Edit toolbar
(`notes-edit.png`) and its on-demand Formatting shortcuts sheet (`format-shortcuts.png`)**, **page
groups in the sidebar (`groups-dark.png`)**, **to-do and
alarm groups (`todo-groups-dark.png`, `alarms-groups-dark.png`)**, **rich Markdown with tables,
strikethrough, nested lists and highlighted code (`markdown-dark.png`, `markdown-light.png`)**,
**clickable links and copyable
Preview (`links-dark.png`)**, **the What's New release-notes tab (`releases-dark.png`)**, **update
available banner (`update-available.png`), quiet auto-update ready state (`update-ready.png`) and
update settings (`settings-update.png`)**, **live
collaboration on a shared page (`shared-page-dark.png`), the “Who’s here” presence popover
(`shared-people-dark.png`), shared Edit mode (`shared-edit-dark.png`) and the group sharing dialog
(`sharing-dark.png`)**, **Trash (`trash-dark.png`), page history (`history-dark.png`), due/repeat
to-dos (`todo-due-dark.png`), the schedule dialog (`todo-schedule-dark.png`), images in Preview
(`image-preview-dark.png`), the comments drawer (`comments-dark.png`) and notification inbox
(`notifications-dark.png`)**, the **Calendar month grid (`calendar-dark.png`), Upcoming list
(`calendar-upcoming-dark.png`), light month view (`calendar-light.png`) and event editor
(`calendar-editor.png`), **calendar drag highlight (`calendar-drag.png`), repeat scope prompt
(`calendar-scope.png`), command palette (`command-palette.png`), Quick Capture
(`quick-capture.png`), in-page find (`note-find.png`), global sidebar search (`search.png`) and
Undo toast (`undo-toast.png`)**, snoozed state, every ringing priority, settings and scripted flows.

## Download

Get the latest build from **[GitHub Releases](https://github.com/AntlersLabs/sol/releases/latest)**, or visit the project website at **[antlerslabs.github.io/sol](https://antlerslabs.github.io/sol/)**.

- **Windows 10/11:** `Sol-<version>-Windows-x64-Setup.exe` (installer with Start Menu shortcut, optional desktop shortcut and uninstaller) or the portable `Sol-<version>-Windows-x64.exe` / `.zip`. Windows builds are currently unsigned while code signing is being set up, so Smart App Control may block them until signed releases ship (see [`docs/SIGNPATH.md`](docs/SIGNPATH.md)).
- **Linux:** `Sol-<version>-x86_64.AppImage` (make executable and run) or the standalone `Sol-<version>-x86_64-linux` binary.

Detailed install steps and building from source are in [Build and run](#build-and-run).

## Features

### Notes
- Sidebar page list sorted pinned-first then most recently edited, with **search across Sol**:
  typing in the sidebar search box shows matching pages (title and body), to-dos, calendar events
  and alarms as flat grouped results; click any result to open its page/editor directly. Escape
  clears the search and returns the sidebar to the normal grouped page list.
- Create (`+ New page`), pin/unpin and delete pages with automatic selection fallback.
- **Page groups in the sidebar:** click **New group** (folder-plus button next to Pages) to create a
  named group. Groups show a page count and expand/collapse state (saved with your data). Start a
  page right inside a group with **New page in …**, move any page between groups or back to
  **Ungrouped** with the folder button on the page (or create a new group from that same dialog),
  and rename or delete a group from its row — deleting a group never deletes pages, they become
  ungrouped. Search stays flat across every group (even collapsed ones), and the page breadcrumb
  shows the group name. Older store files load with no groups; orphaned group references are
  repaired on load.
- **Reorder pages and groups by dragging or double-clicking:** drag any sidebar page row onto
  another page to insert it before or after, or drop it on a page group header to move it into that
  group (a collapsed group expands automatically). Drag group rows onto each other to reorder
  groups. A preview follows the pointer, the source row dims, and the target shows an accent
  highlight plus an insertion line above or below it. Double-clicking a page or group row still
  opens compact inline up/down/done controls with arrow-key support; Escape, Done or selecting
  another page leaves the mode. Pinned pages stay above unpinned ones, the manual order is saved
  with your data and survives edits, and search results stay flat without dragging or controls.
  Missing order fields in older stores default cleanly.
- **Undo/redo, Trash and page history.** `Ctrl/Cmd+Z` undoes and `Ctrl/Cmd+Shift+Z` (or `Ctrl+Y`)
  redoes text edits (coalesced into one step while typing), pins, moves, reorders, to-dos, alarms,
  calendar events and group changes; editable shared drafts use the same shortcuts while view-only
  pages refuse calmly. Destructive and event actions show a calm toast with an inline **Undo**
  button so a delete, clear-completed, group delete, event save/move or repeat-occurrence split can
  be reversed with one click. Deleting a page moves it to **Trash** (recoverable for 30 days) instead of destroying it
  immediately; open Trash from the sidebar to **Restore** or confirm **Delete forever** / **Empty
  trash**. Deleted pages keep their group when possible (or fall back to Ungrouped), and recipient
  deletes with delete permission move the owner's page to the owner's Trash. The **Page history**
  button opens a right-side drawer with local auto-snapshots (on edits, before deletes/imports and
  restores) and synced server revisions attributed by actor; select any version to preview it and
  **Restore this version** (undoable, and read-only shared pages hide Restore).
- **Images, files and attachments.** Use the paperclip button in the Edit formatting bar, pick
  files, drop files onto the page, or **paste images or files from the clipboard** (`Ctrl/Cmd+V` in
  the Edit body) to insert them as attachments. Every attachment — image (PNG/JPEG/GIF/WebP) or
  other file — is capped at **2 MB**. Images render inline in Preview; other files show as
  attachment cards.
  Synced attachments are uploaded to the backend's Cloudflare R2 bucket; Sol keeps only a local
  content-addressed cache by SHA-256 in `<data dir>/attachments` for offline/local-first use,
  uploaded automatically for signed-in pages and downloaded on demand for shared pages.
  Unreferenced local cache blobs are garbage-collected after 7 days (Trash keeps its attachments).
- **Import, export and PDF.** The page export menu offers **Copy as Markdown**, **Export Markdown…**,
  **Export bundle (.zip)…** (Markdown plus `assets/`) and **Export PDF…** (pure-Rust A4 PDF with
  headings, lists, checklists, quotes, code, rules and image placeholders). Settings → Data offers
  **Import Markdown…** (multi-file `.md`/`.markdown`/`.txt`/`.zip`, YAML-style frontmatter
  `title`/`pinned`/`group`/`created`/`updated`, relative image import, duplicate titles get an
  `(imported)` suffix) and **Export all (.zip)…** (grouped Markdown mirror, assets and
  `workspace.json`). Real sessions use the native save dialog; headless/test runs save under
  `~/Documents/Sol Exports`.
- **Opens in the formatted Preview by default.** Selecting any existing page shows the rendered page —
  headings, lists, checkboxes, quotes, code blocks and styled inline text — instead of raw Markdown.
  A brand-new empty page opens in **Edit** so you can start typing immediately; the **Edit / Preview**
  tabs (or `Ctrl/Cmd+Shift+P`) switch at any time, and an empty page's Preview offers a **Start writing**
  button.
- **Edit mode for people who don't know Markdown.** A slim, single-row formatting toolbar sits above
  the body in Edit mode, grouped quietly by purpose: text styles (**Bold**, **Italic**, **Inline
  code**), blocks (**Heading 1 / 2 / 3**, **Quote**, **Code block**) and lists (**Bullet list**,
  **Numbered list**, **Checklist**). The buttons are clean icon-only targets in a single hairline
  rail — no boxed cards or rows of printed keycaps — with hover tooltips and accessible
  names/descriptions/shortcut hints for screen readers. Pressing a button (or its shortcut) applies
  the style to the current selection or caret line, returns focus to the body, and toggles the style
  off when pressed again.
- **Formatting keyboard shortcuts** (while the body is focused; `Ctrl` also works as `Cmd` on macOS):

  | Shortcut | Style | Shortcut | Block style |
  | --- | --- | --- | --- |
  | `Ctrl+B` | Bold (`**text**`) | `Ctrl+Shift+1/2/3` | Heading 1 / 2 / 3 |
  | `Ctrl+I` | Italic (`*text*`) | `Ctrl+Shift+8` | Bullet list |
  | `Ctrl+E` | Inline code (`` `code` ``) | `Ctrl+Shift+7` | Numbered list |
  | `Ctrl+Shift+E` | Code block | `Ctrl+Shift+9` | Checklist |
  | `Ctrl+Shift+P` | Toggle Preview ↔ Edit (anywhere in Notes) | `Ctrl+Shift+Q` | Quote |

- **Shortcuts on demand:** the toolbar's **Shortcuts** button opens a compact two-column
  **Formatting shortcuts** sheet listing every style with its `kbd` keycap (Text, Lists, Blocks) and
  closes with Escape-click/outside press or its close button. Hovering any toolbar button shows its
  shortcut in the tooltip, and Preview still shows a quiet `Ctrl+Shift+P` hint to switch to Edit.
- **Find in page:** `Ctrl/Cmd+F` opens a compact find bar over the open page in both Preview and
  Edit. A live `1 of N` / `No matches` count updates as you type; **Enter** / **Shift+Enter** (or
  the up/down buttons) step through matches; all matches are highlighted in Preview and in the
  Edit body, with the active match ringed/selected and kept in sync when switching modes. Escape
  or the close button clears the bar and returns focus to the editor/title. Switching pages clears
  find.
- **Preview renderer:** clean Markdown rendering with `#`–`######` headings, paragraphs, `---`
  rules, nested `-`/`*` bullets and numbered lists, `- [ ]`/`- [x]` checklists, `>` quotes,
  strikethrough (`~~text~~`), GFM pipe tables with left/right/center column alignment, and fenced
  code blocks (backtick or tilde, optional language tag) with a quiet language header, line
  numbers and a one-click **Copy** action. Inline `**bold**`, `*italic*`, `` `code` `` and links
  nest naturally (`***bold italic***`, bold with code, links inside headings and lists).
- **Code-snippet syntax highlighting:** fenced code blocks with a language tag are tokenized with a
  small dependency-free highlighter for Rust, Python, JavaScript/TypeScript, JSON, Shell, HTML/XML,
  CSS, SQL, YAML, TOML and common C-like languages (Go, C/C++, Java, Kotlin, Swift, PHP, C#, Zig,
  Dart), with readable role colours in both dark and light themes. Unknown languages fall back to
  calm monospace; inline code and copy selection are unchanged.
- **Clickable links in Preview:** bare `http://` and `https://` URLs in the text, Markdown
  `[label](url)` links and `mailto:` addresses are real links — accent-coloured with an underline,
  showing the destination on hover with Open Link / Copy Link on right-click. Clicking opens the
  link in your default browser (or mail app); links inside bold/italic/list/heading text work too,
  and non-web schemes or URLs inside code spans stay literal.
- **Selectable, copyable Preview:** drag across paragraphs (the whole preview is one selection
  group), double-click a word, triple-click a paragraph or press `Ctrl/Cmd+A` to select everything;
  `Ctrl/Cmd+C` copies clean text with blank lines between blocks and list prefixes (`- `, `1. `,
  `- [ ] `, `- [x] `). Code blocks and inline code are selectable too.
- **Long notes scroll in Edit:** the Edit body grows with its content (minimum 420 pt) instead of
  clipping inside a fixed-height box, so the page scrolls with the mouse wheel and the view follows
  the caret while typing at the bottom of a long note.
- Seamless Notion-like page: icon tile, large title field, multi-line body, updated time, word count
  and a current-mode label (`Preview` / `Editing`).
- Debounced autosave while you type; edits from drafts sync into the store on every poll.
- **Clean fresh installs:** a brand-new data folder starts with just one **Welcome to Sol** page —
  no demo notes, pre-filled to-dos or sample alarms. (The richer 5-page/7-to-do/5-alarm fixture is
  only the headless/demo showcase used for screenshots and tests.) Existing data is never touched.

### Command palette & Quick Capture
- **Command palette (`Ctrl/Cmd+K`).** A centered, calm palette searches actions (**Quick capture**,
  **New page / to-do / event / alarm**, **Go to Notes / To-dos / Calendar / Alarms**, **Open
  Settings / Account**, **Toggle theme**, **What's New**) and every page, to-do, calendar event and
  alarm together. Type to filter, use Up/Down to move through results, Enter to run/open, and Esc
  or the backdrop to close. Result rows show their type icon, subtitle/date and kind, and opening a
  to-do/event/alarm jumps to its section and editor.
- **Quick Capture (`Ctrl/Cmd+Shift+Space` or tray → Quick capture…).** A compact capture overlay
  with **Note**, **To-do** and **Event** tabs. Type naturally — `Book dentist tomorrow 3pm`,
  `Lunch with Sam fri 12pm`, `Kyoto day trip Dec 31`, `Taxes Jan 2`, `Dentist in 2 weeks`,
  `Movie tonight`, or ISO `2027-01-04 08:15` — and a live line previews the parsed title and date/time
  before saving. Date-only events become all-day events, notes become new pages, to-dos without a
  date stay plain to-dos, and missing titles show an inline hint. Enter saves, Esc cancels, and
  the overlay floats above any open dialog (tray capture brings Sol forward).

### To-dos
- **Due dates, reminders and repeating tasks.** The **Schedule** button on the add row or any
  to-do opens a calm dialog with a month calendar (quick Today / Tomorrow / Next week), optional
  time (defaults to 09:00 when a reminder needs one), reminder choices (**At due time**, 10 min
  before, 1 hour before, 1 day before) and repeat (**Daily**, **Weekdays**, **Weekly** with weekday
  chips, **Monthly**, **Yearly**). Due/overdue, repeat and bell pills appear inline on each row.
  Completing a repeating to-do spawns exactly one next occurrence using local calendar/time math
  (month ends, leap years and DST preserved), and sync dedupes the same series/occurrence across
  devices. Reminders post an actionable desktop notification with **Complete** and **Snooze 10 min**,
  group overdue reminders into one calm summary, and can be toggled in Settings → To-do reminders.
  Undo reverses completing a repeating task together with its spawned occurrence. The time field is
  guarded while typing: only digits and a colon are accepted, extra digits are capped at `HH:MM`
  with the colon inserted automatically (for example `90000` → `9:00`), hours stay within 23 and
  minutes within 59, and an inline hint says **Use 24-hour HH:MM, like 09:30.** until the value is
  complete or blank.
- Four-level **priority** (Low, Medium, High, Critical) with coloured pills. The pill in the add row picks
  the priority for the next to-do (click to cycle; focus returns to the input), and clicking any row's pill
  changes its priority on the fly.
- **To-do groups:** **New group** in the To-dos toolbar creates named groups in the list. The group
  pill in the add row chooses where the next to-dos go (Ungrouped or any group, with **New group…**
  in its picker), so several to-dos can be added straight into the same group. Each group header
  shows its count and can collapse/expand (persisted), move up/down, rename or delete — deleting a
  group keeps its to-dos and moves them back to Ungrouped. **New to-do in …** focuses the add input
  with that group targeted, and every to-do row has a folder button to move it between groups or
  back to Ungrouped.
- **Share to-dos and to-do groups.** Every to-do row and to-do group header has a **Share** button.
  Invite another Sol account with **View only**, **Can edit**, or **Can edit & delete**; accepted
  shared to-dos appear under **Shared with you** and in the sidebar with the owner's name. Editable
  shared to-dos can be ticked, renamed (inline), added to a shared group, or deleted with delete
  permission; reminders fire on recipients' devices with **Complete** / **Snooze 10 min** actions.
  Changes sync back to the owner and realtime workspace hints keep everyone current.
- **Sortable:** **Priority** (default — Critical → High → Medium → Low, ties keep manual order) or
  **Manual** (up/down buttons appear on each row and reorder it among the visible rows of its own
  group, skipping completed ones). The sort choice is saved with your settings.
- **Active / Completed** tabs with live counts. Ticking a to-do fades the row out of the **Active** list and
  moves it to **Completed**; un-ticking it there sends it back to Active. **Clear completed** empties the
  Completed tab.
- Type in the add field and press **Enter** to add a to-do; focus stays in the field so you can keep typing.
  Inline edit (pencil, Enter commits, Esc closes), delete.
- Segmented progress meter and percentage; sidebar badge shows the active count; quiet empty states for an
  empty Active tab, empty Completed tab and an empty store.

### Calendar
- **Month and Upcoming views.** A new **Calendar** section (sidebar, `Ctrl/Cmd+3`) shows a Monday-first
  month grid and an **Upcoming** list grouped by day (**Today**, **Tomorrow**, then full dates).
  The toolbar offers **Import .ics**, **Export .ics** and **New event**; month navigation has
  **Today**, previous/next arrows and the month title. `Ctrl/Cmd+N` creates an event while Calendar
  is active.
- **Calendar events.** Create, edit and delete personal events with title, start/end date and time
  (24-hour `HH:MM` fields with validation), **All day** multi-day events, **Notes**, **Location**,
  five calm color tints (Blue, Green, Amber, Rose, Violet), repeat (**Daily**, **Weekly**,
  **Monthly**, **Yearly**) and reminders (at start, 5/10/15/30 minutes, 1 hour, 1 day before).
  Date buttons open a month date-picker popup; calendar events sync across devices as the
  `calendar_event` record kind (LWW, tombstones) and appear in the realtime sync pipeline.
- **Repeat scope when editing series.** Saving, deleting or dragging an occurrence of a repeating
  event asks **This occurrence** or **All events** in a calm modal instead of silently changing the
  whole series. *This occurrence* splits the edited/moved occurrence into a standalone non-repeating
  event (or hides a deleted one) and stores its timestamp in the series' synced `excluded_ms`
  list; *All events* updates the series schedule (shifting existing exclusions with it). Cancel
  returns to the editor untouched. Occurrence timestamps survive sync through Sol and the backend
  payload validation.
- **Drag events between days.** Drag a personal calendar event chip in Month or an event row in
  Upcoming onto a day cell/group to move it: the source dims, the target day highlights with an
  accent border, timed events keep their local start/end time, all-day events keep their length,
  and the move is undoable from the toast. Repeating events open the repeat scope prompt; shared
  events, dated to-dos and alarms stay read-only.
- **Dated to-dos and alarms appear too.** Any to-do with a due date is shown as a read-only
  to-do entry (click jumps to its To-dos editor), and enabled alarms appear at their scheduled
  dates/times — one-shot dates, weekly schedules, monthly dates clamped to each month's last day and legacy next occurrences (click opens the alarm
  editor). Today's cell opens a day overlay listing every item on that day with a **New event on
  this day** action; busy cells show up to three prioritized entries (events and shared events
  first, then dated to-dos, then alarms) plus a **+N more** button.
- **Reminders.** Event reminders mark the occurrence as announced, show a calm toast, and post a
  desktop notification while Sol is running; repeating events remind again for each occurrence.
  All-day event reminders anchor at 09:00 local time.
- **ICS import/export.** Export the whole calendar as RFC 5545-style `.ics` (summary, notes,
  location, all-day dates, UTC timed events, RRULE, VALARM and color category). Import reads
  unfolded VEVENT blocks, dates/UTC/floating times, SUMMARY/DESCRIPTION/LOCATION, simple RRULE
  frequencies, VALARM triggers and CATEGORIES/COLOR hints; empty files show a friendly message.
- **Sharing events (view only for now).** Signed-in owners can press **Share…** in the event editor
  and invite another Sol account through the same share dialog. Event shares are always **View
  only**; recipients accept the invitation in the sidebar and see the shared event on their Month
  and Upcoming views and under **Shared with me**, with a read-only viewer showing the owner,
  time, location, repeat and notes. Owner edits refresh shared copies via `workspace_changed`
  (`event_updated`), and revoking access removes the event immediately.

### Alarms
- Real local-time alarms with 24-hour time, label, one-shot, weekly repeat days or **monthly repeat** on a chosen day of the month (1–31, with a **Last day** shortcut; days beyond a shorter month ring on its last day — 31st → Feb 28/29, Apr 30), enable switch, edit and delete.
- **Alarm groups:** **New group** in the Alarms toolbar creates named alarm groups, and the alarm
  editor has a **Group** chip row (Ungrouped + every group) so new and edited alarms can be filed
  directly. Each alarm row has a folder button to move it between groups; group headers show live
  counts and collapse/expand (persisted), move up/down, rename or delete without deleting alarms.
  **New alarm in …** opens the editor with that group preselected.
- **Share alarms and alarm groups — they ring on everyone's devices.** Every alarm row and alarm
  group header has a **Share** button. Alarms have **no permission levels**: anyone who accepts can
  see the alarm, edit it, toggle it, snooze or dismiss it when it rings, and add new alarms to a
  shared alarm group. Shared alarms appear under **Shared with you** and in the sidebar with the
  owner's name, ring with the normal full-window overlay plus a *Shared by …* badge and desktop
  notification, and dismissal/snooze is written back to the shared record so all devices stay in
  step. Owners and recipients get invitation/accept/revoke and new-item notifications in the inbox.
- **Calendar date picker (new and edit)**: the **Date** row is always shown in the alarm editor,
  including when editing a repeating alarm, and opens a month calendar popup with
  previous/next month navigation (wrapping across years), a highlighted *today*, the selected date in
  accent, muted and unclickable past days, a quick **Today** button, and Esc / click-outside to close.
  For a one-shot alarm the picked date is the exact calendar day and time (saved as `once_date`, and it
  must be in the future). For a repeating alarm the row is titled **Start date** and its date becomes
  the start of the weekly or monthly schedule — earlier occurrences are skipped (`once_date` holds the start date).
- Alarm cards sorted by next ring; next-alarm banner with the soonest alarm and a **live countdown**.
  Under an hour the countdown shows seconds and ticks every second (`in 45s`, `in 14m 05s`,
  `in 59m 30s`); longer waits show hours/minutes and refresh on minute boundaries. The app wakes
  itself on wall-clock boundaries, so the countdown stays live without any input or mouse movement.
- **Alarm composer:** a compact two-column modal with a priority-tinted time card (guarded
  `HH:MM` field — digits/colon only, auto-inserted colon, live 24-hour limits, invalid states
  marked — paired with the tactile **Hour / Minute drum dials**, scroll/drag/tap/arrow-key) and a
  clear **Once / Weekly / Monthly** segmented repeat control. The right column holds label, group
  chips and a 2×2 priority grid with **Test sound** and the selected sound description. A live
  **Coming up** strip previews the next three rings, so monthly clamping is visible before saving
  (e.g. Dec 31 → Jan 31 → Feb 28); changing the date while Monthly is active automatically updates
  the day-of-month. Weekly mode shows weekday chips plus **Every day**; Monthly mode swaps them for
  a `‹ Day 15 ›` stepper and **Last day** shortcut.
- **Ringing overlay**: priority-coloured card with large time, label, repeat/sound summary, **Snooze 5 min**
  and **Dismiss** (and a quiet "Audio unavailable" note if the output device cannot be opened). The
  card breathes with a subtle pulse, its priority dot pulses and a priority-coloured radial glow
  spreads behind it.
  It traps focus, blocks navigation and ignores Escape — you have to choose.
- Snoozing re-rings after five minutes; dismissing a weekly or monthly alarm schedules its next occurrence and a
  one-shot alarm turns itself off. Due alarms ring one at a time, highest priority first.
- Scheduling sleeps at rest: the next ring is armed with Rune's wall-clock wake API and re-evaluated on
  sleep/wake and clock changes. Missed occurrences ring when the app is awake again.

### Motion & visual polish
- **Spring entrances:** dialogs and their dimmed backdrops fade/scale in with eased transitions,
  toasts rise and fade in, and page sections plus the Preview ↔ Edit panes crossfade with a small
  rise when switched.
- **Alive while ringing:** the ringing card runs a looping scale pulse with a breathing priority
  dot and a priority-coloured radial glow, and settles back to rest on Snooze/Dismiss.
- **Rolling numbers:** the next-alarm countdown (which ticks every second under an hour) and the
  to-do progress percentage use Rune Kit `RollingText` so changed digits roll instead of snapping.
- **Colour & touch:** switching themes animates the palette with Rune's calm colour spring; primary
  buttons carry a soft top-light gradient, buttons scale slightly on press, and the sidebar brand
  header and update banner use subtle accent gradients.
- Motion respects the system **Reduce Motion** setting (Rune shortens transitions to fades), and
  headless screenshots settle to their resting poses.

### Background operation: system tray & alarms after closing
- **Closing the window does not stop Sol.** With the default **Keep alarms running when closed**
  setting, the close button (or Alt+F4 / window-menu close) hides the window to the **system tray**;
  the process stays alive and alarms keep their schedules while hidden (Rune's wall-clock wakes keep
  running without a visible window).
- **System tray icon** (the SOL logo via Rune's `Tray`: StatusNotifierItem on Linux,
  `Shell_NotifyIcon` on Windows) with a native menu:
  - **Open Sol** — shows and focuses the window; a primary click on the icon also opens it (using the
    Wayland XDG activation token when the desktop provides one).
  - **Quick capture…** — shows Sol and opens the Quick Capture overlay (`Ctrl/Cmd+Shift+Space`
    also opens it in-app).
  - **Mute alarm sounds** — a checkable item kept in sync with Settings → Mute alarm sounds.
  - **Quit Sol** — the way to fully exit while close-to-tray is on; it saves and quits.
  - **While an alarm rings**, **Snooze 5 min** and **Dismiss alarm** jump to the top of the tray
    menu so it can be handled without opening the window.
- **An alarm always comes back to you:** when Sol reaches an alarm it starts the priority sound,
  brings the window back with the ringing overlay, and posts a critical **system notification** via
  `rune-notify` (Windows toasts / Linux `org.freedesktop.Notifications`) with **Snooze 5 min** and
  **Dismiss** buttons. Clicking the notification body brings Sol forward; Snooze/Dismiss act
  immediately without opening the window; the notification is removed whenever the alarm is handled
  from the window, tray or notification. The tray tooltip changes to `Sol — alarm: <label>` while
  ringing. On Windows Sol registers its AppUserModelID (`AntlersLabs.Sol`) and a `sol://` protocol so
  toast buttons reach the app even when hidden or not running; notification clicks wake the hidden
  event loop. Linux notification servers without action support still show the alert, and the
  window/tray buttons remain available.
- **Getting back to Sol:** click the tray icon / **Open Sol**, or launch Sol again — normal launches
  go through `rune::single_instance` (id `com.antlerslabs.sol`), so the second process hands the
  launch to the running one and exits while the hidden window is shown and focused again (the tray
  activation token is passed along on Wayland). The first close shows a one-time “Sol is still
  running” notification so nobody thinks their alarms vanished.
- **If the tray is unavailable** (or you turn **Keep alarms running when closed** off in Settings),
  closing the window quits normally. Settings shows a hint when no tray host is detected and any tray
  creation error inline. Headless, demo and test runs never create a tray icon or send notifications.
- No separate daemon or systemd unit is needed: the tray icon and scheduler live in the Sol process
  itself (a lightweight tray-only background process is not spawned).

### What's New (release notes & author)
- A dedicated **What's New** tab in the sidebar (also `Ctrl/Cmd+5`) shows the bundled release notes for
  the running build, newest first. Twenty-two releases are bundled: **v0.7.3** (MCP access in
  Settings with the MCP address, one-time keys and per-key revoke, plus the account-scoped remote
  MCP server for notes, to-dos, calendar events, alarms, shared items and notifications),
  **v0.7.2** (share to-dos and
  alarm groups with notifications, shared alarms that ring on recipients' devices, dismiss/snooze
  sync and shared reminders), **v0.7.1** (monthly-repeat
  alarms with a day stepper, Last day shortcut and last-day clamping for shorter months), **v0.7.0** (command
  palette, Quick Capture, calendar drag-and-drop with repeat scope, richer search and find,
  clipboard paste and inline Undo toasts), **v0.6.9** (Windows CI
  reliability: updater mock sockets are blocking-safe and read complete HTTP headers before
  routing, ending flaky Windows checks), **v0.6.8** (shared-page
  permissions stay steady during live collaboration — pushed content snapshots no longer overwrite
  your own edit/delete access, so the metadata and Delete button stop pulsing), **v0.6.7**
  (shared-page header controls stay steady during live permission changes by reserving the Delete
  action footprint), **v0.6.6** (larger multi-megabyte Ocean profile photos now load as avatars in the
  sidebar and Account window), **v0.6.5** (native Month and
  Upcoming calendar for events, dated to-dos and alarms with ICS import/export, reminders and
  view-only sharing; realtime WebSocket push with polling fallback; Keyline Icons duotone set;
  guarded event time inputs), **v0.6.4** (guarded time inputs
  with live 24-hour shaping and exact minute completion, plus tactile Hour / Minute alarm drum
  dials), **v0.6.3** (undo/redo, Trash and
  page history; due dates, reminders and repeating to-dos; up-to-2 MB attachments with R2 sync,
  Markdown/zip import/export and PDF export; threaded comments, @mentions and a notification
  inbox; the installable PWA at `/app`; GFM tables, strikethrough, nested lists and syntax-
  highlighted code blocks; automatic background updates that install on quit or next launch),
  **v0.6.2** (drag-and-drop sidebar rearranging with insertion feedback and cross-group page
  drops, plus sharing permissions — View only / Can edit / Can edit & delete with delete off by
  default), **v0.6.1** (production sync
  backend baked into official builds so end users need no setup), **v0.6.0** (Ocean accounts and
  local-first sync, internal invitations, live sharing, compact formatting toolbar and
  double-click sidebar rearranging), **v0.5.0** (groups for to-dos and alarms, spring transitions,
  ring glow & rolling digits), **v0.4.2** (clickable links,
  selectable/copyable Preview, scrollable Edit & SignPath signing pipeline), **v0.4.1** (Windows
  update-check TLS fix, reorderable pages & groups), **v0.4.0** (page groups in the sidebar),
  **v0.3.1** (actionable alarm notifications, SOL icon everywhere, clean custom Windows title bar),
  **v0.3.0** (Windows installer, cleaner fresh installs, new tagline), **v0.2.0** (background alarms
  & system tray, What's New tab, fixes) and **v0.1.0** (first release).
- **Author card** at the top: round initials avatar, name **Fahad Bhuiyan**, role **Author &
  maintainer**, handle **@eXeis-ixt**, **AntlersLabs** and the repository
  `github.com/AntlersLabs/sol`; each release also carries its own `By …` byline and a closing credits
  line. The `AUTHORS` / `RELEASES` lists in `src/releases.rs` are plain data so more authors or
  releases can be credited later; a unit test keeps the newest entry's version in sync with
  `Cargo.toml`.
- If the updater knows a newer release is available, a notice at the top of the tab explains that
  it is downloading/ready (installs automatically when Sol quits or restarts, or from the update
  buttons when automatic updates are off) and promises its notes once installed.
- The notes ship inside the binary, so the tab works offline and in demo/headless runs.

#### Alarm priorities → sound

Sounds are synthesized at 48 kHz mono in pure Rust (no audio assets, no platform sound APIs) and played
through Rune's cross-platform `AudioOutput` (PipeWire/PulseAudio on Linux, WASAPI on Windows). Each loop
repeats the phrase until you snooze or dismiss.

| Priority | Colour | Sound character | Phrase | Loop cadence | Gain |
| --- | --- | --- | --- | --- | --- |
| **Low** | Calm sky blue | Soft two-note bell (E5 → A5, slow decay) | 1.6 s | every 10 s | 0.55 |
| **Medium** | Warm amber | Rising three-note arpeggio (C5 → E5 → G5, triangle-ish) | 1.3 s | every 6 s | 0.68 |
| **High** | Vivid orange | Urgent triple beeps, twice (880 Hz, bright harmonics) | 0.9 s | every 3 s | 0.82 |
| **Critical** | Bright crimson | Alternating rising/falling siren (620 ↔ 1160 Hz, harmonics) | 1.8 s | every 1.5 s | 0.95 |

Priority is never colour-only: every badge, card row and the ring overlay carry a text label.

### Accounts & local-first sync (Ocean)
- **Optional cloud account, still local-first.** Sol always saves edits to `store.json` on this
device first; it works completely offline without signing in. Click **Sign in to sync** at the
bottom of the sidebar (or **Settings → Account → Manage**) to open the dedicated **Account**
window and sync notes, to-dos, alarms, groups and settings between devices.
- **Ocean is the default identity provider.** Sol opens Ocean in your system browser using a
backend-brokered OAuth Authorization Code + PKCE flow. The Ocean client secret stays server-side;
Sol stores the resulting per-device token in `sync.json` (owner-only permissions on Unix), while
the backend keeps only its SHA-256 hash. The
Account window, Ocean sign-in button, provider badge and sidebar/settings sign-in entries use the
official Ocean mark (`public/favicon.svg` from the Ocean repository, stored as
`assets/ocean-logo.svg` and rendered to `assets/icons/ocean-256.png`). Sign-in is written for non-technical users: one **Continue with Ocean** button, a clear **Check
your browser** step, and plain-language errors when something goes wrong — no server addresses or
raw connection messages. Callbacks return through the registered `sol://auth/callback` deep link.
- **Profile & device management.** The Account window shows your Ocean profile photo when one is
set (fetched without credentials from the Ocean `avatar_url`, including R2/S3-compatible HTTPS
links; initials are the fallback), name, email, Ocean badge, a friendly sync status (All caught up /
Syncing… / Sync paused) with **Sync now**, and a **Devices** list. You can sign out another device
individually, **Sign out other devices**, or **Sign out** this device; Settings keeps only a compact
account summary with a **Manage** / **Sign in** button.
- **Laravel for Rust backend + external PostgreSQL.** The backend lives beside this repository in
[`../sol-backend`](../sol-backend) (`/home/exeis10/Work/Code/rust/sol-backend`), not inside the Sol
repo. It provisions accounts by Ocean identity, manages hashed API tokens, refresh/session
revocation and account deletion, and stores per-account sync records and a change log in an
external PostgreSQL database (`DATABASE_URL`).
- **Incremental sync with realtime push.** While signed in, Sol opens an authenticated WebSocket
(`/api/ws`) for instant push hints (other-device changes, notifications, shares, comments and live
collaboration). Periodic HTTP catch-up remains as a fallback: every **30 seconds** when the socket
is offline and every **2 minutes** while it is healthy, plus immediately after sign-in,
pushed `sync_available` hints, and manual **Sync now**. Each entity is addressed by a stable
client UUID mapped to its local Sol id; only changed/new/deleted records are sent (up to 100 per
request), and remote changes are pulled incrementally after a cursor (500 per page). Deletions are
tombstones. Set `SOL_REALTIME_DISABLED=1` to force polling-only mode.
- **Safe first sync & conflict handling.** The first sync with an account is pull-only so existing
account data is merged before local data uploads; a pristine Welcome-only install is replaced by
existing cloud data instead of duplicating the welcome page. Last-write-wins per record uses
`(updated_at, device_id)` with deterministic tie-breaking, while edits made during an in-flight
request are preserved for the next batch. Token expiry triggers one transparent refresh and retry;
transient failures keep local edits and the session, while a hard session expiry asks you to sign
in again and keeps sync metadata for the same account.
- **In-app feedback.** The sidebar account row and Account window show `Synced 4 min ago`,
`All caught up`, `Syncing…`, `Sync paused`, or `Sign in to sync`; failures are translated into
short human messages (for example “Can’t reach sync right now. Check your internet connection and
try again.”) and never expose raw URLs, HTTP codes or OS errors. Session expiry preserves all
local data. See [`docs/SYNC.md`](docs/SYNC.md) for the full design, protocol summary, backend setup
and deployment notes.

### Sharing pages, groups, to-dos & alarms
- **Invite people already on Sol.** Every one of your pages has a **Share** button in its toolbar,
  and every page group has a **Share** button in the sidebar. Search for a Sol account by name or
  email, pick a suggestion and press **Send invite**. Only existing Sol accounts can be invited:
  unknown addresses are rejected with *No Sol account matches that person.* and nothing is stored.
- **Choose a permission for each person.** The Share dialog has a compact permission picker —
  **View only**, **Can edit** (default), or **Can edit & delete**. Delete is off unless you
  explicitly choose *Can edit & delete*; **Can edit** lets someone collaborate live without being
  able to remove the page. Each invitation and share row shows its permission, and clicking the
  permission pill on a row cycles between View only, Can edit and Can edit & delete at any time.
- **Invitations wait for acceptance.** Sending an invite lists the person as **Invitation
  pending** in the owner's dialog and appears under **Invitations** in the recipient's sidebar
  with **Accept** and **Decline** buttons. No access is granted until the recipient accepts;
  declining removes the invitation. The sender can cancel a pending invitation or revoke accepted
  access at any time from the same dialog — once accepted, the row changes from *Invitation
  pending* to *Has access*.
- **Groups share every page automatically.** When a group invitation is accepted, it gives the
  person access to every page in that group, including pages added later — you never need to share
  each page by hand. Moving a page out of the group removes group-based access automatically. A
  shared page's own Share dialog notes when it also belongs to a shared group; owners see a small
  share mark beside shared pages/groups.
- **Invitations and Shared with me.** Recipients get an **Invitations** section in the sidebar for
  pending page or group invitations (showing the sender and, for groups, how many pages are
  included). After accepting, shared items appear under **Shared with me** with each shared group
  and its pages, plus individually shared pages, attributed to the owner. Revoked, declined or
  deleted pages disappear on the next refresh, and if the page is open the live session closes
  with a friendly notice.
- **Live presence — inline cursors, not a status bar.** Opening a shared page (or your own shared
  page) shows collaboration where the work actually is, like a design canvas:
  - a compact **Live** pill in the page header with a green dot and overlapping collaborator
    avatars (overflow shown as `+N`); clicking it opens a quiet **Who's here** popover listing each
    person with a colored avatar, what they are doing (**Typing in the body**, **Editing the title**,
    **Viewing**) and a short quoted selection/context in curly quotes — no raw cursor pipes or
    verbose status copy;
  - in **Preview**, each collaborator's colored name flag sits directly on the paragraph, heading or
    list item they are on, with a subtle tinted rail, true inline selection highlights and a colored
    caret bar at their cursor;
  - in **Edit**, title and body fields show remote selection highlights, a colored caret bar at the
    collaborator's focus, and small colored name flags directly above the field being edited.
  Changes propagate immediately through the backend WebSocket push layer (`0.75s` collaborative
  presence/edit frames over the socket), with HTTP polling taking over automatically if the socket
  drops or the backend disables realtime (`REALTIME_ENABLED=false`). Concurrent edits use a
  base-checked push per field; the local edit is kept and retried against the new server text
  instead of being lost.
- **Permissions are enforced end to end.** A **View only** shared page opens the formatted Preview
  only — no Edit tab, body editor or formatting shortcuts, and a quiet **View only** pill — while
  still showing live presence and receiving the owner's edits. **Can edit** allows live collaborative
  editing and hides Delete (*Only {owner} can delete this page*). **Can edit & delete** adds the
  Delete button and states *You can edit or delete this page* (a deleted page is tombstoned on the
  owner's account and synced immediately so open sessions end). The backend ignores read-only
  pushes, keeps read-only viewers as Viewing in presence, rejects edits/deletes without permission
  with 403/ignored updates, and ordinary sync still only modifies the caller's own records.
- **Calm, non-technical sharing UI.** The Share dialog searches people by name or email with
  avatar suggestions, shows a recipient chip before sending, the **Invited people can** permission
  picker, and lists invitations and access with **Invitation pending** / **Has access** status,
  permission pills and **Cancel invitation** / **Revoke access** actions. Errors are plain language
  with **Try again** on failure. The Account window, sharing surfaces, cursor flags and popover use
  flat surfaces, solid collaborator colors and simple initials with no glow effects; the sidebar
  and notes tools show shared state quietly.

- **Comments, @mentions and notification inbox.** Every synced local or shared page has a
  **Comments** button (toolbar speech bubble) that opens a right-side drawer with Open/Resolved
  filters, threaded replies, quoted anchors, edit/delete and owner resolve/reopen. The composer
  supports `@` mentions with a collaborator suggestion popup, explicit mention IDs and Ctrl/Cmd+Enter
  to send. View-only recipients can read threads but get no composer or reply/edit/delete/resolve
  controls. The sidebar bell opens a **Notifications** popover (All/Unread, unread count, Mark all
  read) for mentions, comments, invitations, accept/decline and revoked access; clicking a
  notification marks it read and jumps to the page and comments. Threads and the unread badge are
  pushed live over the WebSocket while connected (with 30s/120s polling fallback). New
  mention/comment/invite alerts can also post a desktop notification while Sol is hidden in the
  tray (Settings → *Comment & invitation alerts*). Comments and notifications require an Ocean
  account.
- **Attachments, history and Trash across sharing.** Accepted readers can download attachments and
  read comments/history; only edit/delete recipients can upload attachments or comment, and delete
  permission governs moving the owner's page to Trash (permanent delete stays owner-only). Page
  history combines local snapshots with synced server revisions and actor attribution.

### MCP access (AI clients)
- **Enable MCP in Settings.** Toggle **Enable MCP** in Settings to reveal your account's MCP
  address (`…/api/mcp`) with a **Copy address** button. The panel lists personal access keys with
  **Generate key**, a one-time new-key card with **Copy key**, and a **Revoke** action on every key
  row. Generate as many keys as you need for different AI clients; each row shows whether it has
  read-only or read & write access.
- **Remote, account-scoped tools.** Signed-in accounts connect an MCP client (for example OpenCode
  or Claude) to the backend's Streamable HTTP endpoint with a personal `sol_mcp_…` key. Tools cover
  notes, to-dos, groups, calendar events, alarms, shared-with-you items and notifications. Every
  call is scoped to the key's Sol account and honours accepted sharing permissions; changes are
  validated through normal sync and reach your devices like ordinary edits. Keys are stored hashed
  on the backend and can be revoked immediately without signing out your devices.
- **Local toggle.** **Enable MCP** is saved in your Sol settings. Turning it off hides the MCP
  panel; existing keys stay active on the server until you revoke them.

### Settings, themes and shortcuts
- **Theme:** Dark (default), Light or System; follow-OS via `Cx::system_dark`, or cycle with the
  sidebar footer button. Two full palettes, same layout.
- **Alarm volume** (0–100 in steps of 10) with a segmented meter, and **Mute alarm sounds**.
- **Open Sol at startup** (on by default): launches Sol automatically when you sign in. On Windows it registers a
  per-user value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; on Linux it writes
  `~/.config/autostart/sol.desktop` (XDG autostart). Toggle it in Settings; any OS error is shown inline.
- **Keep alarms running when closed** (on by default): closing the window hides Sol to the system tray
  instead of quitting so alarms still ring (see **Background operation** above). Toggle it in
  Settings; turning it off makes the close button quit Sol.
- **Updates** section: shows the running version, update status, **Install updates automatically**
  (on by default), and **Check for updates**, **Update now** or **Restart now / Restart & update**
  as appropriate (see below).
- **Data** section shows the exact `store.json` path in real sessions.
- Toasts confirm actions (saved, pinned, snoozed, alarm set…); sidebar footer shows save state.

| Shortcut | Action |
| --- | --- |
| `Ctrl/Cmd+1` | Go to Notes |
| `Ctrl/Cmd+2` | Go to To-dos |
| `Ctrl/Cmd+3` | Go to Calendar |
| `Ctrl/Cmd+4` | Go to Alarms |
| `Ctrl/Cmd+5` | Go to What's New (release notes) |
| `Ctrl/Cmd+N` | New page / focus add-to-do / new event / new alarm (by active section; nothing on What's New) |
| `Ctrl/Cmd+S` | Save immediately |
| `Ctrl/Cmd+Shift+P` | Toggle Preview ↔ Edit in Notes |
| `Ctrl/Cmd+B` / `Ctrl/Cmd+I` / `Ctrl/Cmd+E` / `Ctrl/Cmd+Shift+E` | Bold / Italic / Inline code / Code block (Edit mode) |
| `Ctrl/Cmd+Shift+1/2/3` / `Ctrl/Cmd+Shift+8` / `Ctrl/Cmd+Shift+7` / `Ctrl/Cmd+Shift+9` / `Ctrl/Cmd+Shift+Q` | Heading 1–3 / Bullet / Numbered / Checklist / Quote (Edit mode) |
| `Esc` | Close settings or alarm editor / leave inline edit |
| `Enter` | Add to-do, save alarm field, commit inline edit, activate focused control |
| `Tab` / `Shift+Tab` | Move focus through controls |

Navigation and creation shortcuts are ignored while a modal or ringing alarm is open; `Ctrl/Cmd+S`
always works.

### Opening at startup

Sol is meant to be running when you need it, especially for alarms, so **Open Sol at startup** is
enabled by default:

| Platform | Mechanism | Where |
| --- | --- | --- |
| **Windows** | Per-user registry `Run` value (`REG_SZ`, quoted exe path) | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` → `Sol` |
| **Linux** | Freedesktop XDG autostart entry | `$XDG_CONFIG_HOME/autostart/sol.desktop` (default `~/.config/autostart/sol.desktop`) |

- On every real launch Sol reconciles the saved preference with the OS: enabled → entry is written
  (or refreshed to the current executable path); disabled → the entry is removed.
- `scripts/install-linux.sh` writes the autostart entry immediately (pointing at `~/.local/bin/sol`)
  unless you pass `--no-autostart`.
- Headless runs, demo fixtures, scripted snapshots and tests **never** touch startup entries.
- Windows users can review or disable it in Task Manager → Startup apps, or by turning off
  **Open Sol at startup** in Sol's Settings.

### Updating from GitHub Releases (automatic in-app updates)

Sol checks GitHub Releases itself and updates in place — no uninstall/reinstall, no admin rights:

1. **Check.** Every real launch starts a background check of
   `https://api.github.com/repos/<owner>/<repo>/releases/latest` (and re-checks every 6 hours while
   running). The network call never blocks the UI; headless/demo/test runs never make it.
2. **Automatic download (default).** With **Install updates automatically** on (the default),
   a newer tag starts a quiet background download immediately. The sidebar card shows
   **Downloading vX.Y.Z…** and then settles into a calm **Update vX.Y.Z ready — Installs when Sol
   quits or restarts.** state with an optional **Restart now** button; Settings shows the same
   status and an **Install updates automatically** switch. Turning the switch off uses the manual
   flow instead: **Update vX.Y.Z available** / **Update to vX.Y.Z** → **Restart & update**.
3. **Verified download.** The asset for your exact install is saved to `<data dir>/updates/`:
   - Windows: `Sol-<ver>-Windows-x64.exe`
   - Linux AppImage: `Sol-<ver>-x86_64.AppImage`
   - Linux standalone binary: `Sol-<ver>-x86_64-linux`

   The download is checked for expected size, executable magic (`MZ` / `ELF`) and, when GitHub supplies
   an asset digest, its SHA-256 checksum. Failures are shown in Settings and never break the app.
4. **Install on quit or next launch.** When automatic updates are on, a verified download is also
   recorded as `<data dir>/updates/pending-update.json`. On a normal quit (tray **Quit**, or closing
   when not hiding to tray) Sol saves your data and spawns the downloaded binary in helper mode
   without relaunching: it atomically replaces the old file (retrying briefly on Windows until the
   old `.exe` unlocks) and exits, so the next launch opens the new version. If the app was killed or
   the machine restarted before that, the next real launch applies the pending update before opening
   the window. Clicking **Restart now** / **Restart & update** does the same immediately with
   `--sol-apply-update <install target> <download> --launch`. Stale markers are discarded on launch.

Sol never force-restarts mid-edit or while an alarm is ringing: automatic installs wait for a normal
quit/restart. Read-only system installs (for example `/usr/bin/sol`) cannot replace themselves;
manual installs from GitHub Releases always work.

**TLS backends:** Linux builds use ureq's compiled-in rustls connector by default. Windows builds
attach the native-tls Schannel connector explicitly in http_agent — without that, ureq has no
default TLS backend and HTTPS checks fail with “no TLS backend is configured” (fixed in v0.4.1; if
you are on v0.3.1 or v0.4.0 on Windows, install v0.4.1 once manually, then in-app updates work).

**Which repository is checked?** Binaries built by the included workflows bake in
`SOL_UPDATE_REPO=${{ github.repository }}`, so they always track the repo they came from. A binary built
locally falls back to `anomalyco/sol`; override at runtime or build time with `SOL_UPDATE_REPO=owner/repo`
(and `SOL_UPDATE_API` for a mirror/test server).

**Releasing a new version:** bump `version` in `Cargo.toml` (e.g. `0.7.3`), commit, then push a tag
`v0.7.3` (or run the **Release** workflow with that tag). It builds and attaches
`Sol-0.7.3-x86_64.AppImage`, `Sol-0.7.3-x86_64-linux`, the Windows installer
`Sol-0.7.3-Windows-x64-Setup.exe`, the portable `Sol-0.7.3-Windows-x64.exe` and the Windows zip.
Existing installs see the new release on their next check and either download it automatically or
show the Update button when automatic updates are off; installation lands on the next quit/restart.

## Frequently asked questions (FAQ)

### Is Sol free and open source?
Yes. Sol is free under the **MIT license**, and the complete source is on
[GitHub](https://github.com/AntlersLabs/sol). There is no subscription, advertising or telemetry;
an Ocean account is optional and only needed for sync.

### Is Sol a good Notion alternative?
Sol is a lightweight, local-first **Notion-style alternative** for Windows and Linux. It focuses on
clean Markdown pages that open in a formatted Preview, to-do lists, collapsible groups and real
alarms, rather than team databases or block-based workspaces. Everything lives on your computer in
a local store, and optional Ocean sync keeps your own devices in step.

### Does Sol work offline?
Yes. Notes, to-dos, alarms, settings and groups are stored locally in a JSON file, and the app needs
no internet connection to run. Network access is only the GitHub Releases update check/download
(automatic background downloads can be switched off, and Sol still runs fully offline) and, if you
sign in, sync with the Sol backend you configure.

### Which platforms does Sol support?
Sol runs on **Windows 10/11** and **Linux**. Releases include a Windows installer, portable Windows
`.exe` and `.zip`, a Linux AppImage and a standalone Linux binary. There is no macOS build yet.

### Can I put pages, to-dos and alarms in groups?
Yes. Pages in the sidebar, to-dos in the To-dos list and alarms in the Alarms list can all be placed
in named, collapsible, reorderable groups. Groups can be renamed or deleted at any time; deleting a
group keeps every page, to-do and alarm and moves them back to Ungrouped. Page groups, to-do groups
and alarm groups are saved with your data.

### Do alarms ring when the Sol window is closed?
Yes. With **Keep alarms running when closed** enabled (the default), closing the window hides Sol in
the **system tray** and alarms keep their schedules. When an alarm is due, Sol brings the window
back with the ringing overlay and shows an actionable system notification with **Snooze 5 min** and
**Dismiss**. Alarms can be one-shot or repeat weekly, start on a chosen calendar date, and each of
the four priorities (Low, Medium, High, Critical) has its own synthesized sound.

### Does Sol sync between devices?
Yes, optionally. Sol is local-first and needs no account offline, but you can sign in with **Ocean**
from **Settings → Account & sync** to sync notes, to-dos, alarms, groups and settings through the
Laravel for Rust backend (`../sol-backend`) every 30 seconds. Local edits save immediately, deletions
sync as tombstones, and conflicts resolve per record with deterministic last-write-wins. See
[Accounts, sharing & local-first sync](docs/SYNC.md).

### Can I share pages, to-dos, alarms or a group and collaborate?
Yes. Pages, page groups, to-dos, to-do groups, calendar events, alarms and alarm groups each have a
**Share** button. Page/to-do sharing uses **View only**, **Can edit**, or **Can edit & delete**;
calendar events are view only; shared alarms are fully collaborative with no permission levels and
ring on every accepted recipient's device. Group shares automatically include items added later.
Invitations, accepts/declines, revocations and shared-group additions appear in the notification
inbox, and shared to-do reminders and ringing alarms also post desktop notifications. See
[Sharing pages, groups, to-dos & alarms](docs/SYNC.md).

### Can I share a page or page group and edit it live with someone else?
Yes. Sign in with Ocean, press **Share** on a page or page group, and find the other Sol account by
name or email. Pick their permission — **View only**, **Can edit** (the default; delete stays off),
or **Can edit & delete** — and send the invitation. Sharing a group automatically includes every
page in it (including pages added later). When either of you opens the page, a compact **Live**
avatar cluster sits in the header, colored name flags and caret bars mark where each person is in
the title or body, and clicking the cluster opens **Who's here** with what everyone is doing and a
clean quoted snippet. Edits appear on the other side within about a second. Only the owner (or
someone explicitly given delete access) can delete a page — the backend enforces it. See
[Sharing pages, groups, to-dos & alarms](docs/SYNC.md).

### Is there a Windows installer, and does Sol update itself?
Yes. The Windows release includes an Inno Setup installer (`Sol-<version>-Windows-x64-Setup.exe`)
with a Start Menu shortcut and uninstaller, plus portable builds. On both Windows and Linux, Sol
checks GitHub Releases automatically, downloads and verifies updates in the background, and installs
them when Sol quits or next starts (or immediately from **Restart now**); **Install updates
automatically** can be switched off in Settings for the manual Update / Restart & update flow.

### Is my data private?
Yes. Sol has no telemetry and keeps working data local in `store.json`; signing in with Ocean is
optional and only sends your workspace to the sync backend you configure. Pages and groups you
share are visible only to the Ocean accounts you add (and only the owner can delete them); shared
pages are not copied into recipients' `store.json`. See [Data and privacy](#data-and-privacy) for
exact file locations and update behaviour.

## Architecture

Everything is plain Rust. The app depends on the `rune` crate pinned to a `dev` revision
(`fe9b5cfd5409a32d66958d3ecad4645197ae2c75`), plus `rune-notify` and `rune-kit` (same pinned Rune revision; RollingText), `serde`, `serde_json`, `chrono`, `ureq` (HTTPS for update checks/downloads; rustls on
Linux/macOS, native Windows Schannel on Windows), `sha2` (checksum verification and PKCE),
`uuid` (sync entity ids/device ids), `url` (OAuth redirect/callback parsing), `tungstenite`
(WebSocket push client; rustls on Linux/macOS, Windows Schannel on Windows) and `winresource`
(Windows icon/version resources).
UI icons are static Keyline Icons (MIT, rounded `duotone` paths) embedded in `src/icons.rs` and drawn
with Rune shapes — no icon font, JavaScript or runtime icon package.

The cloud account/sync backend lives in the sibling directory `../sol-backend`
(`/home/exeis10/Work/Code/rust/sol-backend`), intentionally outside this repository:

```
sol/
├── Cargo.toml / Cargo.lock      pinned dependencies
├── build.rs                     Windows resource embedding (SOL icon, version info via winresource)
├── THIRD_PARTY.md               third-party attribution (Keyline Icons, MIT)
├── src/
│   ├── main.rs                  calls sol::entry::run()
│   ├── lib.rs                   module exports
│   ├── entry.rs                 AppSpec, scenes, shortcuts, poll and close hooks
│   ├── app.rs                   State, drafts, navigation, autosave, alarm lifecycle
│   ├── autostart.rs             Windows Run key + Linux XDG autostart (launch at sign-in)
│   ├── updater.rs               GitHub Releases check/download, pending auto-install marker + helper
│   ├── model.rs                 Note, Todo, Alarm, CalendarEvent, Priority, Repeat, Settings, Store + helpers
│   ├── alarm.rs                 pure scheduling: next occurrence, snooze, dismiss, due ordering
│   ├── calendar.rs              event recurrence/occurrence math, reminders, alarm aggregation, ICS import/export
│   ├── calendar_ui.rs           Calendar state: view/date navigation, event editor, reminders, ICS/export, shared-event viewer
│   ├── sound.rs                 pure PCM synthesis per priority + SoundEngine over AudioOutput
│   ├── storage.rs               atomic JSON persistence + corrupt-store recovery
│   ├── sync.rs                  Ocean PKCE helpers, sync/share/collab API, calendar_event sync/share records, mapping, LWW apply/pull, sync.json store
│   ├── realtime.rs              feature-flagged WebSocket push worker/state, reconnect/backoff, push event routing
│   ├── sharing.rs               sharing state, background workspace/share workers, live collab push/poll fallback & presence
│   ├── markdown.rs              block/inline Markdown parser (headings, lists, tables, code, strike)
│   ├── highlight.rs             dependency-free syntax tokenizer for fenced code blocks
│   ├── releases.rs              bundled release notes, sections and author credits
│   ├── format.rs                Markdown formatting actions, selection/line transforms, shortcut map
│   ├── undo.rs                  bounded per-change undo/redo slices for the local store
│   ├── history_store.rs         per-page local revision snapshots (history.json)
│   ├── reminders.rs             to-do reminder due/next scheduling helpers
│   ├── attachments.rs           content-addressed local attachment store, dedupe, size limits, GC
│   ├── transfer.rs              Markdown/zip import-export and workspace bundles
│   ├── pdf.rs                   pure-Rust A4 PDF exporter
│   ├── social.rs                comments, mentions, notifications and remote history state/workers
│   ├── theme.rs                 two Notion-like palettes + typographic scale
│   ├── tray.rs                  system tray + actionable alarm notifications (rune-notify)
│   ├── icons.rs                 Keyline Icons (MIT) rounded duotone paths drawn with Rune shapes
│   ├── widgets.rs               buttons, switches, checkboxes, pills, chips, empty states
│   └── views/
│       ├── mod.rs               window shell, sidebar, settings modal, toast
│       ├── notes.rs             page editor, compact formatting toolbar + shortcut sheet, formatted renderer, shared page view
│       ├── sharing.rs           Share dialog, live cluster & Who's here popover, inline cursor helpers, Shared-with-me sidebar
│       ├── releases.rs          What's New tab: release notes, author card, update notice
│       ├── history.rs           page history drawer
│       ├── comments.rs          comments drawer, mention popup and notifications inbox
│       ├── groups.rs            page-group dialogs (new/rename group, Move page to group)
│       ├── todos.rs             checklist page, schedule dialog and due/repeat pills
│       ├── calendar.rs          month/upcoming calendar, event editor/date picker, day & shared-event overlays
│       └── alarms.rs            alarm list, editor modal, ringing overlay
├── tests/headless.rs            end-to-end tests on App::headless_runtime
├── tests/sync_account.rs        mock-backend Ocean sign-in, interval sync, refresh & failure tests
├── tests/share_collab.rs        mock-backend group sharing, live presence/edits & delete-permission tests
├── tests/shared_items.rs        shared to-dos/alarms: permissions, ringing, dismiss/snooze, reminders, views & dialogs
├── tests/calendar.rs            Calendar CRUD, date picker, ICS, reminders and shared-event viewer tests
├── installer/
│   └── sol.iss                  Inno Setup script for Sol-<ver>-Windows-x64-Setup.exe
├── signpath/
│   ├── sol-binaries.xml         SignPath artifact config: Sol.exe + Inno Setup engine
│   └── sol-setup.xml            SignPath artifact config: the installer
├── scripts/
│   ├── verify.sh                fmt + clippy + tests + build + snapshots + scripts + tree checks
│   ├── check_trees.py           accessibility/element-tree assertions
│   ├── windows-installer.ps1    Inno Setup build + SignPath prepare/finish/install modes
│   ├── install-linux.sh         installs binary, desktop entry, SOL icons and XDG autostart
│   ├── build-appimage.sh        packages the AppImage (+ standalone Linux binary) into dist/
│   └── headless/*.json          scripted input replays
├── docs/
│   ├── SIGNPATH.md              Smart App Control explanation + SignPath Foundation setup
│   ├── SYNC.md                  Ocean accounts, local-first sync design, backend setup & protocol
│   └── screenshots/             committed headless renders
├── assets/
│   ├── SOL logo.svg             original app logo (blue square, white S)
│   ├── ocean-logo.svg           Ocean mark copied from ocean/public/favicon.svg
│   └── icons/                   sol-64…512.png + sol.ico, ocean-256.png (rendered from Ocean favicon)
└── .github/
    ├── actions/signpath/action.yml  upload temporary artifact -> SignPath sign -> download signed files
    └── workflows/
        ├── ci.yml               Linux tests + AppImage/binary artifacts; Windows tests + .exe artifacts
        └── release.yml          on v* tags / manual: builds both, signs Windows when configured, publishes
```

### Key design decisions

- **Background alarms without a separate daemon.** The single Sol process owns the tray icon
  (`rune::Tray`, with a `Waker`-driven command channel drained in `poll`) and hides/reopens its window
  through `AppHandle` (`on_close_request` returns `Defer` + `hide()`; the tray's Open calls `open()` or
  `activate(token)` on Wayland). Rune's hidden-window polling keeps alarm timers and the sound pump
  alive, so there is no second executable to install or keep in sync, and no duplicate alarm engine.
- **Branding:** the app icon is the supplied `assets/SOL logo.svg` (blue rounded square with the white S), installed as scalable + PNG icons on Linux, with `assets/icons/sol.ico` embedded into `Sol.exe` (winresource) and used for the Windows installer/shortcuts. `rune::set_app_icon` sets the live window/taskbar icon from `sol-256.png`, and Windows draws Rune's custom title bar with native caption buttons and no top-left app icon/title. The same logo is embedded as the sidebar brand mark (`brand-logo`) via Rune's image cache; the sidebar tagline reads **Project of Lab's rat division**.
- **Started from `examples/hello` and grew cleanly.** The project keeps its shape: `#![forbid(unsafe_code)]`,
  one owned `State`, a pure `view(&State, &mut Cx<State>) -> El`, an `AppSpec` with scenes, and
  `rune::run`.
- **Pure core, thin shell.** `model`, `alarm`, `sound` (synthesis), `markdown` and `storage` have no Rune UI
  code and are unit-tested; `format` is a small command layer over Rune `TextEdit` selections, also unit-tested.
  Views are pure functions of `State`; handlers call small `State` methods.
- **Drafts in state, autosave on the way out.** Rune `TextEdit` buffers for notes, the add-input, inline
  to-do editing and alarm fields live in `State`. `poll` copies note/rich-draft edits into the `Store`,
  marks it dirty, and writes JSON ~0.5 s after the last change (with a logical-clock wake so it never waits
  for another mouse move). Closing or quitting flushes pending changes.
- **Fresh vs demo content.** Real first-run data folders use `Store::fresh` — one Welcome page and
  zero todos/alarms. `Store::seeded` (5 notes, 7 to-dos, 5 alarms) is only the demo fixture for
  screenshots, the showcase and headless tests; existing stores are never overwritten.
- **Deterministic headless runs.** `State::init` checks `rune::is_headless()`: scripted/snapshot runs load
  a demo store on a fixed local clock (25 Dec 2026, 08:30:30) with disk and audio disabled. Nothing in
  `--snap`, `--tree` or `--script` touches your real data file or audio device. Real runs load the user's
  data and play sound; tests construct `State::demo()` / fixtures explicitly on the headless runtime.
- **Alarm time semantics.** A pure `next_occurrence` works on local civil time (weekly bitmask or next
  one-shot) and is converted through `chrono::Local` at the boundary, handling DST gaps/ambiguities.
  Each alarm has a *handled* baseline (session start, or when it was dismissed/edited/toggled); the first
  occurrence after that baseline that is `<= now` is due. That makes sleep/wake, clock jumps and queued
  alarms deterministic and testable with injected clocks.
- **Audio never crashes the app.** `SoundEngine` lazily opens one `AudioOutput` (48 kHz mono f32), pushes
  the priority phrase, refills on the priority cadence, and records open/push errors as an overlay note.
  Tests and demo runs never touch audio hardware at all.
- **Persistence with a safety net.** `<data dir>/store.json` is written atomically (temp file + rename).
  A corrupt or newer-schema file is copied to `store.json.bak` and replaced with seed content plus a
  visible notice; loading also repairs out-of-range values and the id counter.
- **Local-first sync beside the store, not inside it.** `store.json` remains the source of truth for
  local edits and autosave; `sync.json` separately holds the Ocean session token, device id, cursor,
  UUID↔local-id mappings and server baseline. A background worker talks to the Laravel for Rust
  backend every 30 s; the UI applies validated changes to local ids, keeps concurrent edits, and
  resolves conflicts per record with `(updated_at, device_id)` last-write-wins. The backend keeps
  accounts/Ocean identities, hashed API tokens and PostgreSQL sync tables externally.

## Build and run

Prerequisites: Rust 1.99+ (stable; developed on 1.100) with `cargo`, and the Rune runtime libraries for
your platform.

- **Linux (Arch):** `sudo pacman -S libxkbcommon wayland` (plus Vulkan drivers; Rune falls back to its
  CPU first-frame painter when no Vulkan driver is available, and headless runs need no display server).
- **Linux (Debian/Ubuntu):** `sudo apt-get install libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 mesa-vulkan-drivers`.
- **Windows:** MSVC toolchain (`x86_64-pc-windows-msvc`); Rune's `windows-media` feature (enabled by
  default) provides WASAPI audio output. No extra system libraries are needed beyond the Visual Studio
  C++ build tools rustup prompts for.

```sh
cargo run                 # debug build with the headless CLI available
cargo run --release       # optimised build
cargo test                # unit + headless integration tests
```

### Cloud account & sync backend

Sol's optional account/sync API is a separate Laravel for Rust + PostgreSQL project in
`../sol-backend` (outside this git repository). It uses **Ocean** as the default identity provider
and stores sync data in the external database configured by `DATABASE_URL`. See
[`docs/SYNC.md`](docs/SYNC.md) for the full setup, API contract and security notes; the backend's
`README.md` has the complete endpoint and deployment reference. It ships a multi-stage `Dockerfile`
(non-root runtime, `/api/health` healthcheck, migrations on startup) plus Compose manifests for
**Dokploy** with an external PostgreSQL service or an optional bundled PostgreSQL. For local
development, run the backend on `http://127.0.0.1:8000` (the local dev default). Official release
builds bake in `https://sol-backend.kprsoftware.com` via `SOL_DEFAULT_BACKEND_URL`, and
`SOL_BACKEND_URL` overrides the backend at runtime when testing another deployment.

### Install on Linux (current user)

```sh
scripts/install-linux.sh
# → ~/.local/bin/sol
# → ~/.local/share/applications/sol.desktop
# → ~/.local/share/icons/hicolor/{scalable,64x64,128x128,256x256,512x512}/apps/sol.*  (SOL logo)
# → ~/.config/autostart/sol.desktop   (Sol opens at login; skip with --no-autostart)
```

Then launch **Sol** from your app launcher or run `sol`; it will also start automatically at your next
login. On Windows, the installer (`Sol-<version>-Windows-x64-Setup.exe`) installs **Sol** into your user
Programs folder with a **Start Menu shortcut** (searchable in Windows Search), an optional desktop
shortcut and an uninstaller; it registers itself to open at sign-in (toggle **Open Sol at startup** in
Settings to turn that off).

### Build release artifacts (AppImage & Windows .exe)

**Linux AppImage (x86_64):**

```sh
scripts/build-appimage.sh
# → dist/Sol-0.7.3-x86_64.AppImage  (~25 MB, self-contained)
# → dist/Sol-0.7.3-x86_64-linux    (standalone binary used by the updater)
```

The script builds the release binary, assembles a standard AppDir (binary, `AppRun`, desktop entry,
SOL logo as scalable SVG + 64–512 px PNGs, AppStream metadata) and packages it with the official
`appimagetool` (downloaded once to `target/tools/` and run with `APPIMAGE_EXTRACT_AND_RUN=1`, so no
FUSE is needed to build). Run the result directly:

```sh
./dist/Sol-0.7.3-x86_64.AppImage
# no FUSE on your system? APPIMAGE_EXTRACT_AND_RUN=1 ./dist/Sol-0.7.3-x86_64.AppImage
```

Inside the AppImage, **Open Sol at startup** registers the AppImage file itself (via the `APPIMAGE`
environment variable), not its temporary mount path.

**Windows installer & portable `.exe`:**

- Release builds use the Windows GUI subsystem (`#![cfg_attr(all(windows, not(debug_assertions)),
  windows_subsystem = "windows")]` in `src/main.rs`), so **no terminal window opens** when Sol starts.
- **Icon & title bar:** `build.rs` uses `winresource` to embed the SOL icon (`assets/icons/sol.ico`)
  and version metadata into `Sol.exe`, and `entry::app()` calls `rune::set_app_icon` with the
  256 px SOL PNG, so Explorer, the taskbar, Alt+Tab, Start Menu and the window all show the SOL logo.
  Windows uses Rune's custom title bar (`App::titlebar`, 36 pt band drawn in the view with drag and
  native minimize/maximize/close caption buttons at the right) — no generic executable icon or
  duplicate “Sol” title in the top-left corner. Linux also gets the window icon via `set_app_icon`.
- **No console window:** CI checks the PE optional header of `sol.exe` and fails unless Subsystem is
  `2` (Windows GUI).
- **Code signing (SignPath Foundation):** Windows releases up to **v0.4.1** — and any later build
  made before SignPath is configured — ship unsigned, so Windows **Smart App Control** blocks the
  download (“could not verify its publisher”). The Release workflow
  is wired to sign Windows artifacts through the free **SignPath Foundation** OSS program: request 1
  signs `Sol.exe` and Inno Setup's engine/uninstaller, the installer is then compiled with that
  signed engine (so its temporary self-copy and the installed uninstaller are signed too; signing
  only the outer `Setup.exe` is not enough for Smart App Control), and request 2 signs the final
  installer. The signed `Sol.exe` is also packaged into the portable `.exe` and the zip. Signing
  activates when the repository variable `SIGNPATH_ORGANIZATION_ID` (plus `SIGNPATH_PROJECT_SLUG`,
  `SIGNPATH_SIGNING_POLICY_SLUG` and the `SIGNPATH_API_TOKEN` secret) is set after SignPath approves
  the project; without those, releases remain unsigned. See
  [`docs/SIGNPATH.md`](docs/SIGNPATH.md) for the application checklist, SignPath project setup,
  artifact configurations and signature verification.
- **`Sol-<version>-Windows-x64-Setup.exe`** is built with **Inno Setup** from `installer/sol.iss`: it
  installs `Sol.exe` (plus `Sol.ico`, README and LICENSE), creates the **Sol** Start Menu shortcut
  (searchable in Windows Search), offers an optional desktop shortcut, removes the old startup entry
  on uninstall, and registers an uninstaller in **Settings → Apps**. It installs per-user without
  admin rights (`PrivilegesRequired=lowest`) and closes a running Sol via Restart Manager before
  replacing files.
- On a Windows machine, `cargo build --release` produces `target\release\sol.exe`; the
  Release workflow runs `scripts/windows-installer.ps1` (`unsigned` mode, or `prepare-signing` →
  `finish-signing` → `install-setup` when signing is configured), which invokes `ISCC.exe
  installer\sol.iss /DAppVersion=<version>` (installing Inno Setup with Chocolatey if the runner
  doesn't already have it) and packages the portable
  `Sol-0.7.3-Windows-x64.exe` + `Sol-0.7.3-Windows-x64.zip` (containing `Sol.exe`, README, LICENSE
  and `Sol.ico`).

**GitHub Actions** (`.github/workflows/`):

| Workflow | Trigger | Output |
| --- | --- | --- |
| `ci.yml` → Linux | push, PR, manual | fmt, clippy, `scripts/verify.sh` (tests, snapshots, flows, trees, SEO); uploads the docs screenshots artifact. No AppImage/binary build. |
| `ci.yml` → Windows | push, PR, manual | fmt, clippy, `cargo test` (including the Windows startup registry test). No release build or installer. |
| `release.yml` | tag `v*` or manual dispatch with a tag | builds the Linux AppImage + standalone binary and the Windows exe/installer on native runners (with `SOL_UPDATE_REPO` baked in), signs the Windows exe/uninstaller-engine/installer through SignPath when configured (`docs/SIGNPATH.md`), and creates/updates a GitHub Release with the AppImage, Linux binary, Windows installer, portable `.exe` and zip |

**Build caching:** CI and Release both wrap `rustc` with `sccache` using the GitHub Actions cache
backend (`SCCACHE_GHA_ENABLED=true`, `RUSTC_WRAPPER=sccache`), so individual crates compile once
across debug and release runs. CI test jobs also keep `Swatinem/rust-cache` with explicit
per-OS `sol-<os>-debug` keys and `save-if` limited to `main`/tags; Release build jobs do not
restore debug `target/` caches. Thin LTO remains enabled (`lto = "thin"`) to keep runtime
performance; benchmark before changing it.

The CI workflow runs tests/lints on every push and PR; artifact builds happen only in the Release
workflow on a `v*` tag (or manual **Release** dispatch), which publishes the five files as
downloadable GitHub Release assets. `v0.7.3` is the latest release (after `v0.7.2`, `v0.7.1`, `v0.7.0`, `v0.6.9`, `v0.6.8`, `v0.6.7`, `v0.6.6`, `v0.6.5`, `v0.6.4`, `v0.6.3`, `v0.6.2`, `v0.6.1`, `v0.6.0`, `v0.5.0`, `v0.4.2`, `v0.4.1`, `v0.4.0`, `v0.3.1`, `v0.3.0`, `v0.2.0` and the initial `v0.1.0`),
each published with the AppImage, Linux binary, Windows installer, portable `.exe` and zip.

## Checking it headlessly

Rune renders and drives the real app with no window or display server. Debug builds expose its CLI:

```sh
# one rendered frame per scene
target/debug/sol --scene notes --snap out.png --settle
target/debug/sol --list-scenes

# element + accessibility tree
target/debug/sol --scene ring-critical --tree tree.json --settle

# replay real clicks/typing, snapshot at a mark
target/debug/sol --scene notes --script scripts/headless/notes.json \
    --snap flow-notes.png --at mark:preview --settle

# one-shot full check: fmt, clippy, 233 tests, 69 scene snapshots, 4 scripted flows, 2285 tree assertions
scripts/verify.sh
```

Registered scenes: `notes`, `notes-edit`, `format-shortcuts`, `links`, `markdown`, `markdown-light`, `groups`, `preview`, `light`, `todos`, `todo-groups`, `todos-light`, `todos-empty`, `todos-shared`, `calendar`, `calendar-upcoming`, `calendar-light`, `calendar-editor`, `alarm-monthly`, `calendar-drag`, `calendar-scope`, `command-palette`, `quick-capture`, `note-find`, `search`, `undo-toast`, `alarms`, `alarm-groups`, `alarms-shared`,
`alarms-light`, `alarm-editor`, `new-alarm`, `alarm-calendar`, `weekdays`, `snoozed`, `ring-low`, `ring-medium`,
`ring-high`, `ring-critical`, `ring-shared`, `settings`, `settings-light`, `settings-account`, `account`, `account-signin`, `account-browser`, `sharing`, `sharing-search`, `invitations`, `arrange`, `drag-reorder`, `shared-page`, `shared-readonly`, `shared-people`, `shared-edit`, `share-todo`, `share-alarm`, `trash`, `history`, `todo-due`, `todo-schedule`, `image-preview`, `comments`, `notifications`, `empty`, `update-available`, `update-ready`, `settings-update`, `releases`.

### What was verified on the development machine (Linux)

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: clean.
- **`cargo test`:** 173 unit tests (model incl. **fresh vs demo store, page / to-do / alarm groups / reordering / orphan repair / old-store migration**, storage incl. **fresh-install
  seed content**, alarm scheduling incl. calendar dates, weekly start dates and monthly repeat clamping (31st → Feb 28/29, Apr 30; start-date bounds; dismissal/snooze), sound synthesis, markdown
  incl. italic/nested styles, **links: markdown labels, bare URLs, punctuation trimming, schemes**, app state incl. to-do priorities/sorting/reordering, **formatting
  commands** for inline/block styles/toggling/selections, **release-notes data/author credits/initials
  and version sync**, **tray event→command mapping, ringing menu layout, protocol notification
  links**, theme, icons, startup registration quoting/AppImage target/entry handling, updater
  version/asset/digest/helper logic, **GUI subsystem/resource build script, Windows Schannel TLS connector**,
  **sync PKCE RFC vector, callback parsing, friendly error mapping, backend URL resolution, sharing permission defaults/labels/cycling, avatar URL safety and multi-megabyte avatar downloads, session list parsing, planning, mapping, conflicts, tombstones, state storage, undo/redo slices, history store, reminder scheduling, repeat date math, attachment ingest/GC, Markdown/zip import-export, PDF output and recurrence sync dedupe, **realtime WebSocket URL/worker subscribe/collab/reconnect, pushed collab page handling with per-viewer permission preservation, stale revision guards, fallback timers and notification refresh**, **syntax tokenizer for Rust/Python/JS/JSON/Shell/HTML/CSS/SQL/YAML/TOML/C-like, strikethrough and GFM tables, nested list depth, updater pending markers/auto-install validation/write checks, time input shaping/range caps**, **calendar occurrence expansion (daily/weekly/monthly/yearly, month-end clamping, multi-day all-day), alarm aggregation, reminder anchors/dedupe, ICS import/export and `calendar_event` sync mapping including `excluded_ms`), **in-page find match ranges, Quick Capture natural date/time parsing, tray Quick capture command, undo slices including calendar events, monthly alarm editor/save, calendar monthly alarm occurrences and alarm sync payload monthly_day**) + 60 headless integration
  tests on `App::headless_runtime` (30 in `tests/headless.rs` + 5 calendar UI/ICS/reminder/shared-event/time-guardrail/drag-and-repeat-scope tests in
  `tests/calendar.rs` + 3 mock-backend account/sync tests in
  `tests/sync_account.rs` + 3 mock-backend sharing/invitation/permission/collab tests in
  `tests/share_collab.rs` + 6 shared to-do/alarm permission/ringing/dismiss/snooze/reminder/view/dialog/editor tests in
  `tests/shared_items.rs` + 5 in `tests/features.rs` for undo/trash/history, to-do scheduling and
  reminders/recurrence, attachments/export/import/PDF and read-only/shared undo + 1 mock-backend
  comments/mentions/notifications/history test in `tests/social.rs` + 7 UX tests in `tests/ux.rs` for command palette keyboard/search/actions, Quick Capture modes + tray command, clipboard image/file paste, undo toasts restoring to-dos and events, richer sidebar search and in-page find Preview/Edit selection):
  **page groups (create via New group dialog + validation/Esc, new page in group, move via picker,
  create group from picker, rename, collapse/expand, search across collapsed groups, move to
  Ungrouped, delete group keeping pages)**, **drag-and-drop and double-click sidebar rearrange mode
  for pages within a group and groups among each other (source dimming, drop target highlight +
  insertion line, before/after placement, dragging pages onto group headers with collapsed-group
  expansion and cross-group moves, inline double-click controls, arrow keys, Done/Escape, order
  persistence, no dragging or controls while searching)**, **to-do groups (create, New to-do in group with sticky target, target picker,
  move existing to-do, create group from picker, group reorder, manual reorder within a group,
  rename, collapse, ungroup, delete keeping to-dos)**, **alarm groups (create, Group chips in the
  alarm editor, move via picker, rename, collapse, group reorder, ungroup, delete keeping alarms)**,
  **motion & effects (modal entrance + settle, theme colour spring, toast entrance, Preview ↔ Edit
  and section transitions, rolling countdown presence, continuous ring pulse settling on dismiss)**,
  **Preview links (markdown and bare URL click → URL request, accessible link nodes),
  drag-select across paragraphs + Ctrl/Cmd+C to a memory clipboard, Ctrl/Cmd+A whole-preview copy
  with list prefixes, long Edit body wheel scroll and caret-follow typing, **Markdown tables with
  column headers/cells, nested list indentation and code-block Copy without line numbers**,
  navigation and Cmd/Ctrl shortcuts, **fresh install = one Welcome page, zero demo todos/alarms, Lab's
  rat division tagline**, **What's New tab via Ctrl+5 and the sidebar (twenty releases, release
  highlights, author card, byline, update notice, no-op Ctrl+N)**, **system-notification action clicks
  (Snooze 5 min / Dismiss control the ringing alarm, body click opens the hidden window, tray alarm
  commands)**, notes CRUD/search/typing, **notes opening in Preview by default,
  Ctrl+Shift+P → Edit, compact single-row formatting toolbar with accessible labels + tooltips and the
  Formatting shortcuts sheet, Ctrl+B/Ctrl+I
  nested bold-italic, selection transforms, toolbar toggles, empty-page Start writing**, to-dos
  add-with-priority, priority-sorted and manual reordered lists, complete-vanishes-from-Active and moves
  to Completed, un-tick returns to Active, inline edit/delete/clear, **live countdown ticking every
  second and arming per-second wakes**, alarm editor validation/steppers/priority/days, **calendar date
  picking (month navigation, past-day blocking, future-time validation, saved date)**, alarm ring →
  snooze → re-ring → dismiss, one-shot self-disable, priority-ordered queued rings, theme/settings dialog
  (including toggling **Open Sol at startup** and **Keep alarms running when closed** without touching
  the OS in headless mode), autosave + reload round-trip, corrupt-store recovery, **weekly alarm
  start-date editing via its calendar**, close-to-tray state machine (hidden window, tray commands
  drained by poll: Open/Mute/Snooze/Dismiss/Quit/HostShown, hidden alarm still rings and reveals the
  window, setting off turns close back into quit), **update check → automatic background download
  with SHA-256/Digest verification → quiet ready state + pending marker → Settings switch off/on
  clears/restages the pending install (and enabling it while available starts downloading) → manual
  Update button + Restart & update flow**, and
  up-to-date / 404 error paths against a local mock GitHub API. The account/sync integration tests
  run against a local mock Sol backend: Ocean PKCE sign-in/cancel/state checks/sign-out, first
  pull-only then upload with UUID group references, 30-second interval pull, remote edit/tombstone,
  transparent token refresh, hard session expiry, inline sync failure UI, and local-first data
  preservation. The three sharing/invitation/permission/collab integration tests run simulated signed-in apps
  against a mock backend: owner searches people by name and email with suggestions, unknown
  accounts are rejected, pending invitations can be cancelled by the owner, the recipient declines
  one invitation and accepts another (access starts only after acceptance and a group brings in
  every page), accepted and pending states refresh in the owner dialog, accepted group and page
  access can be revoked, and a complete permissions flow verifies the default Can edit (no delete),
  View only preview-only UI and blocked Edit shortcut, live upgrade to Can edit with server-accepted
  edits, live upgrade to Can edit & delete with a working Delete button, and permission cycling on
  share rows. Live sessions cover presence (typing, field and selection snippets), two-way edits
  into drafts and the owner's store, popover/field flags, and revoking access while a page is open.
  The calendar integration tests cover Month/Upcoming navigation, day plus/day overlay, event
  validation, create/edit/delete, all-day multi-day date picker, repeats/colors/reminders, ICS
  import/export, one-shot reminder toast/dedupe, the read-only shared-event viewer/share dialog,
  and dragging one-off/all-day/repeating events between day cells with repeat-scope save, move,
  delete, occurrence exclusions and undo. The UX integration tests cover the command palette,
  Quick Capture natural-language parsing/creation, tray Quick capture, clipboard image/file
  attachment paste, undo toasts restoring deleted to-dos/events, global sidebar search across
  pages/to-dos/events/alarms and in-page find Preview counts plus Edit selection; the monthly alarm
  UI test covers the mode button, day stepper, Last day shortcut, hint wrapping and save/edit round-trip. All green.
- **`scripts/verify.sh`:** renders every scene (69 snapshots + 4 scripted flows = 73 PNGs in
  `docs/screenshots/`, including the compact Edit toolbar and Formatting shortcuts sheet, the
  Account window's profile/sign-in/browser-waiting states, the group Share dialog with pending vs
  accepted statuses, the permission picker and per-row permission pills, name/email search
  suggestions, sidebar Invitations with Accept/Decline, double-click rearrange controls,
  drag-and-drop insertion feedback, a shared page with inline flags/caret bars, a view-only shared
  page (`shared-readonly-dark.png`), the **Who's here**
  popover and shared Edit mode with remote highlights, plus rich Markdown in dark and light themes
  with tables, nested lists, strikethrough and highlighted Rust/SQL code blocks), the native
  **Calendar Month (`calendar-dark.png`), Upcoming (`calendar-upcoming-dark.png`), light
  (`calendar-light.png`), event editor (`calendar-editor.png`), drag highlight (`calendar-drag.png`)
  and repeat scope prompt (`calendar-scope.png`)**, **shared to-dos and alarms in their lists and
  sidebars (`todos-shared-dark.png`, `alarms-shared-dark.png`), to-do/alarm share dialogs
  (`share-todo.png`, `share-alarm.png`) and the shared-alarm ringing overlay (`ring-shared.png`)**, **command palette (`command-palette.png`),
  Quick Capture (`quick-capture.png`), in-page find (`note-find.png`), global sidebar search
  (`search.png`), Undo toast (`undo-toast.png`) and monthly-repeat alarm editor (`alarm-monthly.png`)**,
  runs four scripted input replays (typing a
  page and previewing it; adding prioritised to-dos, completing one and opening Completed; filling
  and saving an alarm; snoozing a ringing alarm) and asserts **2285** a11y/element-tree checks
  across 57 scenes with `scripts/check_trees.py` (including the new shared to-dos/alarms, corresponding share dialogs and shared ringing overlay, UX, calendar and monthly-alarm scenes, Trash, history, due/repeat,
  schedule dialog, image preview, comments, notifications, Markdown/code and quiet update-ready
  scenes). It also validates the SEO landing page and
  metadata with `scripts/check_seo.py`.
- Snapshots were visually inspected (dark + light) for layout, alignment, overflow and icon rendering.
- Release build compiled and installed locally on Linux (binary, desktop entry, SOL icons and XDG autostart).
  A short real launch of the installed release binary stayed running and, with the autostart file removed
  beforehand, re-created `~/.config/autostart/sol.desktop` pointing at `~/.local/bin/sol` by itself.
- **Actionable notifications (real desktop smoke):** posted the alarm notification through `rune-notify`
  on the live Linux session bus while monitoring `org.freedesktop.Notifications`: the `Notify` call
  carried the Sol app name/icon, title/body, critical urgency, alarm group, and the `snooze` →
  **Snooze 5 min** / `dismiss` → **Dismiss** actions, and `CloseNotification` was sent when removed.
- **Background tray (real desktop smoke):** launched the real binary on Hyprland + quickshell; a new
  StatusNotifierItem registered on D-Bus (`Id=sol`, SOL icon pixmap, tooltip), closing its window
  through the compositor hid it while the process stayed alive, and invoking
  `org.kde.StatusNotifierItem.Activate` over D-Bus brought the window back (`mapped=True`).
  Launching a second Sol process while the first was hidden exited in 0 s and reopened the first
  process's window via single-instance handoff. Headless integration tests cover the alarm-while-hidden,
  tray-command and setting-off paths without touching D-Bus or audio.
- **Updater helper:** the real compiled binary was run as `sol --sol-apply-update <target> <new binary>` in
  a temp folder: it exited 0, replaced the target with the new binary, kept it executable and removed the
  staged download. The in-app HTTP flow was tested end-to-end against a local mock GitHub API server
  (no real GitHub call was needed; the real check path uses the same code with `api.github.com`).
- **Windows installer:** `installer/sol.iss` is compiled by Inno Setup in the Windows CI and Release
  jobs; CI asserts the `Sol-<ver>-Windows-x64-Setup.exe` file exists and uploads/publishes it with the
  portable exe and zip. Release builds use the Windows GUI subsystem so no console window opens.
- **Preview links, copy & editor scrolling (v0.4.2):** unit tests cover Markdown/bare URL parsing,
  punctuation trimming and non-web/code-span exclusion; the headless integration test
  `notes_preview_links_copy_selection_and_scrollable_editor` clicks both link forms, drag-selects
  across paragraphs and copies via a memory clipboard, checks Ctrl/Cmd+A copies list prefixes,
  wheel-scrolls a 70-line Edit body and verifies typing at the end scrolls the page to keep the
  caret in view. The new `links` scene renders `links-dark.png` (four clickable links, code span,
  quote and list) and its tree assertions; inspect the screenshot for accent/underline styling.
- **Groups & motion (v0.5.0):** the new `todo-groups` and `alarm-groups` scenes are rendered and
  checked (group headers, counts, reorder/rename/delete controls, New to-do/alarm rows, RollingText
  countdown). Headless integration tests `todo_groups_create_add_move_collapse_sort_and_delete`,
  `alarm_groups_create_assign_collapse_reorder_and_delete` and
  `motion_effects_modal_toast_theme_ring_and_mode_transitions` exercise the full UI flows and the
  entrance/colour/pulse transitions (asserting Rune keeps animating during loops and settles
  afterwards); screenshots were inspected for group layout, the ringing glow and gradients.
- **Ocean accounts & local-first sync:** backend `../sol-backend` tests green (19 feature tests +
  clippy) against local PostgreSQL using faked Ocean HTTP responses; Sol unit + mock-backend
  headless tests cover PKCE, account UI, interval sync, remote edits/tombstones, token refresh,
  session expiry and transient failure recovery; the Account window (`account.png`), sign-in
  welcome (`account-signin.png`), browser-waiting step (`account-browser.png`) and compact
  Settings account card were inspected. For local checking, `sol-backend` can run against a
  development Ocean stub (`scripts/dev-ocean.py`) offering two demo accounts (Alex and Sam); the
  backend includes Docker/Dokploy manifests, is deployed on Dokploy at
  `https://sol-backend.kprsoftware.com` with production Ocean at `https://ocean.kprsoftware.com`,
  and official Sol builds bake that backend URL in as their default.
- **Sharing, invitations, permissions, page groups & live presence:** the Share dialog
  (`sharing-dark.png`) with permission picker and per-row pills, name/email suggestions
  (`sharing-search-dark.png`), sidebar Invitations (`invitations-dark.png`), double-click
  rearrange controls (`arrange-dark.png`), drag-and-drop insertion feedback
  (`drag-reorder-dark.png`), shared page (`shared-page-dark.png`), view-only shared page
  (`shared-readonly-dark.png`), Who's here popover (`shared-people-dark.png`) and shared Edit mode
  (`shared-edit-dark.png`) were rendered and inspected. Backend tests (20 total, 4 sharing/collab)
  cover internal-account search, invitations/accept/decline/revoke, permission defaults
  (Can edit without delete), read-only ignored edits and presence downgrade, editable without
  delete, Can edit & delete recipient deletion via page and group shares, owner cancel/PATCH,
  group auto-pages, base-check conflicts and owner tombstones. Sol tests cover search
  suggestions, invitation states, permission picker/pill cycling, view-only UI enforcement,
  live permission upgrades, recipient delete, group automatic pages, live edits both ways,
  typing presence and revocation; the Share/Invitations/Shared with me/presence UI avoids
  gradients or glow effects and keeps non-technical copy.
- **MCP access & keys:** `flow-settings-mcp.png` and `flow-settings-mcp-keys.png` were rendered and
  inspected for the Enable MCP toggle, MCP address with Copy address, one-time key with Copy key,
  per-key read-only/read & write labels and Revoke actions. Sol tests cover the mock-backend
  Settings flow (enable, load, generate twice, copy address/key, revoke one and the current new
  key, clear one-time secrets on close, reload, disable, error text); backend tests cover MCP token
  management, scopes, JSON-RPC protocol, CRUD/sync round-trip and cross-account/shared-permission
  isolation.
- **Code signing wiring (prepared, awaiting SignPath Foundation approval):** `release.yml`,
  `.github/actions/signpath/action.yml`, `scripts/windows-installer.ps1`, `installer/sol.iss` and
  `signpath/*.xml` contain the two-request signing path for `Sol.exe` + Inno engine + installer,
  gated on `vars.SIGNPATH_ORGANIZATION_ID`. Workflow/action YAML parses and the artifact-config XML
  is well-formed locally; the signed path has not run on GitHub yet because the SignPath project
  must be approved and configured first (see [`docs/SIGNPATH.md`](docs/SIGNPATH.md)). Actual Smart
  App Control acceptance of a signed release remains to be confirmed on a Windows host.
- **AppImage:** `scripts/build-appimage.sh` built `dist/Sol-0.7.3-x86_64.AppImage` (25 MB) locally with
  `appimagetool`. Extracting it confirmed `AppRun`, `sol.desktop` (`Exec=sol`, `Icon=sol`), `sol.png`,
  the SOL logo SVG and a binary identical to the release build. A real launch (isolated
  `XDG_CONFIG_HOME`, `APPIMAGE_EXTRACT_AND_RUN=1`) stayed running and wrote an autostart entry pointing at
  the AppImage file itself. The GitHub workflows automate both this packaging and the Windows build;
  the CI workflow ran green on GitHub and each release's assets are built by the Release workflow's
  Linux and Windows jobs (with `release.yml` checking out the repo before publishing).

**Windows:** the Windows-specific app code is startup registration in `src/autostart.rs`
(`winreg` crate, `#[cfg(windows)]`), the GUI-subsystem attribute in `src/main.rs`, the Win32
tray commands through `rune::Tray` and actionable toast notifications through `rune-notify` in `src/tray.rs`, and
the Inno Setup installer script `installer/sol.iss` plus `build.rs` (winresource icon/version embedding).
Windows release builds use Rune's custom title bar with native caption buttons, and CI verifies the
PE subsystem is GUI (2). The whole library and tests are **cross-checked
for Windows** with `cargo check --target x86_64-pc-windows-gnu --lib --tests` (passes on this Linux
host). Rune handles windowing, GPU/CPU rendering and audio (WASAPI/Win32) on Windows, and
`rune::dirs` resolves `%APPDATA%\sol\store.json`. The updater compiles for Windows too (same
`ureq`/`sha2` code path with Schannel TLS; helper plan for `.exe`). The Windows job in
`.github/workflows/ci.yml` (and `release.yml`) runs `cargo fmt --check`, clippy, `cargo test`,
`cargo build --release` (with `SOL_UPDATE_REPO` baked in), stages `Sol-<ver>-Windows-x64.exe` +
`Sol-<ver>-Windows-x64.zip` and uploads them as artifacts / release assets. The CI workflow has run
successfully on GitHub (cold-cache ~31 min, mostly the Windows release build); the Release workflow
builds both platforms and attaches the assets to a GitHub Release. Actually launching/tray-testing
the `.exe` and observing the registry/Startup entry on real Windows hardware is still the one thing
not executed from this Linux machine (CI runs the tests and compiles the installer, but no desktop
session is available there to click through setup/uninstall).

## Data and privacy

- Working data stays on your machine in a readable JSON file:
  - Linux: `~/.local/share/sol/store.json` (honours `XDG_DATA_HOME` and `RUNE_DIRS_ROOT`)
  - Windows: `%APPDATA%\sol\store.json`
- If you sign in, account/sync state lives next to it in `sync.json` (device token, profile, cursor,
  UUID mappings and server baseline; `0600` permissions on Unix). Signing out clears the token but
  keeps local sync metadata so signing back into the same account resumes cleanly.
- Corrupt-file backups live next to them as `store.json.bak` / `sync.json.bak`.
- The first real launch starts with just a **Welcome to Sol** page and no to-dos or alarms; the richer
  demo content (5 pages, 7 to-dos, 5 alarms) is used only by the scripted/demo showcase and tests.
- No telemetry, and no account is needed to use Sol. Network access is limited to GitHub Releases
  update checks/downloads (automatic updates can be switched off) and, if you enable sync, your
  configured Sol backend (which uses
  Ocean for sign-in and your own external PostgreSQL database for storage).

## Limitations (by design for v1)

- Alarms ring while Sol is running — visible or hidden in the system tray — and while the machine is
  awake. Quitting from the tray (or disabling **Keep alarms running when closed**) ends the process;
  there is no separate OS service/daemon hosting alarms after a full quit. A snoozed/one-shot state
  saved before quitting is restored on next launch, and **Open Sol at startup** (default on) makes
  the app come up automatically after sign-in.
- Startup registration is per-user (no admin prompt). On Windows it is the standard `HKCU\...\Run` value;
  on Linux the standard XDG autostart file.
- Markdown Preview is intentionally small (see the list above); it is a read-only preview of the same
  plain-text body, not a block WYSIWYG document model. Edit mode still stores Markdown under the hood,
  but the formatting toolbar and shortcuts mean users never have to type or know the syntax.
- One desktop window; optional account sync syncs notes, to-dos, alarms, groups and settings per
  entity (last-write-wins), while shared pages add live presence and base-checked collaborative
  edits via WebSocket push with HTTP polling fallback (presence frames about every 0.75s; not a CRDT
  or character-level merge). The PWA companion still uses HTTP polling. A responsive
  installable **PWA companion** is served by the sync backend at `https://sol-backend.kprsoftware.com/app/`
  for quick capture, reading notes, ticking to-dos, offline queueing and an inbox; there is no
  native iOS/Android Rune app yet. PDF exports render images as labelled placeholders rather than
  embedded bitmaps; shared-page attachment downloads depend on the backend being reachable.
- The Windows job (and Windows `.exe` self-replace/relaunch and tray/notification paths) exists as
  code + CI configuration and was cross-checked with `cargo check --target x86_64-pc-windows-gnu
  --lib --tests`, but has not been executed on a real Windows host here.
- The tray icon relies on Rune's tray backend: Linux needs a StatusNotifierItem host (KDE, waybar,
  quickshell, etc.; GNOME needs an extension). Without a visible tray host the window still hides
  when closed; launching Sol again reopens it, Settings shows a no-host hint, or turn **Keep alarms
  running when closed** off to make closing quit. Alarm notifications go through `rune-notify`
  (Windows WinRT toasts with `sol://` protocol activation; Linux `org.freedesktop.Notifications`);
  where the notification server doesn't display action buttons, the ringing window and tray menu
  still offer Snooze and Dismiss. Clicking toast action buttons on a real Windows desktop has not
  been exercised from this Linux machine (Windows CI only builds/cross-checks the code).
- **Open Sol at startup** launches the normal window; closing it tucks Sol into the tray. Starting
  directly hidden into the tray at login is not implemented yet.
- Updates are automatic downloads plus install-on-quit/next-launch by default: Sol never
  force-restarts mid-edit or while ringing, and **Install updates automatically** can be turned off in
  Settings for the older click-to-download / **Restart & update** flow. Read-only system installs
  cannot self-replace. The Windows builds are currently unsigned (see above).

## License

MIT — see [LICENSE](LICENSE). UI icons from [Keyline Icons](https://keylineicons.com) (MIT) — see
[THIRD_PARTY.md](THIRD_PARTY.md).