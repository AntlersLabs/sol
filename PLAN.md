# Sol — Notes, Todos & Alarms (Rune) — Implementation Plan

> **Status:** implemented, verified and installed on Linux · **Target platforms:** Windows and Linux · **Language:** 100% Rust
> **UI framework:** [Rune](https://github.com/anomalyco/rune), pinned to `dev` rev `fe9b5cfd5409a32d66958d3ecad4645197ae2c75`

## 1. What we are building

**Sol** is a single-window, Notion-style desktop app that combines three tools in one workspace:

| Area | What the user gets |
| --- | --- |
| **Notes** | Notion-like pages: sidebar page list with search, create / pin / delete, page editor (title + multi-line body), autosave, a formatted **Preview** shown by default, and an **Edit** view with a formatting bar (visible `kbd` shortcut chips) plus keyboard shortcuts — headings, bullet/numbered/todo lists, quotes, code fences and inline bold/italic/code — so users need not know Markdown syntax. |
| **To-dos** | A clean checklist page: add a to-do inline (Enter to add), tick/untick with an animated checkbox, inline edit, delete, filter **All / Active / Done**, `Clear completed`, and a progress bar. Counts show in the sidebar. |
| **Alarms** | Real alarms with local time, label, one-shot or weekly repeat days, enable/disable, live countdown to the next ring, and **four priorities that each have a distinct sound, colour and cadence** (table below). Alarms ring in-app with an unmissable overlay offering **Snooze 5 min** and **Dismiss**, and loop their sound until handled. Includes a "test sound" button. |
| **Settings** | Theme (Dark / Light / System), alarm volume, mute, data-folder location. Keyboard shortcuts: `Ctrl/Cmd+1/2/3` switch sections, `Ctrl/Cmd+N` create (note / focus new to-do / new alarm), `Ctrl/Cmd+S` save now, `Esc` cancels editors and overlays. |

### Alarm priorities → distinct sounds

Each priority gets its own synthesized PCM phrase (no bundled audio files, no platform-specific sound APIs), its own loop cadence, its own accent colour, and a text label so it is never colour-only.

| Priority | Colour | Sound character | Phrase | Repeat cadence |
| --- | --- | --- | --- | --- |
| **Low** | Calm sky blue | Soft two-note bell (sine + soft decay) | ~1.6 s | every 10 s |
| **Medium** | Warm amber | Rising three-note arpeggio (triangle-ish, warm) | ~1.3 s | every 6 s |
| **High** | Vivid orange | Urgent triple beeps, doubled | ~0.9 s | every 3 s |
| **Critical** | Bright crimson | Alternating rising/falling siren with harmonics | ~1.8 s | every 1.5 s |

Sounds are generated in pure Rust as 48 kHz mono F32 PCM and played through Rune's cross-platform `AudioOutput` (PipeWire/PulseAudio on Linux, WASAPI on Windows). Headless runs and tests use Rune's silent backend automatically. When no audio device is available interactively, the ring overlay still appears and shows a quiet "audio unavailable" note instead of failing.

### Look and feel (Notion-like)

- Left **sidebar** (~240 pt): "Sol" workspace mark, three primary sections (Notes, To-dos, Alarms) with counts + vector icons, then context for the active section (pages list + search for Notes, summary for To-dos, next-alarm countdown for Alarms), and a footer with the theme toggle and Settings.
- Main **page canvas**: generous padding, clear page title, subtle dividers, hover-highlighted rows, 6–10 pt radii, pill badges for priority, animated checkboxes and switches, quiet empty states.
- **Dark palette by default**, with a complete light palette and System following the OS; built on Rune's `tok::theme` tokens plus a few Sol-specific surfaces/priority colours.
- **Real vector icons** drawn from inline SVG paths (plus, search, note, checklist, bell, trash, pin, sun/moon, gear, chevrons, close, snooze, play) — no text badges or emoji-as-icons.
- Accessibility is part of "done": every interactive control has a key, label/role and state (`checked`, `switch`, `selected`, `invalid`) so both screen readers and headless tests can drive it.

### Non-goals (explicitly out of scope for v1)

Cloud sync/accounts, collaborative editing, a block-based WYSIWYG document model with drag-reorder, arbitrary recurrence rules (weekly days + one-shot only), multiple alarms ringing at once (they queue; priority-sorted), a system tray/background service after the window closes, mobile/web builds.

## 2. Technical architecture

```
sol/
├── Cargo.toml                 # rune pinned to the dev rev; serde, serde_json, chrono
├── PLAN.md                    # this plan (checkboxes ticked as steps complete)
├── README.md                  # overview, screenshots, build/run/test/install, platform notes
├── src/
│   ├── main.rs                # AppSpec wiring, scenes, run(); hand-written from examples/hello
│   ├── app.rs                 # State (model + drafts + UI state), init/demo, poll, key handling, autosave
│   ├── model.rs               # Note, Todo, Alarm, Priority, Settings, Store; pure operations
│   ├── storage.rs             # JSON load/save via rune::dirs::AppDirs, atomic write, corrupt-file recovery
│   ├── alarm.rs               # pure scheduling: next occurrence, repeat days, snooze, due selection
│   ├── sound.rs               # pure PCM synthesis per priority + SoundEngine over rune::AudioOutput
│   ├── markdown.rs            # small line/inline parser for the Notes Preview mode
│   ├── theme.rs               # Sol palette (dark/light/system) on top of Rune tokens
│   ├── icons.rs               # inline SVG path constants + icon() helper
│   ├── widgets.rs             # shared Notion-like primitives (sidebar row, icon button, checkbox, chips, switch)
│   ├── views/
│   │   ├── mod.rs             # window shell: sidebar + content pane + ring overlay + settings dialog
│   │   ├── notes.rs           # notes list/editor/preview
│   │   ├── todos.rs           # to-do page
│   │   └── alarms.rs          # alarm page, editor, ringing overlay
│   └── (modules split so every source file stays well under 800 lines)
├── tests/
│   └── headless.rs            # integration tests on App::headless_runtime (clicks, typing, alarms, a11y tree)
├── scripts/
│   ├── verify.sh              # fmt + clippy + tests + headless snapshots/tree checks
│   ├── install-linux.sh       # installs release binary + .desktop entry for the current user
│   └── headless/*.json        # scripted input replays for CLI-driven checks
├── docs/screenshots/*.png     # committed headless renders (dark + light + every view + ring states)
└── .github/workflows/ci.yml   # Linux + Windows: cargo test, release build (not pushed without approval)
```

### Key design decisions

1. **Start from `examples/hello`.** Same shape: `#![forbid(unsafe_code)]`, `State` struct + `view(&State, &mut Cx<State>) -> El`, `rune::run(AppSpec { ... })`, and an in-file unit test pattern. Extended into modules as the app grows.
2. **One owned `State`, pure logic elsewhere.** `model.rs` and `alarm.rs` contain serializable data and deterministic functions (no UI, no syscalls), so they are exhaustively unit-tested. Views are pure functions of state.
3. **Text editing with Rune `TextEdit`.** Drafts live in `State` (title/body per note keyed by id, to-do edit fields, add-inputs, search); `poll` syncs them into the `Store`, marking it dirty. Switching notes/views never loses keystrokes.
4. **Persistence.** JSON at `AppDirs::new("sol").data()/store.json` (`~/.local/share/sol/` on Linux, `%APPDATA%\sol\` on Windows). Atomic temp-file + rename writes; a corrupt file is preserved as `store.json.bak` and replaced with seed data plus a visible notice. Debounced autosave (~500 ms after edits), immediate save on structural changes and on window close.
5. **Headless determinism.** `State::init()` detects `rune::is_headless()` and uses a rich demo fixture with persistence and audio disabled, so `--snap`, `--tree` and `--script` runs are reproducible and never touch the user's real data. Tests construct `State::demo()` directly. Real runs load/save the data file.
6. **Alarm timing.** Pure `next_occurrence(alarm, now_local_naive) -> NaiveDateTime` (weekly mask or next one-shot; strictly in the future). Converted to epoch ms with `chrono::Local` and armed through Rune's wake API (`tx.wake_at_unix`) so the app sleeps at rest. `poll` fires due alarms, queues additional due ones by priority, and owns snooze (now + 5 min) and dismiss (one-shots disable; weekly alarms advance to next week). Editing an alarm clears its stale snooze.
7. **Sound engine.** Pure `synth(priority) -> Vec<f32>` (enveloped oscillators, deterministic). `SoundEngine` lazily opens one `AudioOutput` at 48 kHz mono F32, pushes the phrase, waits for `free_frames`, and repeats every cadence while ringing; `stop()` flushes. Volume/mute are applied at push time; in headless mode no device is opened. Failures are captured as a status string, never a panic.
8. **Markdown preview** is a deliberately small, well-tested formatter: `#`/`##`/`###` headings, `-`/`*` bullets, `1.` numbered items, `- [ ]`/`- [x]` checkboxes, `>` quotes, fenced code blocks, `---` rules, and inline `code` + `**bold**`. It is a read-only alternate view of the same note body — no hidden document model.
9. **Cross-platform by construction.** No platform-specific code in the app: Rune abstracts windows/rendering/audio, `rune::dirs` abstracts data folders, `chrono::Local` abstracts local time. Linux is verified locally; Windows is covered by the same code path, Rune's Windows support, and a CI workflow we add (we cannot execute a Windows binary on this Linux host).

### Data model (sketch)

```rust
struct Store { schema: u32, notes: Vec<Note>, todos: Vec<Todo>, alarms: Vec<Alarm>, settings: Settings }
struct Note { id: u64, title: String, body: String, pinned: bool, created_ms: i64, updated_ms: i64 }
struct Todo { id: u64, title: String, done: bool, created_ms: i64 }
struct Alarm { id: u64, label: String, hour: u8, minute: u8, priority: Priority,
               repeat: Repeat, enabled: bool, snooze_until_ms: Option<i64> }
enum Priority { Low, Medium, High, Critical }
struct Repeat(u8)              // bitmask Mon..Sun; 0 = one-shot
struct Settings { theme: ThemePref, volume: u8 /*0..=100*/, muted: bool }
```

## 3. Step-by-step build plan

Each step is followed in order, ends with a green build/tests and (where visual) a headless snapshot inspected before moving on. Checkboxes are ticked in this file as work completes.

### Step 0 — Scaffold and pin Rune
- [x] Create standalone crate `sol` (edition 2024, `#![forbid(unsafe_code)]`) modeled on `examples/hello`; pin `rune` git rev `fe9b5cfd5409a32d66958d3ecad4645197ae2c75`; add `serde`, `serde_json`, `chrono`.
- [x] Get the minimal hello-shaped app compiling; record build time and system prerequisites (Linux runtime libs, Vulkan/CPU fallback).
- [x] Run the first headless `--snap` and `--tree` to prove the toolchain and headless pipeline work on this machine.
- **Done when:** `cargo run` prints the baseline window headlessly to a PNG and `cargo test` passes.

### Step 1 — Domain model and persistence
- [x] Implement `model.rs`: `Store`, `Note`, `Todo`, `Alarm`, `Priority`, `Repeat`, `Settings`, ids, seed/demo data, pure CRUD helpers.
- [x] Implement `storage.rs`: `AppDirs`-based data path, atomic save, tolerant load (missing → seed; corrupt → `.bak` + seed), `RUNE_DIRS_ROOT` isolation.
- [x] Unit tests: serde round-trip, repeat bitmask helpers, corrupt-file recovery, atomic overwrite, priority ordering.
- **Done when:** `cargo test` covers all model/storage behavior with zero warnings.

### Step 2 — Alarm scheduling and sound synthesis
- [x] Implement `alarm.rs`: next occurrence for one-shot and weekly alarms, weekday mask, snooze, dismiss policy, priority-ordered due selection, formatting helpers (countdown, time).
- [x] Implement `sound.rs`: four distinct enveloped PCM phrases, cadence and gain per priority, `SoundEngine` wrapping `AudioOutput` (lazy open, loop refill, stop/flush, failure capture).
- [x] Unit tests: fixed-clock scheduling cases (today/tomorrow/next week/DST-safe local times, snooze, one-shot disable), synth sanity (lengths, no NaN, peak ≤ 1.0, cadence/gain ordering, phrases are mutually distinct).
- **Done when:** all scheduling/sound tests pass; no audio device is touched in tests.

### Step 3 — Theme, icons, widgets, and app shell
- [x] `theme.rs`: dark + light Sol palettes mapped from `tok::theme` + Notion-like surfaces, priority colours, typography/spacing constants; theme preference resolution with `Cx::system_dark` where available.
- [x] `icons.rs`: inline SVG path icons rendered through Rune shapes; verify crisp rendering in snapshot.
- [x] `widgets.rs`: sidebar row, icon button, checkbox, switch, priority pill, day chip, section label, empty state.
- [x] `views/mod.rs`: sidebar + content pane shell, section navigation, theme toggle, settings button; `app.rs` owns state, navigation and shortcuts (section switching, new item, save).
- **Done when:** shell renders headlessly in dark and light; clicking sidebar rows switches views in a headless test.

### Step 4 — Notes
- [x] Sidebar page list with search filter, pin/unpin, new note, delete selected with focus/selection fallback.
- [x] Page editor: title `text_input`, multi-line body `text_input` (`.return_inserts_newline(true)`), updated timestamp, autosave via `poll` + debounce, save indicator.
- [x] Write/Preview toggle with `markdown.rs` renderer and unit tests for every supported construct.
- [x] Empty state + placeholder copy; keyboard/focus polish.
- **Done when:** headless tests create, type into, switch, pin, delete, search, and preview notes; snapshots reviewed.

### Step 5 — To-dos
- [x] Add-input (Enter submits, clears field, keeps focus), checkbox toggle with animation, inline edit, delete, All/Active/Done filter chips, `Clear completed`, progress bar and counts.
- [x] Empty states for no to-dos / no matches.
- **Done when:** headless tests add, toggle, edit, filter, clear and delete items; snapshots reviewed.

### Step 6 — Alarms: editor, list, ringing, snooze, sound
- [x] Alarms page: current local time, next-alarm summary, cards grouped/sorted by next occurrence, enable switches, edit/delete, priority pill, repeat-day summary, live countdown.
- [x] Editor (inline panel or dialog): 24h time input with steppers + validation, label, priority selector with colour/label and **Test sound**, weekday chips, one-shot vs repeat explained, Save/Cancel; keyboard friendly.
- [x] Poll-driven scheduling with Rune wake API; ring overlay with big time, label, priority colour/name, Snooze 5 min, Dismiss; queued due alarms; sound loop and stop; audio-unavailable note.
- [x] Editor/create/delete disable/enable clears stale snoozes; dismissing advances one-shots.
- **Done when:** headless tests create an alarm, verify next-occurrence text, simulate clock reaching due time (poll + clock injection), see the ring overlay, snooze, re-ring, dismiss, and verify distinct priorities/sounds; snapshots of every priority ring state reviewed.

### Step 7 — Settings, shortcuts, polish
- [x] Settings dialog: theme (System/Dark/Light), volume, mute, data path; persisted.
- [x] Global shortcuts: section switching, new item, save, Esc; verify they don't steal typing inside text fields.
- [x] Motion: row hover/press feedback, spring switch and checkbox, animated progress/volume bars and colour transitions (Rune applies its reduce-motion handling).
- [x] Accessibility pass: roles/labels/checked/selected/invalid, focus order, live announcements for save/ring/snooze.

### Step 8 — Headless verification suite
- [x] Scenes registered on `AppSpec`: `notes`, `preview`, `light`, `todos`, `todos-light`, `todos-empty`, `alarms`, `alarms-light`, `alarm-editor`, `new-alarm`, `weekdays`, `snoozed`, `ring-low`, `ring-medium`, `ring-high`, `ring-critical`, `settings`, `settings-light`, `empty` (19 scenes).
- [x] `tests/headless.rs`: end-to-end flows via `App::headless_runtime` (navigation, notes CRUD/search/preview, todos, alarms ringing/snooze/dismiss, persistence of settings in state, accessibility JSON assertions).
- [x] CLI scripted checks in `scripts/headless/` driven by `--script` (typing into editors, clicking controls, advancing to ring states) and `--tree` JSON assertions.
- [x] `scripts/verify.sh`: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, snapshot generation to `docs/screenshots/`, tree checks. Run it clean.

### Step 9 — Docs, packaging, release check
- [x] `README.md`: what Sol is, annotated screenshots, features, shortcuts, alarm priority/sound table, data locations, build/run/test instructions, Linux prerequisites, Windows notes, limitations.
- [x] `.github/workflows/ci.yml`: Ubuntu + Windows matrix running fmt/clippy/tests/release build (local file only; never pushed without approval).
- [x] Release build on Linux; install to `~/.local/bin/sol` + user `.desktop` entry via `scripts/install-linux.sh`; run the release binary headlessly or launch-smoke it.
- [x] Final pass: tick every checkbox, append results/known gaps (e.g. Windows not executable on this host) to this plan, final verification run.

## 4. Verification checklist (definition of done)

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` all clean.
- Headless PNG snapshots exist and were visually inspected for: Notes (dark + light + preview + empty), To-dos (populated + empty + filtered), Alarms (populated + editor + each of the 4 ringing priorities + snoozed), Settings, and the ring overlay over the app.
- Headless element trees (`--tree`) confirm keyed controls, labels/roles and expected text for each state.
- Scripted input runs (`--script`) exercise real clicks and typing through Rune's runtime, not just direct state mutation.
- `App::headless_runtime` integration tests cover the three feature areas end to end, including the alarm ring → snooze → ring → dismiss lifecycle with deterministic clocks.
- Persistence verified against a temp `RUNE_DIRS_ROOT` (save → reload → identical store; corrupt file recovery).
- Sound synthesis and scheduling are unit-tested with fixed clocks; no real audio device is required for any test.
- Release binary builds and installs on Linux; Windows support is by construction + CI config, explicitly called out as not locally executable on this host.

## 5. Risks and mitigations

| Risk | Mitigation |
| --- | --- |
| Rune is pre-release; APIs can differ from assumptions | Pin the studied `dev` rev; consult `docs/api-index.md` and examples in the repo before each subsystem; compile and snapshot early. |
| First Rune build is slow (large GPU stack) | Keep dependencies minimal; warm the build in Step 0; use `cargo check` while iterating, full builds at step gates. |
| Audio device missing/blocked (CI, containers, Windows without WASAPI feature) | Silent fallback in headless; interactive failures show an "audio unavailable" note while the visual alarm still rings. Synth logic is pure and tested without any device. |
| Local-time / DST bugs | Scheduling is pure on `NaiveDateTime` and converted through `chrono::Local` at the boundary (handling ambiguous/nonexistent local times safely); exhaustive fixed-date tests. |
| Autosave + TextEdit sync bugs (lost keystrokes, clobbered drafts) | Drafts live in `State` keyed by id; single sync point in `poll`; tests for typing, switching notes, and structural edits. |
| Headless runs touching real user data or non-deterministic clock | Headless init uses demo fixture with persistence/audio disabled; scene timestamps derived from fixtures, not wall clock. |
| Windows differences untestable locally | Zero platform-specific app code; rely on Rune's Windows windowing/audio backends; add Windows CI workflow; document what was and wasn't run. |

## 6. Progress log

| Step | Status | Notes |
| --- | --- | --- |
| 0 Scaffold & pin | ✅ done | Rune pinned & built in ~2 min; baseline snap/tree/test green. |
| 1 Model & storage | ✅ done | 13 model/storage unit tests green. |
| 2 Alarm & sound logic | ✅ done | 14 alarm/sound unit tests green. |
| 3 Shell, theme, icons | ✅ done | Dark + light palettes, 25 vector icons, shared widgets, sidebar shell; snapshots reviewed. |
| 4 Notes | ✅ done | Editor, preview, pin/delete/search, autosave drafts; scripted typing flow green. |
| 5 To-dos | ✅ done | Add/toggle/filter/edit/delete/clear, progress meter; headless flow green. |
| 6 Alarms UI & ringing | ✅ done | List, editor modal, 4 priority ring overlays, snooze/dismiss queue; lifecycle tests green. |
| 7 Settings & polish | ✅ done | Settings modal, shortcuts, a11y states/roles, toasts, save status. |
| 8 Headless verification | ✅ done | 95 unit + 25 integration tests, 28 scene snaps + 4 scripted flows, 960 tree assertions; verify.sh green. |
| 9 Docs, packaging, release | ✅ done | README, CI, icon, install script; release built (52 MB) and installed; real launch smoke passed. |
## 7. Addendum — launch at startup (requested after plan approval)

The user asked that the app open on startup (on Windows at least). Added cross-platform launch-at-sign-in,
enabled by default:

- [x] `src/autostart.rs`: Windows per-user `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value
      `Sol` = quoted executable path via `winreg` (create/overwrite on enable, delete on disable,
      idempotent, errors surfaced); Linux freedesktop XDG autostart entry
      `$XDG_CONFIG_HOME/autostart/sol.desktop` (default `~/.config/autostart/sol.desktop`) with proper
      `Exec` quoting/escaping.
- [x] `Settings.open_at_startup: bool` (default `true`, serde default for older `store.json` files).
- [x] Real interactive sessions reconcile the OS entry on startup and apply toggles immediately
      (`State::reconcile_autostart` / `toggle_open_at_startup`); headless, demo and test fixtures never
      touch OS startup state.
- [x] Settings dialog row "Open Sol at startup" with switch (`autostart-switch`), platform hint and
      inline error text (`autostart-error`).
- [x] `scripts/install-linux.sh` writes the XDG autostart entry for `~/.local/bin/sol` (skippable with
      `--no-autostart`).
- [x] Tests: pure quoting/entry unit tests, enable/disable round-trips, old-settings migration,
      demo-mode toggle test, integration test toggling the switch through the headless runtime, tree
      assertions for the new settings switch.
- [x] Cross-compile check: `cargo check --target x86_64-pc-windows-gnu --lib --tests` passes, covering
      the `#[cfg(windows)]` registry code and its Windows-only test.
- [x] Rebuilt release on Linux, installed it, confirmed the installed app registers
      `~/.config/autostart/sol.desktop` when launched, and ran a short launch smoke test.
- **Not verifiable on this host:** executing the Windows registry write and observing Windows start
  the app after sign-in; covered by CI (`windows-latest`: `cargo test` runs the registry round-trip
  test in an isolated `HKCU\Software\Sol\AutostartTest-*` key) once the workflow is pushed.
## 8. Results (final)

- **Verification:** `scripts/verify.sh` green — `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  **95 unit tests + 25 headless integration tests** (`App::headless_runtime`), 28 scene snapshots,
  4 scripted-input flows, and **960** element/accessibility-tree assertions across 16 scenes.
- **Screenshots:** 32 PNGs in `docs/screenshots/` (including `notes-edit.png`, `links-dark.png`, `groups-dark.png`, `todo-groups-dark.png`, `alarms-groups-dark.png`, `releases-dark.png`,
  `alarm-calendar.png`, `update-available.png`, `settings-update.png`) (dark + light, default Preview,
  Edit toolbar, What's New release notes & author, empty states, alarm editor, snoozed list, all four
  ringing priorities, settings with startup toggle, and 4 scripted flows).
- **Release + install (Linux):** `cargo build --release` → 52 MB binary installed to `~/.local/bin/sol`,
  with `~/.local/share/applications/sol.desktop`, `~/.local/share/icons/hicolor/scalable/apps/sol.svg`,
  and `~/.config/autostart/sol.desktop`. `desktop-file-validate` passes. A short real launch stayed
  alive (timeout-killed after 5 s) and re-created the autostart entry after it was removed by hand.
- **Launch at startup:** done post-approval (Section 7). Windows uses `HKCU\...\Run` → `Sol`;
  Linux uses XDG autostart. Default is on, toggle in Settings, installer supports `--no-autostart`.
- **Icon / branding:** the user-supplied `assets/SOL logo.svg` (blue rounded square, white S) is installed as
  the launcher icon on Linux (scalable SVG plus 64/128/256/512 PNGs), rendered to `assets/icons/sol.ico`
  for Windows packaging, and embedded as the in-app sidebar brand mark (`brand-logo`) via Rune's
  `ImageCache` (decoded in `AppSpec::setup`). All scene and flow screenshots were regenerated with it.
- **Windows verification status:** the full library and tests, including the `#[cfg(windows)]` `winreg`
  code and Windows-only registry round-trip test, **type-check for Windows** with
  `cargo check --target x86_64-pc-windows-gnu --lib --tests`. Actually linking/running `sol.exe` and
  observing Windows launch Sol at sign-in still requires a Windows host or the included CI workflow;
  that could not be executed on this Linux machine.
- **Known limits:** alarms ring while Sol is open or hidden in the system tray (quit from the tray to stop them); headless/demo runs never touch the real store,
  fonts aside, audio or OS startup entries; CI workflow is a local file (nothing was pushed).
## 9. Addendum — AppImage & Windows .exe CI packaging (requested after plan approval)

- [x] `scripts/build-appimage.sh`: builds/packages `dist/Sol-<version>-x86_64.AppImage` from a standard
      AppDir (release binary, AppRun, desktop entry, SOL logo SVG + 64–512 px PNGs, AppStream metadata)
      using the official `appimagetool` with `APPIMAGE_EXTRACT_AND_RUN=1` (no FUSE needed to build).
- [x] AppImage-aware startup: `autostart::launch_target` registers the AppImage file itself (from
      `$APPIMAGE`) instead of the ephemeral mount path; unit-tested.
- [x] `.github/workflows/ci.yml`: Linux tests/verification → AppImage build + structure check + artifact
      `Sol-Linux-x86_64-AppImage`; Windows fmt/clippy/tests (incl. registry test) + release build →
      artifact `Sol-Windows-x64` with `Sol.exe` and `Sol-0.1.0-Windows-x64.zip`.
- [x] `.github/workflows/release.yml`: tag `v*` or manual dispatch builds both on native runners and
      creates/updates a GitHub Release with the AppImage and Windows zip.
- [x] Local AppImage verification: built 23 MB AppImage, extracted structure, compared embedded binary
      and icon to the release build, and ran it for real with an isolated config — it stayed running and
      wrote an autostart entry pointing at the AppImage path itself.
- [ ] Workflows executed on GitHub (requires pushing — not done without explicit approval; no remote exists yet).
## 10. Addendum — calendar date picker for alarms (requested after plan approval)

The user asked where the calendar is for choosing an alarm date. Added a real date picker:

- [x] Model: `Alarm.once_date: Option<NaiveDate>` (serde ISO date, `#[serde(default)]` so old
      `store.json` files still load). One-shot alarms with a date fire exactly once on that local date;
      expired ones never roll over or fire late. Weekly alarms ignore it.
- [x] Scheduling: `next_occurrence_dated` / `occurrence_after` use the chosen date when present;
      `format_due` adds the year when the ring falls in another year.
- [x] Editor: a **DATE** row for one-shot alarms showing `Today · Fri, Dec 25, 2026` (or weekday + date),
      opening a month calendar popup with previous/next month navigation, weekday header, today outline,
      accent-filled selected day, muted non-clickable past days, quick **Today** button, Esc/click-outside
      dismissal, and focus return. Weekly repeat hides the date row; **Once** brings it back.
- [x] Validation: saving a one-shot alarm whose chosen date+time is not in the future is rejected with
      “Pick a date and time in the future.” and the editor stays open.
- [x] Tests: unit tests for fixed-date occurrences, expiry, serialization/migration, default date,
      month shifting, editor validation and save/clear; a headless integration test drives the whole
      calendar flow (open, navigate Dec 2026 → Jan 2027 → Nov 2026 → Dec 2026, Esc closes only the
      calendar, pick the 28th, reject past time, save, verify the card shows “Mon, 09:30”, edit prefill,
      weekly hides the date row). New scene `alarm-calendar` + 42 more tree checks → **419** total.
- Local verification: `scripts/verify.sh` green (72 tests); snapshots reviewed.
- **Follow-up fix (user: “The calendar is not there in the edit alarm”):** the Date row was hidden
  whenever weekly repeat days were selected, so editing a normal weekly alarm showed no calendar.
  The row is now always present in New and Edit alarm: one-shot alarms use it as the exact date
  (as before); repeating alarms show it as **Start date**, and the weekly schedule only starts on or
  after that date (`next_occurrence_dated` skips earlier weekdays). Added a unit test for start-date
  scheduling, extended the headless edit-alarm test to open the calendar from an existing weekly
  alarm and move its start date to Jan 5 2027, and asserted `alarm-date` in the `alarm-editor` scene
  (446 tree checks total). Screenshots `alarm-editor.png` and `alarm-calendar.png` reviewed.
## 11. Addendum — to-do priorities, sorting & vanish-on-complete (requested after plan approval)

- [x] Model: `Todo.priority: Priority` (serde default Medium so old stores migrate), `Priority::next`,
      `Store::add_todo_with_priority`, `Store::cycle_todo_priority`, `Settings.todo_sort`
      (`Priority` default / `Manual`, persisted), `TodoFilter` simplified to `Active` / `Completed` (Active
      is the default and hides completed to-dos).
- [x] Add row: priority pill (`todo-priority-add`) cycles Medium → High → Critical → Low → Medium and
      returns focus to the input; new to-dos get that priority.
- [x] Rows: coloured priority pill (`todo-priority-{id}`, click cycles priority, Priority sort re-sorts
      immediately), checkbox, title, edit, delete. In Manual sort, up/down buttons (`todo-up-{id}`,
      `todo-down-{id}`) swap the row with its visible neighbour, skipping completed rows.
- [x] Completing an active to-do fades the row out (Rune `Transition::opacity` with 0.16–0.18 s curves)
      and removes it from Active; its counts move to Completed, where it reappears. Un-ticking under
      Completed sends it back to Active. `Clear completed` empties Completed.
- [x] Seed data now carries all four priorities and stays deterministic; IDs unchanged.
- [x] Tests: unit tests for priority cycling, priority sorting with stable ties, manual reordering that
      skips completed rows, completion moving between lists; rewritten headless integration test covering
      the whole flow (default Active/Priority view, adding High and Critical tasks, completing → vanish
      from Active after fade, Completed order, un-tick → back to Active, pill re-sort, Manual sort and
      up/down reordering, inline edit, delete, clear completed, empty Completed state). Updated scripted
      flow `scripts/headless/todos.json` now cycles priorities, adds three tasks, completes one and
      opens Completed; tree checks now assert priority order, hidden completed rows, sort/reorder
      controls and priority labels (total **419** assertions).
- Local verification: `scripts/verify.sh` green (**73 tests**); `todos-dark.png`, `flow-todos.png`
  and other todo screenshots reviewed.
## 12. Addendum — live alarm countdown (requested after plan approval)

- [x] `format_countdown` now includes seconds for anything under an hour (`in 45s`, `in 14m 05s`,
      `in 59m 30s`) and zero-padded minutes for hours (`in 3h 05m`); day/hour output is unchanged.
- [x] `State` tracks `last_second`; `poll` marks the view dirty when the wall-clock second advances
      while a live countdown is on screen (soonest active/snoozed ring less than an hour away).
- [x] Real sessions wake themselves on the next wall-clock second boundary (`WAKE_CLOCK` via
      `wake_at_unix_key`) while a live countdown is visible; with no countdown or only long-range waits
      they wake on the next minute boundary instead, and the ring loop still pumps every 120 ms.
- [x] New headless integration test: fixture countdown reads `in 59m 30s`, then `in 59m 29s` one second
      later with no input, ticks `in 45s` → `in 44s` near the ring time, still fires at 09:30, and a
      real-time session with a snoozed alarm arms its next wake within 1.1 s.
- Local verification: `scripts/verify.sh` green (**74 tests**); snapshots regenerated and reviewed.

## 13. Addendum — in-app automatic updates from GitHub Releases (requested after plan approval)

- [x] `src/updater.rs`: GitHub `releases/latest` check (ureq; rustls on Linux, native Schannel on Windows so the Windows target needs no C toolchain), version comparison, platform
      asset selection (`Sol-<ver>-Windows-x64.exe`, `Sol-<ver>-x86_64.AppImage`, `Sol-<ver>-x86_64-linux`),
      streaming download to `<data>/updates/`, verification (size, MZ/ELF magic, optional GitHub
      `sha256:` digest), helper plan/args and the helper itself (atomic replace with retry loop for
      Windows, relaunch, cleanup).
- [x] `main.rs` intercepts `--sol-apply-update <target> <source> [--launch]` before Rune starts, so the
      downloaded new binary performs the replacement and relaunch without uninstall/reinstall.
- [x] Background workers in `State` (mpsc + Rune `Waker`): startup check and 6-hourly re-check in real
      sessions only; manual checks via Settings work anywhere for tests (API base/repo/download dir
      overrides). Demo/headless/test fixtures never make network calls on their own and refuse to
      replace binaries.
- [x] UI: sidebar **Update vX available** card with **Update to vX** button (switches to
      **Downloading…** then **Restart & update**), and Settings → **Updates** section with running
      version, status, **Check for updates** / **Update now** / **Restart & update**. New scenes
      `update-available` and `settings-update` with tree assertions.
- [x] Release wiring: CI/release workflows build with `SOL_UPDATE_REPO=${{ github.repository }}`, publish
      `Sol-<ver>-x86_64.AppImage`, `Sol-<ver>-x86_64-linux`, `Sol-<ver>-Windows-x64.exe` and the zip;
      `scripts/build-appimage.sh` also stages the standalone Linux binary.
- [x] Tests: 8 new updater unit tests (versions, asset matching, sanitized paths, magic/digest/size
      verification, helper args/plan/replacement, SHA-256 vector) + 2 headless integration tests using a
      local mock GitHub API server (Update button + Settings status → mock download → Restart & update;
      up-to-date and 404 paths). Helper mode was also exercised end-to-end with the real compiled binary.
- [x] Docs: README “Updating from GitHub Releases”, release process, repo configuration, artifact names.
- [ ] Actual update against a real GitHub release and the Windows `.exe` replace/relaunch need a pushed
      repo + a real Windows host (CI covers them); not executed from this Linux machine.

## 14. Addendum — formatting shortcuts, kbd hints & Preview by default (requested after plan approval)

The user noted that most users don't know Markdown and asked for Markdown shortcuts plus `kbd` hints,
with the formatted Preview shown by default instead of raw Markdown.

- [x] **Preview by default:** `State.note_preview` starts `true`, selecting any page opens its formatted
      Preview, the default scene `notes` renders Preview, and the meta line says `Preview` / `Editing`
      instead of `Markdown ready`. A brand-new empty page still opens in **Edit** (title focused) so you
      can start typing immediately; an empty page's Preview shows a **Start writing** button that jumps
      into Edit and focuses the body. Old `Write` tab is now labelled **Edit** (keys unchanged).
- [x] **Formatting bar in Edit mode** (`src/format.rs` + `views/notes.rs`): Bold, Italic, Inline code,
      Code block, Heading 1, Heading 2, Bullet list, Numbered list, Checklist and Quote. Each compact
      button shows its glyph, accessible label, description and `shortcut_hint`, plus a visible `kbd`
      keycap chip (`kbd_chip` in widgets, `KBD` style in theme). Buttons act on the current selection or
      caret line(s), preserve/update the selection sensibly, return focus to the body and toggle the
      style off when pressed again; indentation is preserved.
- [x] **Keyboard shortcuts** (`format::shortcut_action`, captured in the body editor's `on_input_key`
      before `TextEdit` treats Ctrl+B/I/E as caret/edit commands): `Ctrl+B` bold, `Ctrl+I` italic,
      `Ctrl+E` inline code, `Ctrl+Shift+E` code block, `Ctrl+Shift+1/2/3` headings, `Ctrl+Shift+8` bullet,
      `Ctrl+Shift+7` numbered, `Ctrl+Shift+9` checklist, `Ctrl+Shift+Q` quote. Shifted digit symbols
      (`!`, `@`, `#`, `&`, `*`, `(`) are accepted too for keyboard layouts that send the logical key.
      `Ctrl+Shift+P` toggles Preview ↔ Edit from the body or app-wide; Preview shows a `Ctrl+Shift+P`
      `kbd` hint underneath and the tabs describe the shortcut.
- [x] **Preview parser:** added `*italic*` and nested emphasis via a run-based emphasis matcher
      (`***bold italic***`, `**bold *and italic***`, bold around code). `InlineSpan` gained `italic`;
      `inline_el` now splits at every span boundary and merges overlapping styles into single Rune spans
      (so bold + italic + code combine instead of overwriting each other).
- [x] **Content:** the welcome note's first bullet and closing paragraph now explain the default
      Preview, the Edit tab / Ctrl+Shift+P, and the formatting bar instead of telling users to learn
      Markdown; the seeded to-do says “Try Edit mode in Welcome to Sol”.
- [x] **Tests:** 10 unit tests in `format` (selection wrapping/toggling, empty-pair insert/remove,
      italic-vs-bold marker detection, internal marker stripping, headings replace/toggle, multi-line
      lists/numbered/checklist/quote, indentation, code block wrap/unwrap and shortcut mapping), markdown
      tests for italic/nesting, and a new headless integration test `notes_formatting_toolbar_kbd_hints_and_shortcuts`
      (default Preview + kbd hint + no raw markers, Ctrl+Shift+P to Edit, all 10 toolbar buttons with
      labels/shortcuts/descriptions, Ctrl+B then Ctrl+I producing `***quiet***` rendered without
      markers, empty-page Start writing, toolbar multi-line transforms and toggle-off, code block,
      inline code toggle, Ctrl+Shift+8 toggle, Ctrl+Shift+P back to Preview). Existing notes tests were
      updated for Preview-by-default. New scene `notes-edit` (`notes-edit.png`); tree checks updated and
      extended (11 scenes, **536** assertions).
- [x] **Docs:** README feature list, shortcut table, architecture tree, scene list, counts; PLAN log.
- Local verification: `scripts/verify.sh` green (**82 unit + 15 integration = 97 tests**, 23 scene
  snapshots, 4 scripted flows, 536 tree assertions); snapshots `notes-dark.png`, `notes-preview.png`,
  `notes-edit.png`, `notes-light.png`, `flow-notes.png` visually reviewed in dark and light themes.
  (Superseded by the totals in Section 8 after the tray and What's New addenda.)

## 15. Addendum — background operation: system tray & alarms after closing (requested after plan approval)

The user asked for a background daemon or system tray so alarms still ring after closing the app.

- [x] **No separate daemon:** the Sol process itself becomes a tray app. `App::on_close_request` returns
      `CloseResponse::Defer` and calls `AppHandle::hide()` when the tray is active and the new
      **Keep alarms running when closed** setting is on (default true, serde default true so old
      stores migrate). Rune's hidden-window loop keeps `poll`, keyed wall-clock alarm wakes and the
      sound pump running with no visible window.
- [x] **System tray** (`src/tray.rs` over `rune::Tray`, Linux StatusNotifierItem / Windows
      `Shell_NotifyIcon`): SOL logo icon decoded from `assets/icons/sol-64.png`
      (`TrayIcon::from_png_resized`, solid-blue fallback), tooltip, and native menu **Open Sol** /
      checkable **Mute alarm sounds** (synced with Settings) / **Quit Sol**. Primary click sends
      `Open` (with Wayland activation token when present); a `Waker`-driven channel delivers
      commands to `poll`. Tooltip switches to `Sol — alarm: <label>` while a ring is active.
- [x] **Window lifecycle:** `entry::app()` captures `AppHandle` via `App::init`; tray Open calls
      `open()` / `activate(token)`; normal no-argument launches in `entry::run()` claim
      `rune::single_instance("com.antlerslabs.sol")` (headless `--scene`/`--snap`/`--tree`/`--script`
      args bypass it), so a second launch hands off and exits while the first hits `on_reopen`
      (returns false to let Rune show the hidden window) and clears `hidden_to_tray`. Tray Quit saves
      immediately, sets `quit_requested` and calls `AppHandle::quit()` (on_quit flushes drafts).
      If the tray cannot be created or the setting is off, closing returns `CloseResponse::Close`
      and exits normally — no zombie process.
- [x] **Alarms while hidden:** when a due alarm starts in `poll`, Sol calls `open_window(None)` to
      bring the window and ringing overlay back to the front, and in real sessions sends a
      best-effort desktop notification (`notify-send --urgency=critical` on Linux; PowerShell
      Windows toast built from escaped `toast_xml`). The first close shows a one-time
      “Sol is still running” hint notification.
- [x] **Settings UI:** `Keep alarms running when closed` switch (`tray-switch`) with contextual hint
      (`tray-hint`, warns when no tray host was reported via `TrayEvent::HostChanged`), tray creation
      errors shown inline (`tray-error`), and updated Data caption. README updated (background
      section, Settings bullet, architecture, design decision, verification, limitations).
- [x] **Tests:** 3 unit tests in `tray` (events → commands, menu items/mute check, XML escaping);
      integration test `close_to_tray_keeps_alarms_running_and_handles_tray_commands` (close without
      tray → Close; with tray → Defer + hidden; ToggleMute/Open/Quit/HostShown through the channel
      drained by poll; hidden Sol rings the 09:30 alarm and clears `hidden_to_tray`; setting off
      returns Close; tray menu items) + Settings test extended for `tray-switch`; `check_trees.py`
      asserts the settings tray switch and hint (543 checks across 11 scenes).
- [x] **Real desktop smoke (Hyprland + quickshell):** launched the debug binary with isolated
      XDG dirs; a new `StatusNotifierItem` appeared on D-Bus with `Id=sol`, SOL icon pixmap and
      tooltip; closing the window via the compositor removed the window while the process stayed
      alive; `org.kde.StatusNotifierItem.Activate` over D-Bus reopened the window (`mapped=True`).
      A second real `sol` launch while hidden exited immediately (code 0) and reopened the first
      process's hidden window (single-instance handoff).
- [x] **Windows:** `cargo check --target x86_64-pc-windows-gnu --lib --tests` passes with tray +
      PowerShell toast code. Real Windows tray/notification execution remains for a Windows host/CI.
- [ ] Not implemented: starting Sol already hidden in the tray at login (autostart still launches the
      normal window; closing tucks it into the tray).
- Local verification: `scripts/verify.sh` green (**85 unit + 16 integration = 101 tests**, 23 scene
  snapshots, 4 scripted flows, **543** tree assertions); settings screenshots (dark/light/update)
  reviewed with the new tray row.

## 16. Addendum — What's New release-notes tab with author credits (requested after plan approval)

The user asked for a release-note tab showing what's new and who the author is (mostly them).

- [x] **Data (`src/releases.rs`):** typed bundled `RELEASES` (newest first; version, tag, date,
      title, summary, credited authors and grouped sections) and `AUTHORS` (primary:
      **Fahad Bhuiyan**, handle **eXeis-ixt**, role **Author & maintainer**, org **AntlersLabs**;
      repository `github.com/AntlersLabs/sol`). `initials()` derives avatar letters. Unit tests
      check the newest release matches `Cargo.toml`'s version (so a version bump forces fresh notes),
      author credits resolve, and initials work.
- [x] **Sidebar tab / section:** new `Section::Releases` labelled **What's New**, nav key
      `nav-releases` with Sparkles icon and release count (1), selectable by click or
      `Ctrl/Cmd+4`; `Ctrl/Cmd+N` is a no-op there; `SOL_SECTION=releases` works for isolated launches.
- [x] **View (`src/views/releases.rs`):** header toolbar + "Sol v0.1.0" badge; hero Sparkles tile,
      "What's New" title, meta line (`Latest release · v0.1.0 · December 25, 2026 · You're running Sol
      v0.1.0`); **Author card** at the top with initials avatar **FB**, **Fahad Bhuiyan**, role pill
      **Author & maintainer**, **@eXeis-ixt · AntlersLabs · github.com/AntlersLabs/sol**; release entry
      with accent version pill, title **First release**, date, summary, **By Fahad Bhuiyan** byline and
      sections **Notes & editing**, **To-dos**, **Alarms**, **Background & desktop**, **Updates**
      (16 bullets describing what's new); closing credits line; when the updater knows about a newer
      release (`Available`/`Downloading`/`Ready`) an accent notice `release-update-notice` points to
      the sidebar/Settings install buttons and promises the new notes here.
- [x] **Scene & screenshot:** new scene `releases` → `docs/screenshots/releases-dark.png` (visually
      reviewed: author card and release highlights above the fold, clean wrapping).
- [x] **Tests:** 3 unit tests in `releases`; integration test
      `whats_new_tab_shows_release_notes_author_and_shortcut` (Ctrl+4, nav/sidebar state, title/meta,
      version pill, release title, byline, highlights from every section, author name/handle/role/org/
      repo/avatar, credits, Ctrl+N no-op, update notice shown/cleared, Ctrl+1 back to Notes);
      `check_trees.py` adds a `releases` block (609 checks across 12 scenes total).
- [x] **Docs:** README feature section, screenshot table/renders list, shortcuts table (Ctrl/Cmd+4),
      architecture tree, scene list and verification counts; PLAN log/results.
- [x] **Verification:** `scripts/verify.sh` green — **89 unit + 19 integration = 108 tests**, 24 scene
      snapshots, 4 scripted flows, **609** tree assertions across 12 scenes, 28 PNGs in
      `docs/screenshots/`.
- [x] Note: the shipped `v0.1.0` GitHub release predates this tab and the tray; both are included in
      `v0.2.0` (Section 17).

## 17. Release v0.2.0 — background alarms, What's New tab & publish fix (approved by user)

- [x] Version bumped `0.1.0 → 0.2.0` in `Cargo.toml` / `Cargo.lock`; local release binary and AppImage
      rebuilt (`dist/Sol-0.2.0-x86_64.AppImage` ~24 MB, `dist/Sol-0.2.0-x86_64-linux` ~55 MB),
      installed to `~/.local/bin/sol`, desktop entry, icons and XDG autostart.
- [x] Release notes restructured: **v0.2.0 — Background alarms & What's New** (tray/background alarms,
      single-instance reopen, What's New tab + author card, update notice, release-workflow fix,
      carried-over v0.1.0 features) and **v0.1.0 — First release** history; the newest-version test
      keeps future bumps in sync.
- [x] Tests/scenes moved to the new version: updater mock release and update-available scene now
      target `v0.3.0` (newer than the running `0.2.0`), What's New tree/integration tests cover both
      bundled releases (What's New (2)), and `check_trees.py` now asserts **609** checks across
      **12** scenes.
- [x] `.github/workflows/release.yml` publish job fixed with `actions/checkout@v4` (`fetch-depth: 0`)
      and `GH_REPO`, so tag builds publish all four downloadable assets automatically.
- [x] Verified before push: `scripts/verify.sh` green — **89 unit + 19 integration = 108 tests**,
      24 scene snapshots + 4 scripted flows (28 PNGs), 609 tree assertions; Windows cross-check
      `cargo check --target x86_64-pc-windows-gnu --lib --tests` green.
- [x] Pushed `main`, pushed tag `v0.2.0`, and let the Release workflow build/publish v0.2.0 with
      `Sol-0.2.0-x86_64.AppImage`, `Sol-0.2.0-x86_64-linux`, `Sol-0.2.0-Windows-x64.exe` and
      `Sol-0.2.0-Windows-x64.zip` (user approved commit, push, version bump and release).

## 18. Addendum — Windows installer, clean fresh installs & Lab's rat division tagline (v0.3.0)

User feedback after v0.2.0: no real Windows installer (the portable exe opened a console, had no
Start-menu/search entry), fresh installs shipped too many demo pages/to-dos/alarms, and the sidebar
tagline should read “Project of Lab's rat division”.

- [x] **Windows GUI subsystem:** `src/main.rs` adds
      `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]`, so release
      builds launch without a terminal/console window. Cross-checked for Windows with cargo check.
- [x] **Inno Setup installer (`installer/sol.iss`):** installs `Sol.exe` + `Sol.ico` + README/LICENSE
      per-user (`PrivilegesRequired=lowest`, default `{autopf}\Sol`), creates the **Sol** Start Menu
      shortcut (searchable in Windows Search) and optional desktop shortcut, registers an uninstaller
      with `UninstallDisplayIcon`, removes the HKCU Run startup entry on uninstall, closes a running
      Sol via Restart Manager, and outputs `dist/Sol-<ver>-Windows-x64-Setup.exe`.
- [x] **CI/Release workflows:** Windows jobs now build the installer with `ISCC.exe` (locating Inno
      Setup 6 or installing it via Chocolatey), assert the Setup exe exists, and upload it with the
      portable `.exe`/`.zip`; the release publish step attaches it to the GitHub Release (alongside
      AppImage, Linux binary, portable exe and zip).
- [x] **Clean fresh installs:** `Store::fresh` seeds a single **Welcome to Sol** page (start-here and
      good-to-know guidance) with **zero** to-dos and **zero** alarms; `Storage::load` (missing or
      corrupt file) uses it. `Store::seeded` remains the rich 5-page/7-to-do/5-alarm demo fixture for
      snapshots, the showroom demo and tests. Existing user stores are never overwritten.
- [x] **Sidebar tagline:** brand subtitle now reads **Project of Lab's rat division**.
- [x] **Version & What's New:** bumped to `0.3.0`; `src/releases.rs` adds **v0.3.0 — Windows installer
      & a cleaner start** above v0.2.0 and v0.1.0; updater mock tests/scenes now use v0.4.0 as the
      newer release; README/PLAN updated with installer instructions and counts.
- [x] **Tests & verification:** unit test for `Store::fresh` + storage fresh-seed assertions; new
      headless integration test `fresh_install_has_one_welcome_page_no_demo_todos_or_alarms_and_new_tagline`;
      What's New integration/tree tests updated for three releases (What's New (3), v0.3.0 highlights,
      v0.2.0/v0.1.0 history). `scripts/verify.sh` green: **89 unit + 19 integration = 108 tests**, 24
      scene snapshots + 4 scripted flows (28 PNGs), **609** tree assertions across 12 scenes; Windows
      cross-check passes.

## 19. Addendum — SOL icon, clean Windows title bar & actionable alarm notifications (v0.3.1)

User feedback after v0.3.0: Windows showed Rune's generic default window icon in the taskbar/title
bar and the native title bar printed the icon + “Sol” in the top-left corner.

- [x] **Windows exe icon:** `build.rs` + `winresource` embeds `assets/icons/sol.ico` and version
      metadata into `Sol.exe` on native Windows builds (build script skips resource compilation on
      non-Windows host/cross-check). Explorer, taskbar, Alt+Tab and Start Menu now use the SOL logo.
- [x] **Live window icon:** `entry::app()` calls `rune::set_app_icon` with
      `assets/icons/sol-256.png` before building the app, setting every window's icon on Windows
      and Linux.
- [x] **Custom Windows title bar:** `entry::app()` enables `App::titlebar(Titlebar::new(36.0))` on
      Windows; `views::view` draws a 36 pt `.window_drag()` band (`window-titlebar`) continuing the
      sidebar/canvas colours with no duplicate app icon or name on the left, while Rune draws native
      minimize/maximize/close caption buttons on the right (`cx.caption_color(p.text)` keeps them
      readable on Sol's theme). Linux keeps its existing native frame and layout unchanged (all
      existing headless trees/snapshots unaffected).
- [x] **CI guard:** Windows jobs read the PE optional header of `sol.exe` and fail unless Subsystem
      is `2` (GUI, no console window).
- [x] **Actionable system notifications (rune-notify):** replaced shell-based hints with the
      Rune-revision `rune-notify` crate. `tray::init_notifications` registers identity
      `AntlersLabs.Sol` (Windows AUMID + `sol://` protocol activation; Linux app name/icon/desktop
      entry) and installs the click handler; real alarms post a critical notification titled
      `Sol alarm · HH:MM` with **Snooze 5 min** / **Dismiss** buttons, group `sol-alarm` and no extra
      sound. Clicks wake the hidden loop (static click queue + waker drained in `poll`) and
      `State::handle_notification_click` snoozes/dismisses the ringing alarm without opening the
      window, or opens the window for a body click. The alarm notification is removed on
      snooze/dismiss from window, tray or notification. `TrayCommand::SnoozeAlarm/DismissAlarm` and a
      ringing-aware tray menu (`Snooze 5 min`, `Dismiss alarm` at the top) were added; Windows
      `on_open_url` forwards `sol://` links via `rune_notify::click_from_url`, `entry::run` calls
      `url_schemes(["sol"])` and hands link launches through single-instance, and the Inno uninstaller
      removes `Software\Classes\sol` + the AppUserModelId key.
- [x] **Notification tests:** unit tests for tray commands, ringing menu layout and protocol-link
      parsing; integration test `system_notification_actions_snooze_and_dismiss_the_alarm` covering
      Snooze action, re-ring 5 minutes later, Dismiss action, body click opening a hidden window and
      tray Snooze/Dismiss commands. Linux session-bus smoke confirmed the real `Notify` call carried
      snooze/dismiss actions and `CloseNotification` on removal.
- [x] **Version & notes:** bumped to `0.3.1`; `src/releases.rs` adds **v0.3.1 — SOL icon & a cleaner
      Windows title bar** above v0.3.0/v0.2.0/v0.1.0 (What's New (4)); updater mocks stay at v0.4.0.
      README/PLAN updated.
- [x] **Verification:** `scripts/verify.sh` green — **89 unit + 19 integration = 108 tests**, 24
      scene snapshots + 4 scripted flows (28 PNGs), **609** tree assertions across 12 scenes; Windows
      `cargo check --target x86_64-pc-windows-gnu --all-targets` green (no warnings); YAML validated.
- [ ] Actual Windows title bar/icon appearance and PE GUI/resource embedding verified by the Windows
      CI build when pushed; not directly observable from this Linux desktop.

## 20. Addendum — page groups in the sidebar (requested after plan approval)

The user asked that pages can be in a group.

- [x] **Model:** new `PageGroup { id, name, collapsed, created_ms }` and `Note.group_id: Option<u64>`
      (both serde-defaulted so old stores load unchanged), `Store.groups` (serde default), group
      methods `add_page_group`, `rename_page_group`, `delete_page_group` (keeps pages, ungroups
      them), `set_page_group_collapsed`, `move_note_to_group` (validates the group id) and
      `notes_in_group(Option<u64>)` in sidebar order. `repair` now dedupes group ids, fixes empty
      names, clears orphaned `note.group_id` values and includes groups in next-id allocation.
- [x] **App state & dialogs:** `GroupEditor` (create/rename with validation + `assign_note`),
      `open_new_group`, `open_rename_group`, `save_group_editor` (empty name error refocuses the
      input), `delete_group`, `open_group_picker`, `pick_group`, `new_group_from_picker`,
      `new_note_in_group` (expands group, selects/focuses new page), `toggle_group`. New modal
      overlays in `views/groups.rs`: New/Rename group dialog (`group-editor-dialog`, input
      `group-name`, error `group-error`, Esc/Cancel/Enter) and Move page to group picker
      (`group-picker-dialog` listing Ungrouped + every group with counts/current check, New group…
      and Cancel). Modals trap focus, close on Esc/backdrop and return focus.
- [x] **Sidebar:** Pages header now has **New group** (FolderPlus) next to New page; ungrouped pages
      render at top, then each group block (`group-{id}`) with header (`group-row-{id}`, chevron
      `group-toggle-{id}`, folder icon, name `group-name-{id}`, count `group-count-{id}`, edit
      `group-rename-{id}`, delete `group-delete-{id}`), indented page rows when expanded, empty hint
      `group-empty-{id}`, and `group-new-page-{id}` row. Collapsed groups hide their pages and the
      New page row; collapsed state persists. Search stays flat across every group. New Folder /
      FolderPlus vector icons added.
- [x] **Page toolbar:** folder button `note-group` (tinted when grouped, label reflects current
      group) opens the picker; breadcrumb shows `Notes / Group / Page`.
- [x] **Scenes/tests:** new scene `groups` → `docs/screenshots/groups-dark.png` with Work (2 pages)
      and collapsed Personal (1 page); `check_trees.py` adds a groups block across 13 scenes now
      totaling **679** assertions. 2 model unit tests (CRUD/move/collapse/JSON round-trip + old-store
      migration/orphan repair) and 1 integration test
      `page_groups_create_rename_move_collapse_search_and_delete` exercising the whole UI flow.
- [x] **Version & What's New:** bumped `0.3.1 → 0.4.0`; `src/releases.rs` adds **v0.4.0 — Page groups**
      (What's New (5)); updater mocks/scenes now target `v0.5.0`; README/PLAN updated (feature list,
      screenshot, scenes, counts).
- [x] **Verification:** `scripts/verify.sh` green — **91 unit + 20 integration = 111 tests**, 25
      scene snapshots + 4 scripted flows (29 PNGs), **679** tree assertions across 13 scenes; Windows
      cross-check passes; local release binary, AppImage and `~/.local/bin/sol` rebuilt at v0.4.0.


## 21. Addendum — Windows update check TLS fix (v0.4.1)

User screenshot from Windows v0.3.1 showed: “Update failed: Couldn't reach GitHub … Unknown Scheme:
cannot make HTTPS request because no TLS backend is configured”.

- [x] **Cause:** ureq 2's native-tls feature is never picked up implicitly — its default connector
      only exists when the tls (rustls) feature is compiled. On Windows we had switched to
      native-tls (Schannel) to avoid a C toolchain in cross-checks, but http_agent never attached a
      TlsConnector, so every HTTPS request fell into ureq's NoTlsConfig stub.
- [x] **Fix:** updater::http_agent now constructs ureq::native_tls::TlsConnector::new() (Windows
      Schannel, OS certificate store) and passes it via .tls_connector(Arc::new(connector)) on
      Windows; Linux/macOS keep ureq's built-in rustls default. Windows-only unit test
      windows_native_tls_connector_builds_for_https_updates checks the connector builds and the
      agent constructs.
- [x] **Version & notes:** bumped 0.4.0 to 0.4.1; src/releases.rs adds **v0.4.1** (Windows update fix & page reordering) (What's New (6)) above v0.4.0…v0.1.0; README documents the TLS backend split and
      that users on Windows v0.3.1/v0.4.0 should install v0.4.1 once manually before in-app updates
      resume. Updater mocks stay at v0.5.0.
- [x] **Verification:** scripts/verify.sh green — **91 unit + 20 integration = 111 tests**, 25 scene
      snapshots + 4 scripted flows (29 PNGs), **686** tree assertions across 13 scenes; Windows
      cargo check --target x86_64-pc-windows-gnu --all-targets green. Actual HTTPS update check on
      a Windows host remains to be confirmed after the release (CI runs the connector unit test).


## 22. Addendum — reorder sidebar pages and groups (requested after v0.4.0)

User feedback on the sidebar: “it should be re-orderable. groups and pages.”

- [x] **Model (`src/model.rs`):** `Note.order: i64` (serde default 0) joins the sidebar sort key
      (pinned first, then manual order, then most recent edit, then id). New
      `can_move_note(note_id, delta)` / `move_note_in_group(note_id, delta)` reorder pages inside
      their current group only within the same pinned state (pinned pages stay above unpinned ones)
      and write explicit order indexes for that group without touching `updated_ms`;
      `move_page_group(id, delta)` swaps neighbouring groups in store order. Moving a page to
      another group resets its order to 0 so it joins at the end. Old notes/stores deserialize with
      order 0.
- [x] **App & sidebar UI:** `State::move_note` and `State::move_group` persist via `touch()`.
      Sidebar `page_row` gains `page-up-{id}` / `page-down-{id}` chevron buttons (grouped and
      ungrouped, dimmed at boundaries or across the pinned boundary; hidden while searching) and
      group rows gain `group-up-{id}` / `group-down-{id}` buttons (dimmed at ends).
- [x] **Release notes:** v0.4.1 entry becomes **Windows update fix & page reordering** with a new
      “Page & group reordering” section; README/PLAN updated (feature list, What's New label,
      counts).
- [x] **Tests:** model test `groups_and_pages_reorder_and_persist_their_manual_order` (group
      swaps/end guards, page swaps, pinned boundary, unchanged `updated_ms`, JSON round-trip,
      old-note default) and integration test
      `sidebar_pages_and_groups_can_be_reordered_with_arrow_buttons` (arrow clicks, pinned
      boundary after pinning, persisted order, arrows hidden while searching). `check_trees.py`
      asserts the new reorder buttons across scenes.
- [x] **Verification:** `scripts/verify.sh` green — **92 unit + 21 integration = 113 tests**, 25
      scene snapshots + 4 scripted flows (29 PNGs), **712** tree assertions across 13 scenes; Windows
      `cargo check --target x86_64-pc-windows-gnu --all-targets` green; local release rebuilt.


## 23. Addendum — Windows Smart App Control / SignPath Foundation (requested after v0.4.1)

User screenshot showed Windows Smart App Control blocking
Sol-0.4.1-Windows-x64-Setup.exe: “Smart App Control blocked an app that may be unsafe … because
we could not verify its publisher”. SAC blocks every unsigned/invalidly signed executable and has
no per-app exception; Microsoft's supported fix is a trusted Authenticode signature. User chose
SignPath Foundation (free OSS code signing).

- [x] **Inno Setup engine signing:** signing only the outer Setup.exe is insufficient for SAC because
      Inno extracts its engine to %TEMP% and creates the installed uninstaller from it. installer/sol.iss
      now switches on SignedUninstaller=yes + SignedUninstallerDir when /DUninstallerDir=... is passed.
      scripts/windows-installer.ps1 orchestrates modes:
      unsigned (unchanged default), prepare-signing (first Inno compile writes uninst-*.e32/.e64 and
      stops; stages Sol.exe + Uninstaller.exe in signpath/request), finish-signing (verifies signed
      Sol.exe/engine, copies them back, second Inno compile embeds the signed engine and stages
      setup-request/Setup.exe), install-setup (verifies and installs signed Setup.exe into dist).
- [x] **SignPath integration:** .github/actions/signpath/action.yml uploads the temporary unsigned
      artifact, submits a signing request via signpath/github-action-submit-signing-request@v3,
      waits up to 2 hours for completion and downloads signed files. release.yml adds actions: read,
      runs two sequential signing requests (sol-binaries: Sol.exe + Uninstaller.exe; sol-setup:
      Setup.exe) when vars.SIGNPATH_ORGANIZATION_ID is set, verifies Get-AuthenticodeSignature
      Status=Valid on the signed exe, installer and zip's Sol.exe (and that zip exe equals portable
      exe), and fails instead of publishing unsigned when signing is configured but missing/failed.
      Without the variable, releases stay unsigned as before. CI is unchanged.
- [x] **Artifact configs & docs:** signpath/sol-binaries.xml and signpath/sol-setup.xml; docs/SIGNPATH.md
      with the SignPath Foundation application copy-paste, SignPath project setup (GitHub.com
      trusted build system, origin verification, GitHub App, artifact configs, API token), GitHub
      variables/secrets, flow explanation and Windows verification steps; README/PLAN updated.
- [x] **Verification (local):** pyyaml parse of release.yml, ci.yml and composite action; XML
      well-formedness of both artifact configs; scripts/verify.sh green (92 unit + 21 integration,
      712 tree assertions, no Rust changes); Windows cross-check unaffected.
- [ ] **Pending user / external:** submit SignPath Foundation application, get project approved,
      configure SignPath artifact configs + GitHub variables/secret, then dry-run a signed release
      and confirm SAC allows it on Windows. Current v0.4.1 release remains unsigned/blocked by SAC.


## 24. Addendum — Preview links, copyable text & scrollable Edit (v0.4.2)

User screenshot and feedback: “in the edit page it's not scrollable and in the preview page nothing is
clickable (links) and selectable to copy. fix it please”.

- [x] **Edit scroll root cause:** the Edit body used a fixed 420 pt text_input, which clipped long
      content inside its own box (outer scroll max was only ~33 pt). Changed to a minimum height
      (min_h(420.0)) so the editor grows with its text; the page scrolls with the mouse wheel and
      Rune's caret-follow scrolls the page while typing at the bottom of a long note.
- [x] **Markdown links (src/markdown.rs):** added InlineLink { start, end, url } and
      Inline.links. Tokenizer recognises [label](url) links (balanced brackets/parens; http, https
      and mailto only) and bare http(s):// URLs (stops before whitespace, emphasis stars,
      brackets/quotes; trims trailing sentence punctuation and unbalanced closing parens; keeps
      balanced parens in URLs). Link labels are parsed recursively for emphasis; code spans never
      become links; unsupported schemes and relative targets stay literal. Unit test
      inline_links_bare_and_markdown_links.
- [x] **Preview UI (src/views/notes.rs):** links get accent-coloured underlined spans and Rune
      Link objects (hover/pressed accent paints, href for the default Open Link / Copy Link menu,
      destination tooltip, Tab focus) with on_link calling Tx::open_url. All preview text is
      selectable(true) with accent_soft selection colour and one selection_group on note-preview;
      block copy_breaks/copy_prefix keep copied Markdown tidy ("- ", "1. ", "- [x] ", "- [ ] ").
      Code blocks and the empty Preview are selectable too; preview blocks are keyed
      preview-block-{index} for tests/a11y.
- [x] **Scene & tests:** new scene links ("SignPath apply") renders docs/screenshots/links-dark.png
      with bare URLs, Markdown links, a quote, numbered/bulleted lists and inline code;
      check_trees.py adds a links block (773 assertions across 14 scenes). Integration test
      notes_preview_links_copy_selection_and_scrollable_editor exercises accessible link nodes,
      clicking a Markdown link and an inline bold bare URL, drag-selecting across paragraphs +
      Ctrl/Cmd+C to a memory clipboard, Ctrl/Cmd+A copying the whole preview with list prefixes,
      wheel-scrolling a 70-line Edit body and caret-follow while typing at the end.
- [x] **Version, notes & docs:** bumped 0.4.1 → 0.4.2 (Cargo.toml/Cargo.lock, installer/sol.iss);
      src/releases.rs adds **v0.4.2 — Clickable links & scrollable editor** (seven bundled releases,
      What's New (7)) covering Preview links/selection/copy, Edit scrolling and the SignPath signing
      pipeline; README/PLAN counts updated (93 unit + 22 integration = 115 tests, 26 scene snapshots
      + 4 scripted flows = 30 PNGs, 773 tree assertions across 14 scenes).
- [x] **Verification:** scripts/verify.sh green; Windows cross-check
      (cargo check --target x86_64-pc-windows-gnu --all-targets); local release binary, AppImage and
      ~/.local/bin/sol rebuilt at v0.4.2.
- [ ] **Release v0.4.2:** awaiting explicit approval to commit/push main, push tag v0.4.2 and
      publish; signed only if SignPath variables are configured, otherwise unsigned path.


## 25. Addendum — to-do & alarm groups, and motion polish (v0.5.0)

User request: “Todos can be in a group too, as well as the alarms. and use those high imapct
addtionals mate.” (the high-impact Rune motion/effects list: modal/toast springs, ring pulse/glow,
theme colour animation, rolling countdown digits, Preview ↔ Edit transitions, press scale and
gradients.)

- [x] **Model (`src/model.rs`):** generalized PageGroup into Group (type alias kept) with GroupKind
      { Pages, Todos, Alarms }; added Store.todo_groups and Store.alarm_groups (serde default) and
      Todo.group_id / Alarm.group_id (serde default None). Generic helpers add_group, rename_group,
      delete_group (keeps items, clears group_id), set_group_collapsed, move_group, groups_of/group;
      move_todo_to_group and move_alarm_to_group validate the target list; page wrappers stay.
      repair() dedups ids across all three lists, fixes empty names, clears per-kind orphans and
      includes all group ids in next_id. Old stores load with empty todo/alarm groups.
- [x] **App & dialogs (`src/app.rs`, `src/views/groups.rs`):** GroupPick { Page, Todo, Alarm,
      NewTodo } drives the shared picker; State.group_picker is Option<GroupPick>, GroupEditor
      carries kind + assign, State.todo_new_group targets new to-dos, AlarmEditor.group_id stores
      the editor group chip. Picker/editor titles, hints, placeholders, counts, icons and focus
      returns adapt per kind; creating from a picker assigns the item or sets the NewTodo target.
      Add/rename/delete/save/reorder/collapse actions and toasts are kind-aware; deleting a group
      resets matching targets. New helpers open_new_group_of, open_rename_group_of,
      open_group_picker_for, pick_group(…, tx), new_todo_in_group, open_new_alarm_in_group,
      alarm_edit_set_group.
- [x] **To-dos UI (`src/views/todos.rs`):** toolbar New group button; add-row group target pill
      (todo-group-target) opens the NewTodo picker; list renders ungrouped rows then per-group
      blocks with indented rows, header (toggle, folder, name, count, up/down, edit, trash), empty
      hint and New to-do in … action; every row has a folder move button (todo-move-{id}). Manual
      reorder (move_todo) stays inside its group via visible_todos_in_group; progress percentage
      uses rune-kit RollingText.
- [x] **Alarms UI (`src/views/alarms.rs`):** toolbar New group button; grouped list with the same
      header controls, empty hint, New alarm in … action and row folder move button
      (alarm-move-{id}); alarm editor gains a Group chip row (alarm-group-option-none +
      alarm-group-option-{id}); next-alarm countdown uses RollingText with a combined a11y label
      and value-based roll (poll calls tx.animated() on sub-hour second ticks). Ringing card gets
      a repeating scale pulse (RING_PULSE), breathing priority dot (RING_DOT) and priority radial
      glow backdrop; ring and all modal cards/backdrops use entrance transitions.
- [x] **Motion & polish:** widgets::modal_backdrop/modal_card (fade + scale 0.96, eased enter,
      enter_in_instant) on settings, alarm editor, calendar, ring, group editor and picker; toast
      rises/fades/scales in; sections and Preview ↔ Edit panes crossfade/rise (instant removal
      keeps existing tests); theme toggle/settings choices call set_theme_tx/cycle_theme_tx with
      tx.color_motion(motion::CALM); icon/ghost/filter buttons scale on press; primary buttons get
      a soft top gradient; sidebar brand and update banner get subtle radial accent gradients.
- [x] **Dependency & scenes:** added rune-kit (same pinned Rune rev, default-features = false) for
      RollingText; new scenes todo-groups (Work 2 / Errands 1, target Work) and alarm-groups
      (Mornings 2 / Evenings 1) → docs/screenshots/todo-groups-dark.png and
      alarms-groups-dark.png; alarm-editor shows Group chips; ring-critical shows the glow.
      check_trees adds group blocks and updated editor/update/releases assertions.
- [x] **Tests:** model tests todo_and_alarm_groups_crud_assign_reorder_and_persist and
      old_stores_default_todo_and_alarm_groups_to_empty; integration tests
      todo_groups_create_add_move_collapse_sort_and_delete,
      alarm_groups_create_assign_collapse_reorder_and_delete and
      motion_effects_modal_toast_theme_ring_and_mode_transitions (modal/toast/colour springs,
      pane/section transitions, rolling countdown, continuous ring pulse settling on dismiss).
      Existing tests updated for GroupPick and v0.6.0 updater mocks.
- [x] **Version, notes & docs:** bumped 0.4.2 → 0.5.0 (Cargo.toml/Cargo.lock, installer/sol.iss);
      src/releases.rs adds v0.5.0 “Groups for to-dos & alarms, and motion polish” (eight bundled
      releases, What's New (8)); updater mocks target v0.6.0; README/PLAN updated (95 unit + 25
      integration = 120 tests, 28 scene snapshots + 4 flows = 32 PNGs, 960 tree assertions across
      16 scenes).
- [x] **Verification:** scripts/verify.sh green; Windows cross-check with rune-kit; screenshots
      inspected (todo-groups, alarms-groups, alarm-editor, ring-critical glow, releases); local
      release binary, AppImage and ~/.local/bin/sol rebuilt at v0.5.0.
- [ ] **Release v0.5.0:** awaiting explicit approval to commit/push main, push tag v0.5.0 and
      publish; signed only if SignPath variables are configured.


## 26. Addendum — SEO for search discovery (post-v0.5.0)

User asked to do SEO so the applications get featured in search. First pass covers Sol; the same
playbook can be applied to the other Antlers Labs public repos.

- [x] **README SEO:** keyword-rich title/intro (free open-source Notion-style notes, to-do and
alarm app for Windows and Linux, Rust + Rune), badge row (CI, latest release, MIT, platforms,
built with, website), quick links, new Download section, FAQ section with question-style H3s
(Notion alternative, offline, platforms, groups, background alarms, installer/updater, privacy),
richer screenshot alt text.
- [x] **Landing page (docs/, GitHub Pages ready):** docs/index.html + docs/styles.css — dark
responsive page with hero, six feature cards, six screenshots, Windows/Linux download cards, FAQ
details, header/footer; SEO head metadata (title, description, keywords, canonical, robots, OG,
Twitter large card); JSON-LD SoftwareApplication + FAQPage matching visible copy; verified by
headless Chromium screenshots at desktop and mobile widths. docs/icon.png copied from the Sol
logo; docs/robots.txt, docs/sitemap.xml, docs/llms.txt and docs/.nojekyll added.
- [x] **Cargo metadata:** repository, homepage, keywords fields in Cargo.toml.
- [x] **Automated checks:** scripts/check_seo.py validates head metadata, JSON-LD, visible FAQ
match, local links/assets, robots/sitemap/llms.txt/nojekyll, README badges/FAQ/Download and Cargo
fields; wired into scripts/verify.sh.
- [x] **Verification:** scripts/verify.sh green with the new SEO step (Rust tests unchanged: 95
unit + 25 integration, 960 tree assertions across 16 scenes); landing page rendered in Chromium
at 1440 px and 390 px widths and inspected.
- [ ] **Remote rollout (needs approval):** commit & push main; set GitHub repo description,
homepage https://antlerslabs.github.io/sol/ and topics; enable GitHub Pages from /docs; then submit
sitemap in Google Search Console / Bing Webmaster Tools and consider directory/launch submissions.
Other Antlers Labs public repos could get the same metadata/README pass later.

## 27. Addendum — Ocean accounts & local-first sync backend (post-v0.5.0, unreleased)

User request: “build a backend for Sol with Laravel + Rust, an account system, and local-first data
that syncs after an interval to an external database; use Ocean as the default auth provider; put
the backend in a new folder outside the Sol repo.”

- [x] **Backend scaffold (`/home/exeis10/Work/Code/rust/sol-backend`, sibling of this repo):**
      `laravel new sol-backend --rust` (Laravel for Rust 0.5, Rust edition 2024), PostgreSQL external
      database via `DATABASE_URL`, Ocean configured as `AUTH_PROVIDER=ocean` default. Kept out of the
      Sol git repository as requested; backend has its own README with API/deploy reference.
- [x] **Ocean OAuth broker (`src/auth.rs`, `src/http/handlers/{auth,oauth}.rs`):** desktop apps get a
      public PKCE S256 flow while the confidential Ocean client secret stays server-side. New tables
      `auth_identities`, `auth_attempts`, `api_tokens`; `/api/auth/ocean/start`,
      `/auth/ocean/redirect/{attempt}`, `/auth/ocean/callback`, `/api/auth/token`. Callback exchanges
      the Ocean code at `/oauth/token`, reads `/api/me`, provisions/refreshes the local user by
      `(provider, provider_user_id)` (email links existing local users), then redirects to the
      allowlisted deep link `sol://auth/callback?code=…&state=…`. Exchange codes are hashed, expire
      after 120 s and are consumed atomically; API bearer tokens are 64-char random strings stored as
      SHA-256 hashes with 90-day TTL, rotating refresh with a 30-day post-expiry grace window.
- [x] **Account system (`src/http/handlers/account.rs`, protected auth routes):** `/api/account`
      show/patch/delete, `/api/auth/refresh`, `logout`, `logout-all`, session list/revoke, provider
      discovery, health. Account deletion cascades identities, tokens, attempts and sync tables.
- [x] **Sync API (`src/sync.rs`, `src/http/handlers/sync.rs`):** PostgreSQL tables `sync_records`
      (latest state per `(user_id, kind, record_id)`, unique, including tombstones) and `sync_changes`
      (append-only change log; id = cursor). `POST /api/sync` accepts `{device_id, cursor,
      client_time_ms, changes}` for seven kinds (`note`, `todo`, `alarm`, `page_group`, `todo_group`,
      `alarm_group`, `settings`), validates/normalizes typed payloads (≤100 changes/request, 64 KiB
      note body, 16 MB body), serializes writes per account with a row lock, applies deterministic
      last-write-wins `(updated_at, device_id)` and returns accepted revisions, conflict winners, and
      up to 500 ordered changes after `cursor` (`has_more` pagination). `GET /api/sync/status` returns
      cursor + live counts. External PostgreSQL persists all state.
- [x] **Sol sync engine (`src/sync.rs`):** local-first stays intact — `store.json` + autosave are
      unchanged as the working source of truth. New `sync.json` (atomic, `0600` on Unix, corrupt-file
      backup) stores session/token/profile, device id, workspace owner, cursor, UUID↔local-id
      mappings and server baseline including tombstones. Canonical snapshot planning maps groups to
      remote UUIDs, produces upserts/tombstones, timestamps anchored to server offset, batches of 100.
      First sync is pull-only before upload; pristine Welcome-only installs are replaced by existing
      account data; real local data merges/pushes after the pull. Apply maps remote ids to local ids,
      resolves group references, repositions lists, updates settings/drafts/selections safely, skips
      store overwrite for own-device log entries (preserving concurrent edits), applies conflict
      winners, and detects follow-up batches. Blocking HTTP worker uses platform TLS (rustls/Schannel),
      refreshes once on 401 and preserves a rotated token even if the retry fails.
- [x] **Sol account & sync UI (`src/app.rs`, `src/views/mod.rs`, `src/entry.rs`):** `SyncUi` worker
      state/events, 30 s interval scheduling via `WAKE_SYNC`, sign-in/reopen/cancel/sign-out/sync-now
      actions, deep-link callback validation, transient failures keep session/local data, hard expiry
      clears session while keeping workspace metadata for the same account, stale generation events
      ignored. Sidebar account row (signed-out sign-in prompt or avatar/name/status; signed-in status
      changes to “Sync needs attention” on failure) and Settings → Account & sync card (profile,
      Ocean pill, status/error, Sync now/Sign out, sign-in/browser/cancel states, sync server URL).
      Settings body scrolls with a hint for hidden Updates/Data sections. New `settings-account` scene
      and screenshot; `entry::on_open_url` routes `sol://auth/callback` before notification clicks.
- [x] **Desktop deep-link registration:** Windows already registers the `sol://` protocol through
      `rune-notify` and the installer cleans it up; Linux `scripts/install-linux.sh` now writes
      `Exec=sol %u`, `MimeType=x-scheme-handler/sol;`, runs `xdg-mime default sol.desktop
      x-scheme-handler/sol`; `scripts/build-appimage.sh` writes `Exec=sol %u` + MimeType too.
      `rune::url_schemes(["sol"])` + `rune::single_instance` pass callbacks to `on_open_url`.
- [x] **Backend tests (`tests/{auth,sync,api,welcome}.rs`):** 16 feature tests (9 auth/account/
      token/Ocean-fake + 5 sync + api + welcome) cover full sign-in + hashed secrets + one-time code,
      PKCE failures/replay/expiry/config missing, Ocean denial/profile errors, account reuse/profile
      refresh, token rotate/sessions/logout/expiry grace, account update/delete cascade, sync payload
      validation/limits, round-trip + pagination + tombstones, LWW conflicts/tiebreak, account
      isolation. `cargo clippy --all-targets -- -D warnings` clean; run against local PostgreSQL 18.
- [x] **Sol tests:** 11 new `sync` unit tests (106 unit total), 3 new mock-backend headless tests in
      `tests/sync_account.rs` (28 integration total = 134 tests): mock Ocean/Sol API validates PKCE,
      covers account UI sign-in/cancel/state mismatch/sign-out, pull-only-then-upload, group UUID
      references, 30 s interval pull, remote edit/tombstone, token refresh, session expiry, transient
      failure UI, offline local-first preservation. `scripts/verify.sh` green: fmt, clippy, tests,
      29 scene snapshots + 4 flow PNGs = 33, 995 tree assertions across 17 scenes, SEO checks.
- [x] **Real-backend compatibility run:** started `sol-backend` against PostgreSQL 18 with a local
      Ocean HTTP stub and drove Sol's actual `sync` client functions end-to-end: start URL → Ocean
      redirect → callback → PKCE exchange, pull-only, 21-record upload, edits/delete/rename/settings,
      fresh second device full pull with group references, device 2 edits pulled by device 1, logout
      revocation. Caught and fixed remote list-order reconstruction (ordered lists now insert entities
      by baseline remote `order` regardless of change-log arrival order; regression unit test added).
- [x] **Docs:** new `docs/SYNC.md` (usage, local files, sync algorithm, conflict policy, security,
      URL scheme registration, backend contract/deploy, verification), updated README features/FAQ/
      architecture/deps/verification/privacy/limitations, backend README complete API + schema +
      sync protocol + deployment guide, landing page FAQ/hero and `llms.txt` updated.
- [ ] **Pending approval / next:** commit and push Sol changes; initialise/publish the sibling
      backend repository and deploy it with a real external PostgreSQL + Ocean OAuth client
      (`OCEAN_CLIENT_ID`/`OCEAN_CLIENT_SECRET`/`OCEAN_BASE_URL`, callback registration); set Sol's
      `SOL_BACKEND_URL` to the deployed HTTPS endpoint; consider a hosted backend URL default and a
      release version bump/release notes when the user approves a release. No remote writes or
      pushes were made in this session.

## 28. Addendum — friendly Account window, profile/device management & local test backend (post-v0.5.0)

User feedback on the first account UI screenshot: non-technical users should not see raw sync
errors, a “sync server” address, or implementation explanations; profile management and the auth
window need a proper redesign; and the backend should be running locally so the flow can be tested.

- [x] **Dedicated Account window (`src/views/account.rs`):** new `account_open` modal separate from
      Settings, with three focused states: signed-out welcome (“Sync with Ocean”, one
      **Continue with Ocean** button, “Not now”), browser-waiting (“Check your browser”, **Open
      browser again**, Cancel) and signed-in profile. Removed every technical string from the UI:
      no sync-server URL, no “local-first”/“30 seconds” paragraphs, no HTTP/OS error text.
- [x] **Profile & device management:** signed-in Account window shows large initials avatar, name,
      email, Ocean badge, a compact friendly sync card (`All caught up` / `Syncing…` / `Sync
      paused` / `Waiting to sync` + relative last-sync time + **Sync now**) and a **Devices**
      section. Added Sol client functions for `GET /api/auth/sessions` and
      `DELETE /api/auth/sessions/{id}` with a separate session worker channel/generation; rows mark
      **This device** and allow signing out another device, **Sign out other devices**, retry on
      load failure, and a footer **Sign out** / **Done**. `open_account` loads devices; auth
      completion, session expiry and sign-out keep device state consistent.
- [x] **Friendly error mapping (`sync::friendly_error_message`):** raw failures remain internal for
      diagnostics but UI and toasts show short human copy: “Can’t reach sync right now. Check your
      internet connection and try again.”, “Your session ended. Sign in again to keep syncing.”,
      “Sync is having trouble right now. Please try again in a moment.”, “Sign-in wasn’t completed.
      Please try again.” Unit tests assert technical strings never leak.
- [x] **Decluttered Settings & sidebar:** Settings now shows only a compact Account card (section
      label, avatar/name/email + **Manage**, or “Sync across your devices / Sign in with Ocean” +
      **Sign in**) with no errors/explanations; sidebar signed-out row is a single “Sign in to sync”
      action and signed-in row shows name + friendly status (“Sync paused” on error). Both open the
      Account window. Settings body grew to 384 pt with a generic “Scroll for more settings” hint
      so the Updates row is fully visible.
- [x] **Scenes, tests & docs:** new scenes/screenshots `account`, `account-signin`, `account-browser`;
      `settings-account` updated to compact card. Added mock-backend sessions endpoints and tests for
      Account window state flow, PKCE, friendly errors, device listing/sign-out, sign-out; updated
      integration failure/expiry checks to verify no raw errors/URLs. 108 unit + 28 integration =
      136 tests; 32 scene snapshots + 4 flows = 36 PNGs; 1086 tree assertions across 20 scenes.
      Updated README, docs/SYNC.md and backend README (dev Ocean stub instructions).
- [x] **Local test backend running:** `sol-backend` now serves on `http://127.0.0.1:8000` against
      PostgreSQL database `sol_backend` (local server on 127.0.0.1:5432) with the development-only
      Ocean stub `scripts/dev-ocean.py` on `http://127.0.0.1:19090` (auto-approves and returns demo
      profile “Alex Morgan”, alex@example.com). Verified start → Ocean stub → callback → PKCE token
      → account/sessions over real localhost HTTP, then cleared test rows for a clean test account.
- [x] **Official Ocean mark:** copied the Ocean repo's actual logo `public/favicon.svg` (circular
      three-wave mark) into `assets/ocean-logo.svg` and rasterised it with `rsvg-convert -w 256 -h
      256` to `assets/icons/ocean-256.png` (the earlier `images/ocean-logo.png` was a different,
      incorrect mark), loaded via Rune's image cache (`State.ocean_logo`) and used in the Account
      window hero tile, **Continue with Ocean** button chip, provider badge, settings sign-in card
      and sidebar signed-out entry (cloud icon kept only as a pre-setup fallback).
- [x] **Reinstall:** release binary rebuilt and installed to `~/.local/bin/sol`, desktop entry and
      `sol://` handler updated, running Sol relaunched with the new Account window.
- [ ] **Pending approval:** commits/pushes, backend deployment with real Ocean client + external
      PostgreSQL, hosted default backend URL, and a version bump/release notes when approved. The
      local dev Ocean stub is only for testing and is not production authentication.

## 29. Addendum — correct Ocean favicon, profile photos & session lifetime

- [x] **Correct Ocean mark:** the previous `public/images/ocean-logo.png` was a different mark;
      replaced Sol's copied assets with Ocean's real `public/favicon.svg` (circular three-wave logo)
      and rasterised it with `rsvg-convert -w 256 -h 256` into `assets/icons/ocean-256.png`.
- [x] **Ocean/R2/S3 profile photos:** Sol now downloads `session.user.avatar_url` in the background
      (`sync::fetch_avatar_bytes`, max 2 MB, HTTPS only except loopback dev, no bearer token/cookies
      sent) and decodes it through Rune's ImageCache; the Account window, compact Settings card and
      sidebar show the round photo with initials fallback. Avatar URL safety is unit-tested and the
      mock-backend integration flow waits for the decoded image. Backend already stores/returns
      Ocean's `avatar_url`; local dev stub serves `scripts/dev-ocean-avatar.png`.
- [x] **Session lifetime documented:** API device token TTL 90 days with a 30-day post-expiry
      refresh grace and sliding rotation on sync; stays signed in while refreshed within ~120 days,
      immediate invalidation on sign-out/session revoke/account delete.
- [x] **Verification/docs:** 109 unit + 28 integration = 137 tests; 32 scene snapshots + 4 flows =
      36 PNGs; 1086 tree assertions across 20 scenes; verify green, Windows cross-check clean.
      README/docs/SYNC/backend README updated. Release binary will be rebuilt/reinstalled with the
      final assets.

## 30. Addendum — sharing pages & groups, live presence and owner-only delete

- [x] **Avatar glow removed:** the fallback profile avatar in the Account window, compact Settings
      card and sidebar is now a flat accent-soft disc with a hairline border (no radial gradient,
      drop shadow or glow). Share dialog and live presence chips also use flat surfaces and simple
      initial avatars; the only gradients left are the existing brand/tile surfaces.
- [x] **Backend sharing & live collaboration:** migration `000005` adds `resource_shares` and
      `collab_presences`; `src/collab.rs`, `src/http/handlers/collab.rs` and new API routes expose
      page/group sharing by Ocean email (`GET/POST/DELETE /api/shares…`), shared workspace
      (`GET /api/shared`), live poll/presence/edits (`POST /api/collab/pages/{page_id}`) and
      owner-only page delete (`DELETE /api/collab/pages/{page_id}?owner_user_id=…`). Existing
      Ocean accounts link immediately; pending emails link on first sign-in via
      `link_pending_shares` in `provision_user`.
- [x] **Groups share every page automatically:** group access is derived live from the owner's
      synced page records (`note.group_id == group UUID`), so every page in a shared group
      (including pages added later) appears in the recipient's `with_me.pages` without individual
      shares; moving a page out of the group drops group-based access. Page shares stay individual.
- [x] **Live presence & safe collaborative edits:** collab polls upsert per-device presence
      (`field`, `typing`, `cursor`, `selection_end`, stale >10 s pruned) and return others on the
      page. Title/body pushes are accepted only when their `push_title_base`/`push_body_base` matches
      the current server text; otherwise the response reports `conflict_title`/`conflict_body` plus
      the current page. Accepted edits append to `sync_changes` and update `sync_records` so the
      owner's devices receive them through ordinary sync pulls. This is short-poll LWW per field
      with base checks (not a CRDT); presence is ephemeral session state.
- [x] **Owner-only delete enforced:** `can_delete` is true only for the page owner; recipients get
      403 from the delete endpoint and no delete control in the shared UI, while `/api/sync` only
      mutates the caller's own records. Owner delete writes a normal sync tombstone, removes page
      shares and presence; shared views show “Only {owner} can delete this page”. Owner-side page
      and group deletes now trigger a background sync immediately so open shared sessions end.
- [x] **Sol sharing UI:** `src/sync.rs` share/collab DTOs + authenticated request helpers with
      friendly error mapping; `src/sharing.rs` manages shared workspace refresh (10 s), one-shot
      share add/remove workers, and a per-page live session (0.75 s polls) for both recipient
      shared pages and the owner's own shared local pages. Shared page edits apply to the owner's
      local draft + store and to recipient in-memory drafts; conflicts keep the local edit, adopt
      the server base and retry; revocation/delete clears an open recipient page with a calm notice
      and refreshes the workspace. Sign-out, session expiry, device deletion and page/group changes
      reset/pause sessions correctly (transient 404s on an unsynced owner page retry softly).
- [x] **Sharing surfaces:** Share icon buttons on the page toolbar and group sidebar rows open a
      Share dialog (per-page/group title, plain-language description, email field, Share, people
      list with linked/pending status, remove access, Try again, Done; group dialog explains all
      pages including later ones; page dialog notes when it is also shared via a group). Sidebar
      gets a **Shared with me** section (shared groups with their pages, plus individually shared
      pages, attributed to the owner and collapsible) and quiet share badges on locally shared
      pages/groups. Shared page view reuses Preview/Edit, formatting toolbar and shortcuts with a
      compact **Shared by** owner caption (tiny avatar + delete rule), mode tabs, and a compact
      **Live** header pill with overlapping collaborator avatars (+N overflow).
- [x] **Presence UI redesigned after user feedback (no verbose strip / no glow):** the full-width
      “Live · 2 other people here · Changes save live” card with text chips and raw `at "…|"`
      cursor syntax was removed. In its place:
  - a compact header **Live** avatar cluster; clicking opens an anchored **Who's here** popover with
    rounded avatars, human actions (**Typing in the body**, **Editing the title**, **Viewing**) and
    clean curly-quote context (no pipe syntax, no status-bar clutter), with typers sorted first,
    scrollable for large groups, outside-click dismiss and a close button;
  - **Preview** renders collaborator presence directly on the content: colored name flags attached
    to the exact paragraph/heading/list item, subtler color-tinted rails, real selection background
    highlights and Rune `TextHighlight::caret` colored caret bars (per-list-item matching in the
    Markdown preview renderer);
  - **Edit mode** and the title field show remote selection highlights via `Span::bg`, colored
    caret bars via `TextHighlight::caret`, and small colored field flags above the title/body being
    edited; collaborator colors use a flat solid palette with white flags/initials.
  - New scenes/screenshots `shared-page-dark.png`, `shared-people-dark.png` and
    `shared-edit-dark.png` (plus `sharing-dark.png`); the integration test exercises clicking the
    cluster, opening/closing the popover, inline preview flags and field flags in Edit mode.
- [x] **Local dev backend ready for two-account testing:** `../sol-backend/scripts/dev-ocean.py`
      now shows a small Ocean-style chooser with two demo accounts — Alex Morgan
      (`alex@example.com`) and Sam Rivera (`sam@example.com`) with distinct sample avatars — and
      supports `DEV_OCEAN_AUTO=1` for scripted Alex sign-in. Running backend on `127.0.0.1:8000`
      was rebuilt, migrated (`resource_shares`, `collab_presences`) and restarted; dev stub on
      `127.0.0.1:19090` restarted. An isolated real-backend E2E run drove both dev-stub Ocean
      sign-ins, synced a group with two pages as Alex, shared the group with Sam, confirmed Sam's
      workspace automatically contained both pages, verified live presence/edit push/stale
      conflict, confirmed Sam's delete got 403, and Alex's owner delete returned 204 with the page
      gone from Sam's shared workspace.
- [x] **Tests, snapshots & docs:** backend `cargo fmt --check`, clippy and 19 tests clean (3 new
      sharing/collab tests). Sol `scripts/verify.sh` green: fmt, clippy, 109 unit + 29 integration
      = 138 tests (new `tests/share_collab.rs` drives two mock-backed headless apps through group
      sharing, pending email, automatic pages, presence/typing/cursor, popover open/close, inline
      preview flags, field flags, two-way live edits, owner store update, group revocation while
      open and page-level sharing without delete controls), 36 scene snapshots + 4 flows = 40 PNGs
      (new `sharing-dark.png`, `shared-page-dark.png`, `shared-people-dark.png`,
      `shared-edit-dark.png`; scenes `sharing`, `shared-page`, `shared-people`, `shared-edit`),
      1212 tree assertions across 24 scenes, SEO checks; Windows cross-check clean. Updated README,
      `docs/SYNC.md`, `docs/index.html` FAQ/JSON-LD, `docs/llms.txt` and backend README (API,
      schema, security notes, dev stub).
- [x] **Reinstalled:** release binary rebuilt and installed to `~/.local/bin/sol`; the running Sol
      window was relaunched with sharing and live presence.
- [ ] **Pending approval:** local commits and any pushes; publishing/deploying the backend with a
      real external PostgreSQL and real Ocean OAuth client; production hardening (HTTPS-only
      non-loopback client URLs, OS keychain token storage, scoped CORS, backups/monitoring, E2E
      encryption if desired); release version bump/release notes. No remote writes were made.\n
## 31. Addendum — compact formatting toolbar & shortcuts sheet (post-v0.5.0)

User feedback on the Edit-mode formatting toolbar screenshot: the two-row grid of boxed buttons, each
printing a `kbd` shortcut chip, looked cluttered and generic; bring the same product-quality redesign
used for live presence.

- [x] **Single-row grouped toolbar:** `format_bar` in `src/views/notes.rs` is now one slim 40 pt
      hairline rail with icon-only 30 pt targets grouped by purpose — text styles (Bold, Italic,
      Inline code), blocks (Heading 1/2/3, Quote, Code block) and lists (Bullet, Numbered,
      Checklist), separated by hairline dividers. Removed the per-button boxes, fills and permanent
      `kbd` chips; hover/press fills and tooltips (“Bold — Ctrl+B”) remain, and every button keeps
      its accessible name, description, shortcut hint and toggle behaviour. Added Heading 3 to the
      bar + `FormatAction::TOOLBAR` (11 actions) so all heading levels are visible.
- [x] **Typography/icon pass:** Bold/Italic keep crisp typographic glyphs; Inline code/Code block
      use `<>` and `{ }` mono marks; headings use H1/H2/H3 with stepped weight; Quote uses a
      typographic “ mark; lists use new inline vector icons (`Icon::ListBullet`, `Icon::ListNumbered`,
      existing `Icon::Checklist`). Added `Icon::Keyboard` for the toolbar's **Shortcuts** trigger.
- [x] **On-demand Formatting shortcuts sheet:** new `State::format_shortcuts_open` toggled by the
      toolbar's quiet right-aligned **Shortcuts** button. It renders an anchored two-column popover
      (Text + Lists | Blocks) with glyph, style label and real `kbd_chip` per shortcut, a close
      button, outside-press backdrop, and a one-line hint (“Ctrl also works as Cmd”). The flag closes
      on mode/page/section/modal/share transitions.
- [x] **Tests/scenes/docs:** new `format-shortcuts` scene + `format-shortcuts.png`; `notes-edit`,
      `shared-edit` and `links` snapshots refreshed with the new rail. Headless formatting test now
      checks the 11 labelled buttons + tooltip/accessibility shortcut metadata, asserts no printed
      shortcut chips in the toolbar, opens/closes the sheet via `fmt-shortcuts` and
      `format-shortcuts-close`; tree checks cover the compact toolbar and sheet. Final counts:
      109 unit + 29 integration = 138 tests, 37 scene snapshots + 4 flows = 41 PNGs, 1249 tree
      assertions across 25 scenes, SEO + Windows cross-check clean. README, docs/SYNC.md, landing
      page image alt text updated. Release binary rebuilt, installed to `~/.local/bin/sol`, and Sol
      relaunched.
- [ ] **Pending approval:** unchanged (local commits/pushes, backend deploy/real Ocean client,
      production hardening, version bump/release notes). No remote writes made.


## 32. Addendum — internal invitations, name/email search, sidebar invitations & double-click rearrange

- [x] **Backend internal-only sharing:** migration `2026_12_26_000006_add_share_status` adds
      `resource_shares.status` (`pending` / `accepted`). `POST /api/shares` now resolves the email
      to an existing `users` row (unknown -> 422 `No Sol account matches that person.`) and creates
      a pending invitation; `GET /api/users/search?q=` returns up to 8 matching internal accounts
      by name/email excluding the caller; `GET /api/shared` adds `invitations`; new
      `POST /api/invitations/{id}/accept` and `/decline` endpoints; owner `DELETE /api/shares/{id}`
      cancels pending or revokes accepted. `with_me`, `by_me` and live collab checks only count
      accepted shares; legacy pending-email auto-linking was removed. `InvitationDto` carries
      `owner_user_id` for client avatars.
- [x] **Backend Docker & Dokploy:** multi-stage `Dockerfile` (Node 24 Vite assets, Rust 1.100
      release binary with embedded migrations, Debian Bookworm slim runtime, non-root UID/GID
      10001, curl healthcheck on `/api/health`, SIGTERM graceful stop), `docker-entrypoint.sh`
      validating `APP_KEY`/`DATABASE_URL` and applying migrations unless `RUN_MIGRATIONS=false`,
      `docker-compose.yml` (external PostgreSQL for Dokploy), optional `docker-compose.postgres.yml`
      (bundled PostgreSQL 18 + volume), `.dockerignore`, trusted private/loopback proxies in
      `src/app.rs`, CI Docker image job, README Docker/Dokploy/operational docs and `.env.example`
      notes. Built and smoke-tested locally with rootless Podman against a fresh PostgreSQL DB
      (10 migrations, health, `/up`, welcome + CSS asset, auth providers, 401 on protected routes,
      missing-key error, non-root runtime, graceful stop); both compose files validate. Backend
      `cargo fmt --check`, clippy `-D warnings`, 19 tests green. Local backend rebuilt, migrated to
      000006 and restarted on `127.0.0.1:8000`; dev Ocean stub on `127.0.0.1:19090` remains for
      two-account testing.
- [x] **Backend repo:** initialized local git repository on `main` in `../sol-backend`, added
      `origin git@github.com:AntlersLabs/sol-backend.git`, local commits `376b5a3` (initial
      backend + Docker/Dokploy + invitations/search) and `1c14b48` (invitation owner id). Nothing
      was pushed.
- [x] **Sol client sharing/invitations:** `src/sync.rs` gained `DirectoryUser`, `InvitationRecord`,
      `SharedWorkspace.invitations`, `ShareRecord.status/pending()`, and authenticated request
      helpers for user search, invitation accept/decline. `src/sharing.rs` handles debounced
      directory search (180 ms), suggestion selection/clear, pending invitation response worker,
      invitation state refresh and dialog list refresh after workspace updates. `src/views/sharing.rs`
      rebuilt the Share dialog with a name/email search field, avatar suggestion list, selected
      recipient chip, **Send invite**, pending/accepted status rows (`Invitation pending` /
      `Has access`) with **Cancel invitation** / **Revoke access**, and a new sidebar **Invitations**
      section (owner avatar, sender, Group/Page and page count, **Accept** / **Decline** with
      in-flight labels) above **Shared with me**. Only accepted items appear in Shared with me.
- [x] **Double-click sidebar rearrange:** `State.sidebar_arrange: Option<ArrangeItem>` (`Page` or
      `Group`); double-clicking a page row or group row enters inline rearrange mode showing
      compact up/down/done icon buttons only on that row (normal persistent arrows removed from the
      sidebar). Arrow keys move the chosen row, Escape or Done exits; single-clicking another page
      or changing sections clears the mode; search results stay flat and cannot enter rearrange
      mode; order persists in the store and pinned boundaries still hold.
- [x] **Scenes, tests & docs:** new scenes `sharing-search`, `invitations`, `arrange`; `sharing`
      scene updated with accepted/pending rows. `tests/share_collab.rs` rewritten into two
      mock-backend tests (directory search/suggestions, unknown rejection, owner cancel pending,
      recipient decline/accept, access only after accept, group auto-pages, accepted revoke, plus
      live presence/edits/revocation) and the headless sidebar test now covers double-click
      rearrange mode. `scripts/verify.sh` green: fmt, clippy, **109 unit + 30 integration = 139
      tests**, **40 scene snapshots + 4 flows = 44 PNGs**, **1324 tree assertions across 28
      scenes**, SEO checks; Windows cross-check
      (`cargo check --target x86_64-pc-windows-gnu --lib --tests`) clean. README, `docs/SYNC.md`,
      `docs/index.html` FAQ/JSON-LD and `docs/llms.txt` updated for internal accounts, search,
      invitations/accept/decline/revoke and rearrange.
- [x] **Release rebuild & relaunch:** release binary rebuilt, installed to `~/.local/bin/sol`
      (SHA-256 `e0cb7e9cb0e875bc354ce5ceadf07c567267624fe0de2b9faa2a07d1fb751584`) and Sol was
      relaunched with the new build (pid `3769511`).
- [ ] **Pending approval:** pushing `sol-backend` to GitHub, deploying on Dokploy with a real
      external PostgreSQL and real Ocean OAuth client, and any Sol push/release remain untouched
      without explicit approval in the current message. No remote writes have been made.


## 33. Addendum — Release v0.6.0 (Ocean accounts, sync, sharing & invitations)

- [x] **Version & release notes:** bumped `0.5.0` → `0.6.0` in `Cargo.toml`/`Cargo.lock` and
      `installer/sol.iss`; `src/releases.rs` adds the v0.6.0 entry “Ocean accounts, sync, sharing &
      invitations” (nine bundled releases, What's New (9)); available-update fixtures/mocks moved
      to v0.7.0; `docs/index.html` softwareVersion 0.6.0; README release/What's New/CI/asset
      examples updated for v0.6.0.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **109 unit + 30 integration = 139
      tests**, **40 scene snapshots + 4 flows = 44 PNGs**, **1339 tree assertions across 28
      scenes**, SEO checks; Windows cross-check
      (`cargo check --target x86_64-pc-windows-gnu --lib --tests`) clean. Inspected the refreshed
      What's New tab (`releases-dark.png`) with the v0.6.0 notes.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol cargo build --release` and
      `scripts/build-appimage.sh` produced `dist/Sol-0.6.0-x86_64.AppImage` (24 MB) and
      `dist/Sol-0.6.0-x86_64-linux` (identical SHA-256 `d63722d1…` to `target/release/sol`).
      Extracting the AppImage confirmed `AppRun`, `sol.desktop` (`Exec=sol %u`, `Icon=sol`,
      `X-AppImage-Version=0.6.0`) and the matching binary. Installed to `~/.local/bin/sol` and
      relaunched (pid `3777105`).
- [x] **Push, tag & publish (explicitly approved):** release commit `75e0900` pushed to `main` and
      annotated tag `v0.6.0` pushed to `AntlersLabs/sol`. Release workflow run `51907647617`
      succeeded and published https://github.com/AntlersLabs/sol/releases/tag/v0.6.0 with all five
      assets (AppImage, Linux binary, Windows Setup exe, portable exe, zip). Initial CI run
      `51907642499` failed only on the stale AppImage verification check (`Exec=sol` vs `Exec=sol %u`),
      fixed in `6befb1d`; follow-up CI run `51908997846` passed green (Linux tests, Linux artifacts,
      Windows tests & exe).
- [ ] **Signing caveat:** Windows binaries remain unsigned until SignPath Foundation approval and
      repository signing variables are configured; in-app auto-update still applies from v0.4.1+.


## 34. Addendum — Production deployment fix & release v0.6.1 (built-in backend)

- [x] **Production deployment root cause:** Dokploy API inspection showed the container healthcheck
      hitting `http://127.0.0.1:8000/api/health` with `Host: 127.0.0.1:8000`. In production,
      Laravel `TrustHosts` only trusts the `APP_URL` host, so `/api/health` returned `400 Bad
      Request`; the container stayed `health: starting`, Swarm rolled the update back (multiple
      failed/replaced tasks), and Traefik returned 502. Reproduced locally with production env and
      confirmed `Host: sol-backend.kprsoftware.com` returns 200.
- [x] **Backend fix deployed:** Dockerfile healthcheck derives the `Host` header from `APP_URL`
      (`764c1ed`, pushed to `AntlersLabs/sol-backend` `main`). Via Dokploy API set
      `APP_DEBUG=false` and added explicit `OCEAN_REDIRECT_URI=https://sol-backend.kprsoftware.com/auth/ocean/callback`
      (database, APP_KEY and Ocean client credentials left unchanged). Auto-deploy
      `fPLmStwsoGMX34Bb7WExi` succeeded; container healthy; public and origin
      `/api/health` return 200; `/api/auth/providers` reports Ocean enabled; `/api/auth/ocean/start`
      redirects through the backend to Ocean login with the registered callback URL.
- [x] **Sol built-in backend URL:** `src/sync.rs` now resolves explicit override → runtime
      `SOL_BACKEND_URL` → compile-time `SOL_DEFAULT_BACKEND_URL` → stored server → local default;
      CI and Release workflows build with `SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com`;
      `build.rs` watches the env var; local/dev builds still default to `http://127.0.0.1:8000`.
      Added unit test `backend_url_respects_override_compiled_default_and_stored_server` (tested
      both dev and production compile-time builds). Bumped `0.6.0` → `0.6.1`
      (`Cargo.toml`/`Cargo.lock`/`sol.iss`), added release note “Production sync built in” (ten
      bundled releases, What's New (10)), moved next-update mocks to v0.7.0, updated landing
      `softwareVersion` 0.6.1 and README/docs.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **110 unit + 30 integration = 140
      tests**, **40 scene snapshots + 4 flows = 44 PNGs**, **1350 tree assertions across 28
      scenes**, SEO checks; Windows cross-check
      (`cargo check --target x86_64-pc-windows-gnu --lib --tests`) clean.
- [x] **Local release build/install/relaunch:** `SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com`
      release build produced `dist/Sol-0.6.1-x86_64.AppImage` (24 MB) and
      `dist/Sol-0.6.1-x86_64-linux` (SHA-256 `771d2936…`, identical to `target/release/sol`;
      production URL present in the binary). Extracting the AppImage confirmed `AppRun`,
      `sol.desktop` (`Exec=sol %u`, `X-AppImage-Version=0.6.1`) and the matching binary; installed
      to `~/.local/bin/sol` and relaunched (pid `3792582`).
- [x] **Push, tag & publish v0.6.1:** commit `c9f6906` pushed to `main` with annotated tag `v0.6.1`;
      CI run `51912611640` and Release run `51912618021` both succeeded; GitHub Release
      https://github.com/AntlersLabs/sol/releases/tag/v0.6.1 has all five assets.
- [ ] **Pending approval / caveats:** Windows binaries remain unsigned until SignPath Foundation
      approval and repository signing variables are configured; in-app auto-update applies from
      v0.4.1+.


## 35. Addendum — drag-and-drop sidebar rearranging (v0.6.2)

- [x] **Regression:** v0.6.1 had replaced the sidebar's arrow buttons with double-click-only inline
      controls and had no drag-and-drop, so users trying to drag pages/groups had no way to
      rearrange. Drag-and-drop is now the primary gesture alongside the kept double-click controls.
- [x] **Model:** `Store::reorder_note_relative(note, target, after)` inserts a page before/after a
      target page within its group (or moves it across groups), compacts order values in affected
      groups, and preserves the pinned-above-unpinned boundary. `move_note_to_group_end` appends a
      page to the matching pinned/unpinned section when dropped on a group header, and
      `reorder_group_relative` / `reorder_page_group_relative` handle group drops. Added unit test
      `relative_reorder_supports_drag_drop_pages_groups_and_pinned_boundaries`.
- [x] **In-app drag & drop:** `State` tracks `sidebar_dragging: Option<SidebarDrag>` and
      `sidebar_drop: Option<SidebarDrop>` (`Page(id)`/`Group(id)`). Sidebar rows use Rune's
      `DragPayload` handlers: pages and group rows are drag sources (`on_drag_payload`,
      `on_payload_drag_start/end`), rows are drop targets (`accepts_payload`, `on_payload_hover`,
      `on_payload_drop`). Page rows accept before/after drops based on pointer half; group headers
      accept group reorder drops and page drops (moving the page into that group and expanding it
      if collapsed). Visual feedback: source row gets a subtle fill while a preview ghost follows
      the pointer; target row gets accent-soft fill plus a 2 pt accent insertion line top/bottom
      (paint-only border, no layout shift); page→group shows accent highlight on the group row.
      Search results remain flat/non-draggable; double-click inline up/down/done and arrow keys
      still work.
- [x] **Scene/tests/docs:** new `drag-reorder` scene + `drag-reorder-dark.png`; headless test
      `sidebar_drag_and_drop_reorders_pages_groups_and_moves_between_groups` drives real pointer
      drags across pages, group headers (including collapsed-group expansion), group reordering,
      drops on a second page, persistence, and disabled dragging while searching. Updated README,
      `docs/SYNC.md`, `docs/index.html`, and release notes for v0.6.2.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **111 unit + 31 integration = 142
      tests**, **41 scene snapshots + 4 flows = 45 PNGs**, **1375 tree assertions across 29
      scenes**, SEO checks; Windows cross-check
      (`cargo check --target x86_64-pc-windows-gnu --lib --tests`) clean.
- [x] **Local v0.6.2 release build/install/relaunch:** built `dist/Sol-0.6.2-x86_64.AppImage`
      (24 MB) and `dist/Sol-0.6.2-x86_64-linux` (SHA-256 `dbd5f440…`, identical to
      `target/release/sol`); AppImage extraction confirmed `AppRun`, `Exec=sol %u`,
      `X-AppImage-Version=0.6.2` and matching binary; installed to `~/.local/bin/sol` and
      relaunched (pid `3802476`).
- [ ] **Push/tag/publish v0.6.2:** awaiting explicit approval (no remote write for v0.6.2 yet).


## 36. Addendum — sharing permissions (View only / Can edit / Can edit & delete)

- [x] **Semantics & defaults:** every share carries `permission` ∈ `read` (View only), `edit`
  (Can edit; default; delete stays off) or `delete` (Can edit & delete). Owners always keep full
  access; a recipient's effective permission for a page is the highest of any accepted direct page
  share and any accepted group share containing it.
- [x] **Backend (`sol-backend`, local commit `d5d3218`):** migration
  `2026_12_26_000007_add_share_permission` adds `resource_shares.permission` default `'edit'`;
  `ResourceShare.permission`; `POST /api/shares` accepts optional `permission` (default edit,
  unknown/invalid → 422) and updates the permission on re-invite; new owner-only
  `PATCH /api/shares/{id}`; `ShareDto`, `InvitationDto`, `SharedGroupDto`, `SharedPageDto` carry
  permission (`shared_workspace` computes effective page permission); `POST /api/collab/...`
  ignores title/body pushes for `read` (returns conflict flags), stores read-only members as
  viewers (no field/typing/cursor) and returns `can_edit`, `can_delete`, `permission`; `DELETE
  /api/collab/pages/{id}?owner_user_id=` now allows the owner or an effective `delete` recipient
  (writes an owner tombstone, clears page shares/presence; others 403). Backend tests: 4 collab
  tests including full permission upgrade/default/delete flow; 20 tests total, clippy/fmt clean.
- [x] **Sol client:** `src/sync.rs` permission constants/normalizers/labels/cycling, DTO fields
  with safe defaults, `create_share_request` permission, `update_share_permission_request`
  (`PATCH`), `delete_shared_page_request` (`DELETE` collab page); unit test for defaults/labels/
  cycling. `src/sharing.rs` dialog `permission` + `permission_pending`, row permission cycling
  worker/event, `SharedDeleteEvent`/worker, shared-page permission/effective edit/delete helpers,
  collab sessions track `can_edit`/`permission`, read-only polls send no edits/typing, read-only
  downgrade mirrors server text and forces Preview with a toast; `src/app.rs` blocks entering Edit
  and formatting on view-only pages. `src/views/sharing.rs` permission picker (View only / Can
  edit / Can edit & delete, default Can edit), per-row permission pill (cycles on click), invitation
  permission subtitle, updated delete-rule dialog copy. `src/views/notes.rs` read-only shared page
  shows View only header pill + permission meta, heading title and Preview only (no Edit tabs/body
  editor/hint); Can edit keeps tabs with delete hidden; delete permission adds the Delete button
  and rule text.
- [x] **Scenes, tests, docs & release notes:** new `shared-readonly` scene/snapshot; sharing scene
  shows permission picker + row pills; new headless `share_permissions_view_only_edit_delete_flow`
  drives invite-as-View-only, row permission cycling, read-only UI/blocked Edit shortcut, live
  upgrades to Can edit then Can edit & delete with server-accepted edit and recipient delete; mock
  backend supports permission fields/PATCH/collab delete/read-only ignores. v0.6.2 release note
  expanded to “Drag-and-drop rearranging & sharing permissions”; README, docs/SYNC.md,
  docs/index.html, docs/llms.txt and backend README updated.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **112 unit + 32 integration = 144
  tests**, **42 scene snapshots + 4 flows = 46 PNGs**, **1432 tree assertions across 30 scenes**,
  SEO checks; Windows cross-check (`cargo check --target x86_64-pc-windows-gnu --lib --tests`) clean.
- [x] **Local v0.6.2 release rebuild/install/relaunch:** rebuilt with permissions and
  `SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com`: `dist/Sol-0.6.2-x86_64.AppImage`
  (24 MB) and `dist/Sol-0.6.2-x86_64-linux` (SHA-256 `1a4dc24f…`, identical to
  `target/release/sol`); AppImage extraction confirmed `AppRun`, `Exec=sol %u`,
  `X-AppImage-Version=0.6.2`; installed to `~/.local/bin/sol` and relaunched (pid `3813800`).
- [x] **Pushed, deployed & released (approved):** backend `d5d3218` pushed to
  `AntlersLabs/sol-backend`; Dokploy auto-deploy `pqfMsKvT5wgfNsMAxx0Z7` finished `done`, container
  healthy and logs confirm `Migrating 2026_12_26_000007_add_share_permission... 1 migration ran`;
  public `/api/health` and `/api/auth/providers` return 200. Sol `c2eb366` and annotated tag
  `v0.6.2` pushed; CI run `51917545902` and Release run `51917550700` both green; GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.6.2 published with all five assets.

## 37. Roadmap — next five workstreams (pre-1.0, one at a time)

**Working agreement for this roadmap**
- Do these in order, one workstream at a time; stop after each and report changes/screenshots before starting the next.
- **No version bump, no release-note entry, no tag, no release prep** while developing. Keep the current version number frozen and batch all work locally. Only version/tag/push when explicitly told to push in that message.
- Each workstream ships data-compatible changes: new local fields use `#[serde(default)]`, new backend migrations are additive with safe defaults, and existing stores/sync data keep loading.
- Local-first stays intact: edits save to `store.json` immediately and work offline; synced features degrade calmly when signed out/offline.
- Existing sharing permissions are law: read-only recipients cannot edit/delete/comment; edit can edit; delete can delete; backend enforces what the UI hides.
- Every workstream includes unit + headless integration tests, new/updated scenes and `scripts/check_trees.py` assertions, `scripts/verify.sh`, and Windows cross-check when Rust code changes.

---

### Workstream 1 — Undo/redo + Trash + Page history
**Outcome:** Safe editing with recoverable mistakes: app-wide undo/redo, a real Trash with restore/permanent delete, and browsable/restorable page revisions.

#### 1A. Undo / Redo
- **New module `src/history.rs`** (or `src/undo.rs`):
  - Bounded in-memory undo/redo stack (e.g. 80 entries) with labelled, typed operations rather than whole-store snapshots (cheap and precise): note text/title edit, create/delete/trash/restore, pin, move/group, reorder; TODO add/edit/complete/delete/group/reorder; alarm add/edit/delete/toggle; group create/rename/delete/reorder. Settings, account/sync actions, share-network actions and remote edits are **not** undoable.
  - Text edits coalesce per `(target, field)` for ~800 ms or until focus leaves, capturing before/after text + caret/anchor positions so typing is one undo step, not one per key. Keep one undo entry per focus session / pause.
  - Applying undo/redo restores the affected draft/store state, marks dirty + `nudge_sync()`, and for an editable shared page pushes through the existing base-checked collab path. Read-only shared pages refuse with the same toast as editing.
  - Clear stack on account switch/sign-out and clear per-page text entries when remote collab overwrites that page.
- **Shortcuts + feedback:** Ctrl/Cmd+Z undo, Ctrl/Cmd+Shift+Z (and Ctrl+Y on Windows/Linux) redo. Verify Rune text-field interception; hook title/body inputs if needed so native field undo doesn’t shadow app undo. Quiet toast (`Undid …` / `Redid …`); no new permanent buttons required (optional inline Edit menu later).
- **Tests:** coalesced typing = one step; redo cleared on new action; restoring structural changes; shared editable push vs read-only refusal; undo after trash restore. New scenes aren’t strictly required unless a toolbar affordance is added.

#### 1B. Trash
- **Model/sync:** add `Note.trashed_ms: Option<i64>` and optional `trashed_by: Option<String>` (display name) to `Note` and the synced note payload, both `serde(default)`. Older clients ignoring the field still open the note gracefully; new clients filter trashed notes everywhere.
- **Behavior:**
  - Normal **Delete** moves a page to Trash (sets `trashed_ms`, records `trashed_by`), clears selection/draft, refreshes sidebar, and is undoable with Ctrl/Cmd+Z.
  - Trashed pages are excluded from sidebar, search, group counts, pinned counts, shared workspace and live collab. Backend filters trashed notes from `shared_workspace`, `resource_exists`, share create, invitations, collab poll; collab returns unavailable (404) for trashed pages.
  - Recipient with `delete` permission moving a shared page to Trash moves the **owner’s** page to the owner’s Trash (owner tombstone payload has `trashed_ms` + `trashed_by`); it disappears from all shared views/sessions and can be restored by the owner. Recipients can never permanently delete.
  - **Restore:** clears `trashed_ms`/`trashed_by`, preserves title/body/group/order/pin and existing share rows, so restored sharing works again. If its group no longer exists, restore to Ungrouped.
  - **Delete forever:** only owner (or local page) from Trash; confirmation modal; writes the existing hard-delete sync tombstone and removes shares/presence as today. Backend delete route gains explicit `permanent=true` (owner-only) while default delete = trash; old clients using no parameter move to trash (safe default).
  - **Auto-purge:** permanently delete trashed pages older than 30 days on startup/poll when possible (owner/offline local); shows retention label in Trash view. Never purge while permanently-deleted confirmation pending.
- **Trash UI:** compact `Trash` row below the pages list (visible when nonempty or always quiet in sidebar footer) with count. Main-pane Trash view in Notes section: rows show title, group, deleted date + byline; actions **Restore** and **Delete forever**; **Empty trash** with confirm; empty state with explanation. Search and counts ignore trash.
- **Backend:** no schema migration needed (`sync_records.data` JSON already stores payload); update sync payload validation if any, shared/collab filters, delete endpoint behavior and tests; `sync_changes` stores trash/restore as normal revision updates.

#### 1C. Page history
- **Local history (`src/history_store.rs` + `history.json` next to `store.json`, owner-only permissions):**
  - Per-page entries `{at_ms, title, body, reason: auto|restore|import|trash, device_id?}`.
  - Snapshot rules: first change + then at most one auto snapshot per 60 s while editing, plus on focus leave/autosave, before trash/delete, on import, and on restore. Cap ~50 revisions and a total byte budget per page; drop oldest auto revisions first.
  - Local-only pages use local history only; synced pages also have server history below.
- **Backend history endpoint:** `GET /api/history/pages/{owner_user_id}/{page_id}?limit=50` (bearer; owner or accepted share can view; returns newest-first revisions `{rev, updated_at_ms, device_id, actor_name?, title, body}`). Add nullable `actor_user_id` to `sync_changes` in a migration (populated with caller for collab edits, owner for ordinary sync); resolve actor display names for the UI. No historical backfill required; older changes show device id.
- **Restore:** new revision, never destructive history rewrite. Owner/local pages update note + sync immediately; shared pages require edit/delete permission and use base-checked collab push; if the server base changed since opening history, show a calm conflict prompt to retry restore (do not overwrite remote blindly). Restore is undoable.
- **UI:** subtle **Page history** icon in the page toolbar (owner and shared pages with accepted access; hidden during read-only? read-only can view history but Restore disabled). Opens a right-side panel/sheet: revision list with timestamp, actor/device and snippet; selecting shows read-only formatted preview; **Restore** button when permitted; close/Esc. Loading/empty/error states.
- **Tests/scenes:** undo/redo + trash model/unit tests; backend tests for trash filtering, recipient trash, permanent owner-only, history access/permissions/actor; headless flows for Delete→Trash→Restore, undo, history panel/restore; scenes `trash` and `history` + tree assertions.

**Acceptance:** deleting never destroys immediately; anything accidental is recoverable via Undo, Trash restore, or a history revision; permissions hold on trash/restore/history; sync converges across devices.

---

### Workstream 2 — To-do due dates/reminders + recurring tasks
**Outcome:** to-dos become real reminders/tasks: optional due date/time, notification reminders, repeating tasks with safe sync.

#### 2A. Model & sync payload
- Extend `Todo` (all `#[serde(default)]`): `due_ms: Option<i64>`, `remind_ms: Option<i64>` (next reminder instant), `reminder_offset_min: Option<i32>` (None = no reminder; 0 = at due time), `reminded_for_ms: Option<i64>` (dedupe key for fired reminder), `repeat: Option<TodoRepeat>`, `series_id: Option<String>`, `occurrence_due_ms: Option<i64>`.
- `TodoRepeat` enum serialized lowercase: `daily`, `weekdays` (Mon–Fri), `weekly { days: Repeat bitmask }`, `monthly`, `yearly`. Store-free defaults keep old to-dos non-repeating.
- Include new fields in todo sync payload; backend uses generic JSON so no schema migration is required (update sync schema tests if payload validation lists fields).
- **Recurrence rule:** on completing a repeating to-do:
  1. Keep the completed occurrence in Completed with its `completed_ms`/original due.
  2. Spawn the next active to-do (new local id; same title/priority/group/notes) with `series_id` (created once from UUID), next `due_ms` computed from previous due (or completion time when undated), `remind_ms` recomputed, `completed_ms = None`.
  3. Next dates: daily +1, weekdays next Mon–Fri, weekly next selected weekday, monthly same day-of-month clamped to month length, yearly same month/day (Feb 29 → Feb 28 non-leap). Preserve local time-of-day across DST by constructing local date+time, not adding 24h ms.
  4. **Sync safety:** remote apply and pull dedupe active/completed to-dos by `(series_id, occurrence_due_ms)` — keep the earliest existing record and tombstone/ignore duplicate so two offline devices completing the same task do not nag with duplicate future tasks. Undo completing a recurring task removes the spawned occurrence and restores the original in one undo entry.
- Manual un-complete of a spawned/completed recurring item only affects that occurrence; editing the next occurrence does not rewrite the series template (copy semantics).

#### 2B. Reminder scheduler & notifications
- New `src/reminders.rs` (or extend alarm clock scheduling): compute earliest `remind_ms` among active incomplete to-dos with a reminder; schedule one logical wake (`WAKE_REMINDER`) at that instant; tick each second only while due; works offline and while hidden in tray.
- On due: send an actionable system notification via existing `rune-notify` bridge with **Complete** and **Snooze 10 min** actions (and click opens/focuses Sol + selects the to-do). Reuse/extend `tray.rs` notification action routing with a distinct todo payload (`sol://notification/todo/<id>?rune.action=complete|snooze`). Desktop fallbacks: in-app toast + selecting todo.
- Snooze sets `remind_ms = now + 10 min`, clears `reminded_for_ms` for that new instant; Complete marks done (and spawns next recurrence if any). Marking done/editing reminder clears pending stale notification.
- On launch: overdue reminders not yet fired produce one grouped “N to-dos are due” notification/toast, not a burst; reminders disabled if signed? No — to-dos are local, reminders work signed out.
- Optional Settings toggle “To-do reminders” default on; reuse notification permission state/errors from alarms if available.

#### 2C. To-do UI
- Reuse/extract the alarm calendar + time input into shared `views/date_time.rs` (calendar picker, `parse_time_hm`, weekday chips) rather than duplicating; add a compact **Schedule** popover per to-do row (triggered by due/repeat/bell pill buttons, or an edit-mode schedule button):
  - Due date (calendar) + optional time (`HH:MM`, default none/all-day; if reminder needs a time use 09:00 default and make it visible);
  - Reminder dropdown: None, At due time, 10 min before, 1 hour before, 1 day before (computed `remind_ms`; hidden/disabled without due date);
  - Repeat picker: None, Daily, Weekdays, Weekly (+ weekday chips), Monthly, Yearly; Clear schedule button.
- Add-row: quick **Schedule** button next to priority/group opens same popover for the new to-do (due can be set before adding); keep add row compact.
- Row metadata: due badge (`Today`, `Tomorrow`, `Mon DD`, overdue in danger tint), repeat icon/label, bell when reminder armed; completed rows retain due metadata non-due-colored. Manual/Priority sort behavior unchanged; overdue items sort as today (no hidden reordering); inline editing existing to-do continues to work.
- Tests: date math incl. month-end/leap/DST; reminder wake/action/snooze/dedupe/overdue summary; sync roundtrip + recurrence duplicate guard; headless UI schedule popover/add/edit/complete spawning next/reminder notification actions; scenes `todo-due` / `todo-repeat` + trees; docs/README update (non-versioned).

**Acceptance:** a user can set due date/time, reminder and repeat in a few clicks; completing a repeating to-do always creates exactly one next occurrence even across sync; reminders fire offline and when hidden in tray; old to-dos load unchanged.

---

### Workstream 3 — Images/attachments + Markdown import/export/PDF
**Outcome:** pages hold real files/screenshots, and content moves in/out of Sol cleanly (Markdown/zip/PDF).

#### 3A. Attachment model & local store
- Add `src/attachments.rs`: content-addressed local store under `<data dir>/attachments/<sha256>.<ext>` plus metadata in `Store.attachments: BTreeMap<String, AttachmentMeta>` (`id` UUID, `name`, `mime`, `size`, `sha256`, `remote_url?`, `owner_user_id/page_id?`). Bound sizes (image ≤10 MB, other files ≤25 MB) and validate/decode images off the UI thread.
- Markdown reference syntax: `![alt](sol-attachment://<uuid>)` for local/backend attachments (keep `alt` as filename/description). Rewrite parser/renderer (`src/markdown.rs`, `views/notes.rs`) to a new `Block::Image { alt, attachment_id }`; local path resolves from cache, missing remote shows calm placeholder/retry. Remote `https` Markdown images are not auto-fetched by default (privacy/local-first) — render as an explicit link/card with optional “Load image”; image insertion UI is attachments-first.
- Reference scanning + GC: scan note bodies for `sol-attachment://` IDs; unreferenced local blobs older than 7 days deleted on startup; never delete blobs referenced by Trash pages (restore must keep working) or active export.
- Editor UX: new image/attachment action in the compact toolbar (or attachment popover): file picker (multi-select), **drag/drop files onto Edit/Preview** via Rune drop handlers, and paste-image if Rune clipboard exposes image bytes (file/drop fallback otherwise). Inserts Markdown at caret, selects/scrolls to rendered image. Preview renders responsive block image, click opens lightbox (Esc closes), alt/filename caption optional. Decode limits (max dimensions/pixels) guard huge images.

#### 3B. Backend attachment storage & sharing
- New migration `attachments` (`id UUID`, `owner_user_id`, `uploader_user_id`, `sha256`, `name`, `mime`, `size_bytes`, `created_at`, unique `(owner_user_id, sha256)`) and `page_attachments` (`owner_user_id`, `page_id`, `attachment_id`, unique triple, timestamps).
- Storage: filesystem directory configurable via `ATTACHMENTS_DIR` (default `/app/storage/attachments`) using a named Docker volume in both Compose manifests; document backup/restore; adapter boundary for future S3/R2. User quota (env default ~1 GB) enforced on upload.
- Routes (bearer):
  - `POST /api/attachments?owner_user_id=&page_id=` (raw/multipart ≤ limit): caller is owner or has accepted `edit`/`delete` access to the page; validates content type/bytes, hashes, dedupes, links to page, returns metadata.
  - `GET /api/attachments/{id}?owner_user_id=&page_id=`: caller owner or any accepted share on that page; verifies page link, streams bytes with safe `Content-Type`/`Content-Disposition` (raster images inline; SVG/HTML/other always attachment download, no inline active content), private cache headers.
  - `DELETE /api/attachments/{id}` (owner or uploader) unlinks; garbage-collects blob when no links remain (v1 lazy GC).
- Sol sync/upload queue: ensure page remote UUID mapping before upload; local-only pages stay usable offline; pending uploads retry in background; remote attachments download on demand into local content cache, auth via bearer; shared pages use same fetch with page/owner context. Trashed pages excluded from fetching/collab; restored pages keep linked blobs.
- Backend tests: upload size/type/quota/dedupe, shared fetch permissions (read/edit allowed; non-shared 403), read-only upload blocked, link checks, delete/GC, safe content headers.

#### 3C. Markdown import/export & PDF
- **Import:** Settings → Data (and sidebar Pages menu) **Import Markdown…**: multi-file `.md`/`.markdown`/`.txt`/`.zip`, folder import when native directory picker available. Parse optional YAML frontmatter (`title`, `pinned`, `group`, `created`, `updated`); else title from first H1 or filename, body preserved; relative image paths imported into attachment store (missing = warning/keep alt); create groups by folder/frontmatter (never overwrite existing groups/pages); duplicates get ` (imported)` suffix; summary dialog/toast with counts; imported edits sync normally.
- **Export:**
  - **Copy as Markdown** action in the page overflow menu.
  - **Export page** as `.md` or `.zip` bundle (`page.md` with frontmatter + `assets/` rewritten relative); **Export all** as `.zip` mirroring groups with `workspace.json` backup metadata + attachments. Native save dialog when available, fallback timestamped file in `~/Documents/Sol Exports` with toast path.
  - **Export PDF** (pure Rust PDF crate with embedded bundled font; reuse markdown AST, light print layout only): A4 margins, title/metadata, headings, paragraphs with inline bold/italic/code, lists/checklists, quotes, code blocks, images (fit/crop limits, missing placeholder), clickable links or printed URLs, page numbers/footer; background thread build + error toast. Settings Data section hosts Import/Export controls; page overflow menu hosts Page-specific export/PDF/Copy Markdown to keep the main toolbar calm.
- Tests: markdown image parsing/render, attachment dedupe/GC, import/export roundtrip (frontmatter/group/attachments), zip safety (path traversal blocked), PDF smoke (valid `%PDF`, expected page count/text via parser/dev-dep), UI flows (insert image file, preview placeholder/load, import dialog, export actions), mock backend attachment endpoints + permission checks; scenes `image-preview`/`export-menu` (or extend notes) + trees.

**Acceptance:** users can drop/pick images/files into pages, see them in Preview and in shared pages subject to permission, export a clean PDF/Markdown/zip, and import Markdown without losses or overwrites; attachments survive redeploys/backups and are access-controlled.

---

### Workstream 4 — Comments/@mentions + notification inbox
**Outcome:** lightweight conversation around pages with mentions and a calm notification inbox for comments and existing share lifecycle events.

#### 4A. Backend comments, mentions, notifications
- Migration `comments` (`id`, `owner_user_id`, `page_id`, `author_user_id`, `body`, `anchor JSONB NULL` (`quote/prefix/suffix`), `parent_comment_id NULL`, `resolved_at NULL`, `resolved_by NULL`, `deleted_at NULL`, timestamps), `comment_mentions` (`comment_id`, `mentioned_user_id`), and `notifications` (`id`, `user_id`, `kind`, `actor_user_id NULL`, `owner_user_id NULL`, `page_id NULL`, `group_id NULL`, `comment_id NULL`, `share_id NULL`, `title`, `body`, `created_at`, `read_at NULL`; index `(user_id, read_at, created_at)`).
- Access rules: page owner + accepted page/group members can read comments; creating/replies/editing own comments requires effective `edit` or `delete` permission (`read` only views); edit/delete own comment allowed for author; page owner can delete any comment and resolve/reopen threads; read-only members see comments/resolved state but no composer/actions. Mentions: only owner or currently accepted collaborators can be mentioned; server validates IDs, inserts mention rows; unknown/unshared mention → 422 friendly message.
- Notification generation (same transaction as action, skip actor):
  - New comment/reply → page owner + prior thread participants (except author) who still have access.
  - `@mention` → mentioned users (dedup with above, comment/reply itself links to page/comment).
  - Share lifecycle: invitation sent → recipient (`invitation`), accepted/declined → owner (`invite_accepted`/`invite_declined`), revoked → recipient (`share_revoked`), permission changed? optional skip noisy.
- API (bearer): `GET/POST /api/pages/{owner_user_id}/{page_id}/comments`; `PATCH/DELETE /api/comments/{id}`; `POST /api/comments/{id}/resolve` (+reopen); `GET /api/pages/{owner}/{page}/collaborators` (owner + accepted share users for @ autocomplete); `GET /api/notifications?before=&limit=` returns items + unread count; `POST /api/notifications/{id}/read`; `POST /api/notifications/read-all`. All verify access; comments on trashed/deleted pages return 404/unavailable; restore keeps them.
- Tests: comment thread/reply/resolve/edit/delete permissions (read vs edit vs delete, owner moderation), mention validation/notifications dedupe, share lifecycle notifications, unread/read-all, page access revocation hides comments.

#### 4B. Sol client UI
- **Comments panel:** new `Icon::Comment` in page toolbar (owner + shared pages with access; shows subtle unread dot/badge) toggles a right-side drawer (overlay, Esc/close; main content stays). Header `Comments` + count + Open/Resolved filter; threads newest/oldest; rows show avatar, author, relative time, body with mention chips, optional quoted snippet anchor, reply composer, resolve/reopen, author/owner overflow actions. Empty/loading/offline/error states; read-only hides composer/actions and explains *View only — you can read comments*.
- **Composer & mentions:** plain-text multiline comment with `@` trigger: popup/collaborator picker using page collaborators (keyboard Up/Down/Enter/Tab, Esc; search name/email; avatar + name); insertion creates mention chip stored as explicit user IDs + offsets/plain text. Ctrl/Cmd+Enter sends, Esc cancels; optimistic send? No — keep spinner on send, preserve draft on error; calm backend error copy. Page-level comments in phase 1; if a Preview selection exists, optionally prefill anchor quote with context (prefix/suffix) and show quoted snippet in thread; inline highlight marks when anchor quote still matches, otherwise thread still listed (“Quote no longer found”). Phase 2 can add inline anchored markers/highlight in Preview.
- **Notification inbox:**
  - Add `Notification` icon in top bar/sidebar footer near Account (not a permanent status strip) with unread dot/count; click opens anchored popover or side sheet: All/Unread tabs, rows by kind (comment/mention/invite/accepted/revoked), actor avatar, short text, relative time, mark read; **Mark all read**; clicking navigates to the page and opens Comments (or Invitations section/settings for share events) and marks read.
  - Polling: comments refresh every ~2 s only while a page’s comments panel is open (and on page open/poll), notifications inbox poll every ~15 s plus workspace refresh; unread count refreshes; no busy spinners. Optional desktop system notification for new mention/comment/invitation while hidden in tray, behind a Settings toggle default on, reusing existing `rune-notify` bridge.
  - Shared editable page comment permissions mirror collab (`shared_page_can_edit`); share notifications navigate calmly without opening modals unexpectedly.
- **Tests/scenes:** headless comment flow (owner + recipient edit/read-only) with mock backend: create thread, reply, @mention suggestion chips and validation, read-only no composer, resolve/reopen/delete, notifications unread→read/navigate, share invite notification; scenes `comments` and `notifications` + trees; backend tests above; update sharing tests for lifecycle notifications.

**Acceptance:** collaborators can discuss a page with threaded comments/mentions; read-only viewers can read but not write; mentions and share changes land in one inbox with accurate unread state and navigation; permissions/revocation are enforced server-side.

---

### Workstream 5 — Mobile companion: responsive PWA quick capture, then Rune native
**Outcome:** capture and use Sol from a phone quickly; build the lightweight web companion first, then evaluate/port a native Rune mobile shell.

#### 5A. Responsive PWA quick capture (first)
- **Stack & hosting:** reuse backend Vite + React + TypeScript + Tailwind scaffold for a mobile-first **PWA at `/app`** (manifest, icons 192/512/maskable, standalone display, theme colors matching Sol dark/light); service worker caches app shell/static assets only (network-only for API, app-level IndexedDB cache); served by backend Docker on same origin (`https://sol-backend.kprsoftware.com/app`), HTTPS, CSP, no third-party scripts/CDNs.
- **Web auth/session:** add a browser-friendly OAuth finish: start Ocean via backend with `return_to` allowlist limited to same-origin `/app/...`, callback creates a short-lived one-time code or secure `HttpOnly; Secure; SameSite=Lax` session cookie (CSRF token for mutating requests) instead of desktop `sol://` deep link; reuse the same Ocean app/redirect `/auth/ocean/callback`; logout clears cookie + IndexedDB/service-worker caches; token/session expiry prompts calm re-login. No change to desktop `/api/auth/ocean/start` behavior; validate allowed redirects to prevent open redirects.
- **Narrow web API for capture (shared backend sync writer):** rather than duplicating the full Rust sync mapping engine in TypeScript, add authenticated same-origin web endpoints that read/write the same `sync_records`/`sync_changes` format through shared server functions:
  - `GET /api/web/workspace` → bootstrap snapshot of the user’s own notes/groups/to-dos/settings (summary/list + page bodies on demand), plus cursor/time.
  - `POST /api/web/quick-capture` (`{kind:"note"|"todo", title/body, group_id?, priority?}`), `PATCH /api/web/notes/{id}` (title/body), `PATCH /api/web/todos/{id}` (completed/title/group/priority), `DELETE` minimal. Every write appends a normal `sync_changes` revision and updates `sync_records`, so desktop pulls it exactly like any other device; reject stale base with 409/conflict copy.
  - Server owns timestamps/device id `"sol-pwa"`; no new sync schema; reuse validation/limits/rate limits.
- **Mobile-first UI:** app bar (Sol mark, sync status, account/avatar menu), bottom nav or segmented tabs **Notes / To-dos / Capture / Inbox**; notes list → reader (safe markdown rendering; headings/lists/quotes/code/links/images via authenticated attachment fetch), to-do list with big tap targets, complete toggles, priority/group labels; quick capture sheet (single field for a page title/body or quick to-do, optional group/priority; one-tap save, stays open for rapid capture); share notifications/invitations read-only in v1 (or link to desktop for sharing controls). Responsive 320px–desktop; dark/light follows system; safe-area insets; touch targets ≥44px; no hover-only controls.
- **Offline & PWA behavior:** IndexedDB stores workspace snapshot + optimistic quick-capture/todo-toggle queue; sync indicator (`Synced`, `Offline — saved on device`, `Syncing…`); reconnect flushes queue in order and pulls changes, with clear per-item error/retry; service worker offline shell; install prompt; Web Share Target (`share_target` POST for title/text/url → opens quick-capture prefilled) and manifest **New page** shortcut; iOS uses Share → Add to Home Screen (no share target, note limitation). Never cache API responses in service worker; clear caches on logout.
- **Tests:** backend web auth/cookie/CSRF/redirect/capture mutation tests proving desktop `/api/sync` pulls a PWA-created page/todo (integration test with real Laravel+Postgres); frontend Vitest for offline queue, conflict handling, markdown sanitization; manual PWA/Lighthouse + responsive screenshots; API tests not requiring browser automation (optional Playwright later).

#### 5B. Rune native mobile shell (after PWA validates behavior)
- **Spike first:** verify current Rune iOS/Android host toolchain on this machine/CI (cargo targets, Gradle/Xcode host project, GPU/text/input/IME on simulator/device, static lib size). If mobile hosting has gaps, stay on PWA and report before committing to native.
- **Shared core extraction:** factor platform-agnostic Rust modules (`model`, `storage` serialization, `sync`, `sharing` client, markdown parser, undo/trash/history pure logic, recurrence math) behind platform traits: app data dir, secure token store (Keychain/Keystore), HTTP, clock/wakers, clipboard/files, notifications, audio, deep links. Desktop keeps current implementations; mobile supplies mobile impls.
- **Mobile UI port (Rune):** responsive El layout with drawer sidebar, bottom navigation, touch targets/gestures, long-press reorder equivalents, safe areas/keyboard avoidance; reuse editor/preview components with mobile sizing; unlock/app lifecycle; share-extension/quick-capture widget; camera/photos/files attachments; local notification scheduling for alarms/reminders (iOS caveat: no long-running ringing daemon/background audio; schedule notifications, ring only when app active; Android AlarmManager/foreground service); mobile OAuth via system browser/auth sheet with universal/app link callback and secure storage; background sync on foreground/refresh only, fully offline local-first.
- **Release prep (gated on explicit approval later):** Apple Developer/Google Play accounts, signing/keystores, privacy/data-safety forms, TestFlight/closed testing, store assets/screenshots; no public mobile store release or version bump until explicitly told to push.
- **Tests/verification:** core shared tests remain green; platform-specific tests/instrumented smoke; headless can’t run mobile UI, so document device/simulator test checklist; CI macOS runner for iOS compile/sign and Linux/macOS for Android; PWA remains fallback/companion.

**Acceptance (5A):** adding `/app` to a phone home screen gives an installable, offline-capable quick-capture companion; captures/todo toggles appear on desktop via normal sync and survive reconnect; login/logout are secure; responsive screenshots reviewed.

---

### Sequencing, dependencies & rough shape
| Order | Workstream | Size | Why now / depends on |
|---|---|---|---|
| 1 | Undo/redo + Trash + history | L | Builds safety primitives (undo entries, trash payload, local history) reused by 2/3/4; backend history/actor groundwork useful for comments |
| 2 | To-do due/reminders + recurring | M–L | Independent local model + reminder scheduler/notification bridge; reuses alarm calendar/time widgets; notifications later reused by item 4 |
| 3 | Attachments + import/export/PDF | L | Adds attachment store + backend storage/volumes; attachment rendering/upload also needed by PWA/mobile later |
| 4 | Comments/@mentions + notification inbox | M–L | Reuses sharing permissions, notifications bridge, backend auth; comments/notifications exposed to PWA in item 5 |
| 5 | Mobile companion PWA → Rune native | M (PWA) / L (native) | After APIs/content/safety land; PWA reuses web auth + same sync writer; native depends on Rune mobile spike and core extraction |

**Per-workstream finish line:** implement in small local commits on the frozen current version; run `cargo fmt --check`, clippy, unit/headless tests, `scripts/verify.sh` (scenes/trees updated), Windows cross-check when applicable; visually inspect new snapshots; update relevant docs/README/PLAN (without version bumps or release-note entries); report exact results and wait for user go-ahead before the next workstream. **No push, version bump, tag or release until explicitly told.**

## 38. Addendum — five workstreams implemented locally (version frozen; not pushed)

- [x] **Workstream 1 — Undo/redo + Trash + Page history.** Bounded typed record-slice undo/redo
  (`src/undo.rs`) with coalesced draft typing, structural actions, shared-draft undo and view-only
  refusal; `Note.trashed_ms`/`trashed_by` with Trash view, restore, confirmed delete forever/empty
  trash, 30-day purge, recipient delete-to-owner-trash; local `history.json` snapshots +
  `GET /api/history/...` synced revisions and restore in a side drawer. Backend migration `000008`,
  trash filtering, soft/permanent delete and history tests.
- [x] **Workstream 2 — To-do due dates, reminders and recurring tasks.** Optional due/reminder/
  repeat/series fields in model + sync payloads; calendar/time/reminder/repeat schedule dialog;
  inline due/repeat/reminder pills; reminder scheduler and actionable desktop notifications
  (Complete / Snooze 10 min), Settings toggle; local-date repeat math (month ends, leap years,
  DST, weekdays/weekly) with series/occurrence sync dedupe; completing spawns one next occurrence
  and undo removes it.
- [x] **Workstream 3 — Images/attachments + Markdown import/export/PDF.** Local content-addressed
  attachment store with dedupe/limits/GC, picker + file drop + inline Preview images/attachment
  cards, backend upload/download with client UUID (`attachments.client_id`, numeric or UUID lookup),
  quota/dedupe/GC; Markdown/frontmatter import (files + ZIP, relative assets, duplicate suffix),
  page Markdown/zip export, Export all ZIP with `workspace.json`, pure-Rust A4 PDF export.
- [x] **Workstream 4 — Comments/@mentions + notification inbox.** Backend migration `000009`
  comments/mentions/notifications with full read/edit/delete enforcement, owner resolve, mention
  validation and share-lifecycle notifications; Sol comments drawer with Open/Resolved filters,
  threaded replies, quotes, edit/delete/resolve, @mention collaborator popup, composer and
  read-only view; notification popover with unread count, All/Unread, mark one/all read,
  navigation and optional hidden-tray desktop alerts.
- [x] **Workstream 5 — Mobile PWA companion.** Backend `/app` installable responsive PWA (manifest,
  shell-only service worker, safe-area/touch layout, notes/todos/capture/inbox, IndexedDB queue
  with offline sync states, share target/shortcuts), browser Ocean auth via
  `/auth/ocean/web/start?return_to=/app/`, HttpOnly session cookie + CSRF for `/api/web/*`, quick
  capture/note/todo mutations written to normal sync records so desktop `/api/sync` pulls them.
  Native Rune iOS/Android shell remains a later spike (documented in roadmap).
- [x] **Verification:** Sol `scripts/verify.sh` green — fmt, clippy, **131 unit + 38 integration =
  169 tests**, **49 scene snapshots + 4 flows = 53 PNGs**, **1638 tree assertions across 37
  scenes**, SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --lib --tests`). Backend `cargo fmt --check`, clippy clean,
  **30 feature tests** green; `npm run build` and `/app` serving verified by backend tests.
- [x] **Design polish (comments + notifications):** replaced generic stacked cards/avatar circles/
  blue pill chips with the same flat collaborator name flags and left rails used by live writing:
  comments are rail entries with uppercase micro-actions, underlined thread tabs, quote rails and a
  flag-led composer; notifications are a flat day-grouped activity ledger with unread rails, tiny
  type glyphs, hairlines and underlined tabs.
- [x] **Attachments storage decision (R2 + 2 MB):** backend attachment bytes now live in Cloudflare
  R2 via an S3-compatible SigV4 client (`src/r2.rs`; `R2_ACCOUNT_ID`, `R2_BUCKET`,
  `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`, optional `R2_ENDPOINT`/`R2_REGION`/`R2_PREFIX` with
  `AWS_*` fallbacks), object key `<prefix>/<sha256>`, DB `storage_key`; downloads are proxied through
  the backend with permission checks. Local filesystem driver, `ATTACHMENTS_DIR` and the compose
  attachment volume were removed. Every attachment (image or file) is capped at **2 MB** in both
  backend and Sol client, with a friendly 413 / toast; tests use an in-memory fake R2 endpoint.
- [x] **Docs:** Sol README, docs/SYNC.md, docs/index.html, docs/llms.txt, backend README updated.
- [ ] **Push/deploy/release approval:** no version bump, release-note entry, commit push, backend
  deploy or Sol release performed. Local commits only; awaiting explicit push approval.

## 39. Addendum — Markdown rendering + code syntax highlighting (version frozen; not pushed)

- [x] **Markdown parser (`src/markdown.rs`):** fenced code blocks now retain their optional
  language tag (backtick or tilde fences); added GFM pipe tables with per-column left/center/right
  alignment, `~~strikethrough~~` inline spans (including nesting with bold/italic), nested list
  depth for bullets, numbered lists and checklists (with original ordered numbers), and `#`–`######`
  heading levels.
- [x] **Syntax highlighter (`src/highlight.rs`):** dependency-free tokenizer with byte spans and
  role kinds (keyword, string, number, comment, function, type, tag, attribute, operator) for Rust,
  Python, JavaScript/TypeScript, JSON, Shell, HTML/XML, CSS, SQL, YAML, TOML and common C-like
  languages; safe UTF-8 handling, Rust lifetimes/char literals and unterminated-string line bounds.
  Unknown/no language falls back to plain monospace.
- [x] **Preview UI (`src/views/notes.rs`, `src/theme.rs`):** code blocks render as a calm panel with
  a language header, line numbers, role-coloured spans and a one-click **Copy** button (copies raw
  code without line numbers, toast confirmation); tables render with hairline rows, header tint,
  column-header/cell accessibility roles and alignment; nested lists indent by depth; strikethrough
  draws through rich/text spans; dark and light syntax palettes added.
- [x] **PDF export (`src/pdf.rs`):** handles the new code block fields and exports tables as
  readable `header | cells` lines.
- [x] **Scenes, tests & checks:** new `markdown` and `markdown-light` scenes/screenshots, tree
  checks for table/cell roles, list indentation and code block Copy; new unit and headless tests
  cover the tokenizer, tables, strike, nested lists, indentation and code copying.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **137 unit + 39 integration =
  176 tests**, **51 scene snapshots + 4 flows = 55 PNGs**, **1706 tree assertions across 39
  scenes**, SEO checks; `markdown-dark.png` and `markdown-light.png` visually inspected for layout,
  table alignment, nested indentation, syntax colours and code-block framing. Windows cross-check
  clean (`cargo check --target x86_64-pc-windows-gnu --lib --tests`).
- [ ] **Push/deploy/release approval:** no version bump, release-note entry, commit push, backend
  deploy or Sol release performed. Local commits only; awaiting explicit push approval.

## 40. Addendum — automatic updates (download automatically, install on quit/restart; version frozen)

- [x] **Setting (`Settings::auto_update`, on by default):** device-local preference with serde
  default true and migration for old `store.json`; preserved across sync `Settings` payloads so
  devices choose independently; switch in **Settings → Updates** ("Install updates automatically").
- [x] **Automatic download (`src/app.rs`):** when the startup/6-hour check finds a newer release and
  automatic updates are on, the verified download starts immediately (SHA-256/digest/size/magic
  checks unchanged). Download completion writes an atomic
  `<updates dir>/pending-update.json` marker with the `UpdateInfo` and source path. Turning the
  setting off removes the marker and falls back to **Update now** / **Restart & update**; turning it
  on while a release is available starts the download; while ready it restages the marker.
- [x] **Quiet ready UI (`src/views/mod.rs`, `src/views/releases.rs`):** ready state with automatic
  updates on uses a calm neutral sidebar card — **Update vX ready / Installs when Sol quits or
  restarts.** with an optional secondary **Restart now** button; Settings shows matching status and
  button. Manual mode keeps the accent banner and **Restart & update**. What's New notice matches.
- [x] **Install on quit or next launch (`src/entry.rs`, `src/updater.rs`):**
  - `on_quit` saves pending edits, then spawns the downloaded binary helper without `--launch` to
    atomically replace the target while Sol exits; next launch opens the new version.
  - `entry::run` (real non-CLI launches only, after single-instance handoff) checks
    `pending-update.json` before opening the window; if the download still exists, targets this exact
    install target/appearance and is newer than the running version, it spawns the helper with
    `--launch` and exits so the new version takes over. Stale/invalid markers are removed.
  - `can_replace_install` probes whether the install folder is writable before applying at
    startup/quit or manual restart, so read-only system installs never lose the app window; failures
    leave the marker for retry and manual installs from GitHub Releases always work.
- [x] **Tests:** updater unit tests for pending marker round-trip/validation/stale cleanup, helper
  plan without `--launch`, and read-only folder probe; headless test for default-on automatic
  download, pending marker, quiet banner/UI, optional quit hook guard in headless, Settings switch
  off/on clearing/restaging marker, enabling while available starts downloading, plus existing
  manual Update/Download/Restart flow kept with auto off.
- [x] **Scenes/docs:** new `update-ready` scene + tree assertions; settings trees assert the new
  switch; README/SYNC/index/llms updated.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **140 unit + 40 integration = 180
  tests**, **52 scene snapshots + 4 flows = 56 PNGs**, **1721 tree assertions across 40 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --lib --tests`).
  `update-ready.png` visually inspected.
- [ ] **Push/deploy/release approval:** no version bump, release-note entry, commit push, backend
  deploy or Sol release performed. Local commits only; awaiting explicit push approval.

## 41. Release v0.6.3 (December 27, 2026)

- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.6.3`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README examples/latest-release references, and
  added the **v0.6.3** entry to `src/releases.rs` covering all changes since v0.6.2: undo/redo,
  Trash and history; due dates/reminders/repeating to-dos; attachments with R2 sync and
  Markdown/zip/PDF import-export; threaded comments, @mentions and notifications; the `/app` PWA;
  richer Markdown with syntax-highlighted code; and automatic updates.
- [x] **Tests & screenshots:** updated release-notes headless/tree assertions (twelve bundled
  releases, v0.6.3 title/summary/highlights) and regenerated snapshots including
  `releases-dark.png`.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.6.3-x86_64.AppImage` (25 MB, SHA-256
  `c46e44643765f9695c2120dda4618f34166bf8cd49e052e9eabf0e15849e45af`) and
  `dist/Sol-0.6.3-x86_64-linux` (56 MB, SHA-256
  `562c07c34a78d5eabaa0b910fb190276548d1c1515851447b275ee1afa9a629d`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **140 unit + 40 integration = 180
  tests**, **52 scene snapshots + 4 flows = 56 PNGs**, **1735 tree assertions across 40 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --lib --tests`).
  `releases-dark.png` visually inspected with the new v0.6.3 entry.
- [x] **Publish v0.6.3:** pushed `main` (`4c57e8b`) and annotated tag `v0.6.3`; CI run
  `52043285804` and Release run `52043290504` both green; GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.6.3 published (not draft/prerelease) with all
  five assets (`Sol-0.6.3-x86_64.AppImage`, `Sol-0.6.3-x86_64-linux`,
  `Sol-0.6.3-Windows-x64-Setup.exe`, `Sol-0.6.3-Windows-x64.exe`, `Sol-0.6.3-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured).

## 42. Addendum — Time-input guardrails (version stays v0.6.3; local commit only)

- [x] **Typed time shaping (`sanitize_time_input` in `src/app.rs`):** keeps only ASCII digits and a
  colon; inserts the colon automatically for digit-only typing (`90000` → `9:00`, `11564` →
  `11:56`); caps text at `HH:MM` / `H:MM`; enforces 24-hour hour/minute ranges while ignoring
  out-of-range digits; preserves leading-zero-optional hours; wired via `on_input_change` +
  `TextEdit::amend_text` (keeps undo/caret) on both alarm time and to-do schedule time fields,
  clearing stale save errors on edit.
- [x] **Validation & UI:** `parse_time_hm` now requires two-digit minutes (1–2 digit hour still
  allowed); alarm and schedule time fields set `.max_len(5)` and live `.invalid(...)` / red border
  for partial or invalid times; schedule helper text switches to **Use 24-hour HH:MM, like
  09:30.** while invalid; alarm time field widened to fit `HH:MM` plus caret without clipping.
- [x] **Alarm time dial UI:** replaced bare floating `Hour ⌄ ⌃ 5 min ⌄ ⌃` labels (and an
  interim generic framed stepper) with a bespoke Rune Kit **Hour / Minute drum wheel** beside the
  guarded typed field — scroll/drag/tap rows or arrow keys on two tactile columns (`spin-button`
  roles, Values 09 / 30), Sol-palette indicator bands, centre separator, fade clipping and a quiet
  “Type freely, or scroll and drag the dials.” hint; wheel and typed text stay mirrored.
- [x] **Tests/docs:** unit tests for the sanitizer and strict minutes; headless typing test for both
  dialogs (`11564` → `11:56`, `90000` → `9:00`, `ab12cd:3x0!` → `12:30`, invalid minute tens
  ignored, save error + recovery); README updated; alarm dialog screenshots refreshed.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **141 unit + 41 integration = 182
  tests**, **52 scene snapshots + 4 flows = 56 PNGs**, **1758 tree assertions across 40 scenes**,
  SEO checks; Windows cross-check (`cargo check --target x86_64-pc-windows-gnu --all-targets`) clean.
- [ ] **Push/release:** local only; no version bump, tag, push or GitHub Release until explicitly
  approved.

## 43. Release v0.6.4 (December 27, 2026)

- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.6.4`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README release examples/latest references, and
  added the **v0.6.4** entry to `src/releases.rs` (**Guarded time inputs & tactile alarm dials**)
  covering live time shaping/range guardrails, two-digit minutes, inline hints, and the Rune Kit
  Hour / Minute drum picker.
- [x] **Tests & screenshots:** updated release-notes headless/tree assertions (thirteen bundled
  releases, v0.6.4 title/summary/highlights) and regenerated snapshots including
  `releases-dark.png` with the new entry.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.6.4-x86_64.AppImage` (25 MB, SHA-256
  `6e4dbfb8d1ee0e108f77dd4ccbdcb0909ab85b10b0bdd03d636c2c114bc60fc5`) and
  `dist/Sol-0.6.4-x86_64-linux` (56 MB, SHA-256
  `4a1d9001f12594766d256c90318ddee039b742767174c76a54d7a5a678285faa`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **141 unit + 41 integration = 182
  tests**, **52 scene snapshots + 4 flows = 56 PNGs**, **1758 tree assertions across 40 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).
  `releases-dark.png` visually inspected with the new v0.6.4 entry.
- [x] **Publish v0.6.4:** pushed `main` (`3050332`) and annotated tag `v0.6.4`; CI run
  `52055553506` and Release run `52055558426` both green; GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.6.4 published (not draft/prerelease) with all
  five assets (`Sol-0.6.4-x86_64.AppImage`, `Sol-0.6.4-x86_64-linux`,
  `Sol-0.6.4-Windows-x64-Setup.exe`, `Sol-0.6.4-Windows-x64.exe`, `Sol-0.6.4-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured).

## 44. Addendum — Keyline Icons duotone icon set (version stays v0.6.4; local commit only)

- [x] **Offline extraction:** used `@keyline-icons/mcp` 4.1.0 / Keyline Icons 4.1.0 (MIT) to map
  all 43 Sol `Icon` variants to rounded `duotone` SVGs and generated static path layers in
  `src/icons.rs` (24×24 grid; keyline strokes, muted 0.4 fills/strokes, miter joins and even-odd
  fill rules preserved). No JavaScript, npm dependency, icon font or runtime package in Sol.
- [x] **Two-tone renderer:** `icons::icon` composes each icon's layers with Rune
  `Shape::stroke_svg_styled` / `fill_svg_with`; stroke width scales as `2/24` of icon size with
  round caps/joins and 0.4 alpha on muted layers/fills, using the caller's palette color.
- [x] **Attribution/docs:** added `THIRD_PARTY.md` with the Keyline Icons MIT license; README
  architecture, file tree and license sections updated.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **142 unit + 41 integration = 183
  tests**, **52 scene snapshots + 4 flows = 56 PNGs**, **1758 tree assertions across 40 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).
  Refreshed dark-theme snapshots (`notes`, `todos`, `alarms`, `settings`, `comments`) visually
  inspected with the duotone set.
- [ ] **Push/release approval:** local only; no version bump, tag, push or GitHub Release.


## 45. Addendum — Realtime WebSocket push with HTTP polling fallback (version stays v0.6.4; local commit only)

- [x] **Backend realtime hub (../sol-backend/src/realtime.rs):** authenticated WebSocket upgrade at
  GET /api/ws?device_id=… on the existing HTTP server/port with bearer auth, per-connection page
  subscriptions re-checked against resource_shares/sync_records, 20s server pings and 75s idle
  timeout, bounded per-connection outbound queues, and an app-scoped RealtimeHub singleton (no
  global state leaking between test apps). Feature flag REALTIME_ENABLED (default true; 503
  handshake when off) and optional REALTIME_REDIS_URL pub/sub bridge for multi-replica fan-out,
  including remote subscription revocation/retention and token/user disconnect controls.
- [x] **Push coverage:** notifications changed (new/read/read-all), workspace/share changes
  (invite/accept/decline/update/revoke/page created/moved/restored/trashed/deleted), comments
  changed, page changed and cross-device sync_available (source device_id excluded),
  collaborative poll responses and page snapshots (deduplicated by page fingerprint), and
  signed_out on token rotation/logout/revocation/account deletion. Share revocation removes page
  subscriptions and clears presence immediately; group moves via normal /api/sync retain only
  current collaborators and notify affected users.
- [x] **Desktop client (src/realtime.rs, sharing.rs, social.rs, app.rs):** background tungstenite
  worker (rustls on Linux/macOS, Windows Schannel on Windows) with nonblocking I/O, command channel
  for page subscriptions/collab polls, Rune waker event delivery, reconnect with exponential
  backoff/jitter, 15s app pings, 55s idle timeout and device/token rotation restart.
  SOL_REALTIME_DISABLED=1 forces polling-only mode. While connected: collaborative polls travel
  over WS (0.75s cadence, 5s fallback timeout, stale revision guards, own-device presence
  filtering); workspace/comments/notifications/full-sync fallback cadence slows to
  120s/30s/120s/120s respectively and returns to 10s/2s/15s/30s immediately on disconnect.
  Push-triggered immediate refreshes and reconnect catch-up keep polling authoritative.
- [x] **Docs & deployment:** backend README/config table/API reference/realtime protocol section,
  .env.example, both Compose manifests and Dokploy notes; Sol README, docs/SYNC.md and this
  addendum updated with push/fallback behavior, feature flag and Redis guidance.
- [x] **Tests:** backend **34 feature tests + 6 unit tests** (realtime WebSocket
  share/notification pushes, sync device exclusion + logout close, collab push/presence/revocation/
  comments, group move revocation, invalid token rejection, Redis control wire tests); Sol
  **150 unit + 41 integration = 191 tests** including WebSocket worker subscribe/collab/reconnect
  tests and pushed collab page/error/fallback/timer tests.
- [x] **Verification:** Sol scripts/verify.sh green — fmt, clippy, **191 tests**, **52 scene
  snapshots + 4 flows = 56 PNGs**, **1758 tree assertions across 40 scenes**, SEO checks; Windows
  cross-check clean (cargo check --target x86_64-pc-windows-gnu --all-targets). Backend cargo test,
  cargo clippy --all-targets -- -D warnings and cargo fmt --check green.
- [ ] **Push/release approval:** local only; no version bump, tag, push or GitHub Release.

## 46. Addendum — Native calendar (Month + Upcoming, ICS, reminders, read-only event sharing; version stays v0.6.4; local commit only)

- [x] **Scope:** native-only calendar in Sol's Rust/Rune UI (no Google OAuth/API, no JavaScript).
  Includes dated to-dos and enabled alarms alongside new personal calendar events. Sidebar
  order/shortcuts: Notes (Ctrl/Cmd+1), To-dos (2), Calendar (3), Alarms (4), What's New (5).
- [x] **Model & recurrence:** added CalendarEvent/CalendarRepeat/CalendarColor and Store.events
  (repair/clamp helpers, local-date helpers) plus `src/calendar.rs` pure logic: local-calendar
  occurrence expansion (none/daily/weekly/monthly/yearly with month-end clamping, multi-day
  all-day ranges, Monday-first month grid), alarm occurrence aggregation (one-shot, weekly,
  legacy next occurrence), reminder scheduling with 09:00 local anchor for all-day events and
  per-occurrence dedupe, and ICS import/export (VEVENT fields, UTC/date/floating times, RRULE
  frequencies, VALARM, CATEGORIES color, line unfolding, friendly errors).
- [x] **Calendar UI (`src/calendar_ui.rs`, `src/views/calendar.rs`):** Month and Upcoming
  (renamed from Agenda) views; toolbar Today/prev/next/month title, Import .ics, Export .ics,
  New event; day cells with prioritized chips (events/shared, dated to-dos, alarms), +N more
  and a day overlay with New event on this day; event editor modal with title, all-day,
  start/end date pickers (month popup), 24h time inputs, repeat, reminder, five tints, location,
  notes, validation, delete and Share…; read-only shared-event viewer overlay. Dated to-do
  chips jump to their To-dos editor and alarm chips open the alarm editor. `Ctrl/Cmd+N`
  creates an event in Calendar. Calendar scenes `calendar`, `calendar-upcoming`,
  `calendar-light`, `calendar-editor` seed demo events without changing seeded store IDs.
- [x] **Sync & sharing:** Sol and backend sync gained the `calendar_event` kind with validated
  payload normalization/LWW/tombstones; backend added `kind = "event"` read-only sharing
  (forced `read` permission on create/update), shared events in `/api/shared` with_me/by_me,
  event resource titles/validation/notifications, and `workspace_changed` reason
  `event_updated` pushed to accepted recipients when the owner syncs changes. Sol share dialog
  shows a view-only event mode; recipients see shared events in Month/Upcoming and Shared with
  me with a read-only viewer; owner edits refresh shared copies and revocation removes them.
- [x] **Docs & scenes:** README, docs/SYNC.md, PLAN.md and ../sol-backend/README.md updated for
  calendar/event features, shortcuts, sync kind, shared events, screenshots and counts;
  `scripts/verify.sh` and `scripts/check_trees.py` add the four calendar scenes and assertions.
- [x] **Tests:** Sol **159 unit + 45 integration = 204 tests** (new calendar occurrence/reminder/
  ICS unit tests, calendar_event sync mapping test, tests/calendar.rs headless calendar UI/ICS/
  reminders/shared-event/time-guardrail tests, headless shortcut updates). Backend **35 feature + 6 unit tests**
  including realtime event share create/force-read/shared workspace/update notification/revoke.
- [x] **Verification:** Sol `scripts/verify.sh` green — fmt, clippy, **204 tests**, **56 scene
  snapshots + 4 flows = 60 PNGs**, **1918 tree assertions across 44 scenes**, SEO
  checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).
  Backend `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`
  green (41 tests). Calendar snapshots visually inspected (dark, light, Upcoming, editor).
- [ ] **Push/release approval:** local only; no version bump, tag, push or GitHub Release.

## 47. Release v0.6.5 (December 28, 2026)

- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.6.5`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion` plus calendar/WebSocket features, JSON-LD,
  screenshots and FAQ, `docs/llms.txt`, README release examples/What's New/latest references, and
  added the **v0.6.5** entry to `src/releases.rs` (**Native calendar, realtime push & fresh icons**)
  covering native calendar + ICS + view-only event sharing, WebSocket push with polling fallback,
  Keyline Icons duotone artwork and guarded event time inputs.
- [x] **Tests & screenshots:** updated release-notes headless/tree assertions (fourteen bundled
  releases, v0.6.5 title/summary/highlights) and regenerated snapshots including
  `releases-dark.png` with the new entry (visually inspected).
- [x] **Production backend WebSocket:** pushed `../sol-backend` main through `777ce97` (realtime
  hub, operational logs, calendar/event-sharing sync, production deployment guide); set
  `REALTIME_ENABLED=true` in the Dokploy SOL production app (single replica, no Redis needed) and
  confirmed auto-deploy `pRWoDJB8jrQ3tQDKFA7nb` completed at 01:19 UTC. Verified
  `GET /api/health` 200, `/api/ws` 401 unauthenticated, and authenticated
  `wss://sol-backend.kprsoftware.com/api/ws?device_id=…` returned `101 Switching Protocols`,
  `hello` and `pong` with startup log `fanout="local single-instance"` and client connect logs.
  No separate `ws-` hostname or port is required: WebSocket shares the HTTPS origin on port 443
  and the existing backend port 8000 behind Cloudflare/Traefik.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.6.5-x86_64.AppImage` (25 MB, SHA-256
  `81fb2e1db4b0f57d0d4a63fb14884b54bde3b34d2e17eba2f806247d2b776680`) and
  `dist/Sol-0.6.5-x86_64-linux` (57 MB, SHA-256
  `3ffbc25d5c82230c7e72e19b04c6126d3b3ded159b4c1638c403feb6bca3f0f3`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **159 unit + 45 integration = 204
  tests**, **56 scene snapshots + 4 flows = 60 PNGs**, **1918 tree assertions across 44 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).
- [x] **Publish v0.6.5:** pushed `main` (`c813a17`) and annotated tag `v0.6.5`; CI run
  `52202893347` and Release run `52202899377` both green; GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.6.5 published (not draft/prerelease) with all
  five assets (`Sol-0.6.5-x86_64.AppImage`, `Sol-0.6.5-x86_64-linux`,
  `Sol-0.6.5-Windows-x64-Setup.exe`, `Sol-0.6.5-Windows-x64.exe`, `Sol-0.6.5-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured). GitHub Pages run
  `52202891141` succeeded and the live site reports `softwareVersion` `0.6.5`.

## 48. Release v0.6.6 (December 28, 2026)

- [x] **Fix:** avatar download cap raised from 2 MiB to 10 MiB with a regression test
  (`sync::tests::avatar_download_accepts_multi_megabyte_photos`); Ocean profile photos up to
  multi-megabyte sizes (3054×3109 JPEG ≈ 2.6 MB) now load in the sidebar and Account window.
  HTTPS-only/credential-free/size-capped avatar rules remain intact.
- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.6.6`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README release examples/What's New/latest
  references, and added the **v0.6.6** entry to `src/releases.rs`
  (**High-resolution Ocean avatars**).
- [x] **Tests & screenshots:** updated release-notes headless/tree assertions (fifteen bundled
  releases, v0.6.6 title/summary/highlights) and regenerated snapshots including
  `releases-dark.png` with the new entry (visually inspected).
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.6.6-x86_64.AppImage` (25 MB, SHA-256
  `2456ebc7e89c9f1f1d9255691cc7d400db1c98878517457aa0b39192b1d8552b`) and
  `dist/Sol-0.6.6-x86_64-linux` (57 MB, SHA-256
  `6c55796a4e789c21874bed59e3053f1e054f3809a6ae1375650ae7b8f71889ee`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **160 unit + 45 integration = 205
  tests**, **56 scene snapshots + 4 flows = 60 PNGs**, **1930 tree assertions across 44 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).

- [x] **Publish v0.6.6:** pushed `main` (`9f5c094`) and annotated tag `v0.6.6`; CI run
  `52206942066` and Release run `52206948847` both green; GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.6.6 published (not draft/prerelease) with all
  five assets (`Sol-0.6.6-x86_64.AppImage`, `Sol-0.6.6-x86_64-linux`,
  `Sol-0.6.6-Windows-x64-Setup.exe`, `Sol-0.6.6-Windows-x64.exe`, `Sol-0.6.6-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured).

## 49. Release v0.6.7 (December 28, 2026)

- [x] **Fix:** shared-page header controls remain fixed when live permission changes add or remove
  the Delete action; the header always reserves a 32px delete slot, and a regression assertion in
  `tests/share_collab.rs` locks the Page history button rect across a live permission upgrade.
  Updated shared-page snapshots (`shared-page-dark.png`, `shared-edit-dark.png`,
  `shared-readonly-dark.png`, `shared-people-dark.png`, `comments-dark.png`).
- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.6.7`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README release examples/What's New/latest
  references, and added the **v0.6.7** entry to `src/releases.rs`
  (**Steady shared-page header**).
- [x] **Tests & screenshots:** updated release-notes headless/tree assertions (sixteen bundled
  releases, v0.6.7 title/summary/highlights) and regenerated snapshots including
  `releases-dark.png` with the new entry (visually inspected).
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.6.7-x86_64.AppImage` (25 MB, SHA-256
  `12b547764a17bf9ff4966b8b76818dd6cf90b2baad5d2a815e1652f416669c38`) and
  `dist/Sol-0.6.7-x86_64-linux` (57 MB, SHA-256
  `504507d490c865403d0ced0ca606704a3216c673d5ce9d610cc82b15e6862669`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **160 unit + 45 integration = 205
  tests**, **56 scene snapshots + 4 flows = 60 PNGs**, **1942 tree assertions across 44 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).
- [x] **Publish v0.6.7:** pushed `main` (`48e233d`) and annotated tag `v0.6.7`; CI run
  `52209603623` and Release run `52209610341` both green; GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.6.7 published (not draft/prerelease) with all
  five assets (`Sol-0.6.7-x86_64.AppImage`, `Sol-0.6.7-x86_64-linux`,
  `Sol-0.6.7-Windows-x64-Setup.exe`, `Sol-0.6.7-Windows-x64.exe`, `Sol-0.6.7-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured). GitHub Pages updated
  and the live site reports `softwareVersion` `0.6.7`.

## 50. Build & deployment speedups (December 28, 2026; version stays v0.6.7)

- [x] **CI split:** Sol `ci.yml` on push/PR/manual now runs only fmt, clippy, the Linux headless
  verification (tests/snapshots/flows/trees/SEO + screenshots artifact) and Windows fmt/clippy/
  `cargo test`. Removed the `linux-artifacts` job and the Windows release build/installer/package/
  upload steps from CI; Linux and Windows artifacts are built only by `release.yml` on tags or
  manual release dispatch.
- [x] **sccache:** added `mozilla-actions/sccache-action@v0.0.11` with the GitHub Actions cache
  backend (`SCCACHE_GHA_ENABLED=true`, `RUSTC_WRAPPER=sccache`) to both Sol CI test jobs and both
  Release build jobs, plus the backend CI Rust job.
- [x] **rust-cache hygiene:** Sol CI test jobs keep `Swatinem/rust-cache@v2` with explicit
  `sol-<os>-debug` keys and `save-if` limited to `main`/tags (Windows too); Release build jobs no
  longer restore debug target caches. Backend CI's rust-cache uses explicit
  `sol-backend-linux-debug` key and `main`/tags `save-if`.
- [x] **LTO review:** kept `lto = "thin"` in `Cargo.toml` to avoid trading runtime performance for
  build time without benchmarks; config is unchanged and can be revisited if release builds still
  dominate.
- [x] **Backend Docker dependency layer:** `Dockerfile` builder now compiles third-party
  dependencies against stubbed `src/main.rs` / empty `src/lib.rs` in a cached layer with a BuildKit
  cache mount for `/usr/local/cargo/registry`; after `COPY src`/`COPY database` it touches source
  files and runs the final release build, so source-only deployments recompile only the final
  `sol-backend` crate.
- [x] **Docs & verification:** README workflow table/caching notes and backend README Docker cache
  note updated; both workflow YAML files parse, Sol SEO checks pass, backend `cargo fmt --check`
  and full tests remain green. No version bump, tag, push or release.

## 51. Release v0.6.8 (December 28, 2026)

- [x] **Fix:** pushed collaborative page snapshots now preserve the viewer's own effective
  permission; only the direct response to their own collab poll can change edit/delete access.
  This stops the Delete button and permission metadata from pulsing while other collaborators
  poll/edit. Added `realtime::tests::pushed_page_snapshots_do_not_overwrite_my_permission` (plus
  the earlier header-slot regression coverage).
- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.6.8`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README release examples/What's New/latest
  references, and added the **v0.6.8** entry to `src/releases.rs` (**Calm shared-page permissions**).
  Includes the v0.6.7 shared-page header fix and the CI/Docker build speedups from section 50.
- [x] **Tests & screenshots:** updated release-notes headless/tree assertions (seventeen bundled
  releases, v0.6.8 title/summary/highlights) and regenerated snapshots including
  `releases-dark.png` with the new entry.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.6.8-x86_64.AppImage` (25 MB, SHA-256
  `44044ee81d738056891977d26b29d7fa3e2fed537a9934570108a5572614b39d`) and
  `dist/Sol-0.6.8-x86_64-linux` (57 MB, SHA-256
  `6dd55e4f15a25c7169b9b427137daa08f353de256af5fcf694d0a32f36b9fe37`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **161 unit + 45 integration = 206
  tests**, **56 scene snapshots + 4 flows = 60 PNGs**, **1954 tree assertions across 44 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).
- [x] **Publish v0.6.8:** pushed `main` (`c7d2c22`) and annotated tag `v0.6.8`; Release run
  `52216525835` green; CI run `52216520739` green after rerunning the Windows job (transient
  updater-mock test flake). GitHub Release https://github.com/AntlersLabs/sol/releases/tag/v0.6.8
  published (not draft/prerelease) with all five assets (`Sol-0.6.8-x86_64.AppImage`,
  `Sol-0.6.8-x86_64-linux`, `Sol-0.6.8-Windows-x64-Setup.exe`, `Sol-0.6.8-Windows-x64.exe`,
  `Sol-0.6.8-Windows-x64.zip`). Windows jobs used the unsigned path (SignPath variables not
  configured). GitHub Pages updated and the live site reports `softwareVersion` `0.6.8`.

## 52. Release v0.6.9 (December 28, 2026)

- [x] **Fix:** Windows CI updater mock server now sets accepted streams back to blocking mode
  (Windows inherited nonblocking state from the listener, causing intermittent empty reads/404s)
  and reads complete HTTP headers before routing; update-check assertion now surfaces the error.
- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.6.9`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README release examples/What's New/latest
  references, and added the **v0.6.9** entry to `src/releases.rs` (**Rock-solid Windows CI**).
- [x] **Tests & screenshots:** updated release-notes headless/tree assertions (eighteen bundled
  releases, v0.6.9 title/summary/highlights) and regenerated snapshots including
  `releases-dark.png` with the new entry.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.6.9-x86_64.AppImage` (25 MB, SHA-256
  `813a0ab7524b38df5a1412f4a49d14ad4059f2dc0afde1e108ce4b44bf0b98e1`) and
  `dist/Sol-0.6.9-x86_64-linux` (57 MB, SHA-256
  `1727d119996275b28f4452527e056e2e4057647ce87b175ea5795e6d039f93b8`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **161 unit + 45 integration = 206
  tests**, **56 scene snapshots + 4 flows = 60 PNGs**, **1966 tree assertions across 44 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).
- [x] **Publish v0.6.9:** pushed `main` (`4b8a431`) and annotated tag `v0.6.9`; CI run
  `52224455674` and Release run `52224461024` both green (Windows tests passed); GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.6.9 published (not draft/prerelease) with all
  five assets (`Sol-0.6.9-x86_64.AppImage`, `Sol-0.6.9-x86_64-linux`,
  `Sol-0.6.9-Windows-x64-Setup.exe`, `Sol-0.6.9-Windows-x64.exe`, `Sol-0.6.9-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured). GitHub Pages updated
  and the live site reports `softwareVersion` `0.6.9`.

## 53. UX top picks (December 28, 2026; shipped in v0.7.0)

- [x] **Command palette (Ctrl/Cmd+K):** new `palette.rs` + overlay with actions (Quick capture,
  new page/to-do/event/alarm, go to sections, Settings/Account, toggle theme, What's New) and live
  filtering across pages, to-dos, events and alarms; Up/Down/Enter/Esc keyboard navigation, modal
  focus trap, result kinds and calm Sol styling; `command-palette` snapshot/tree scene.
- [x] **Quick Capture:** `quick_capture.rs` natural date/time parser (today/tomorrow/tonight,
  weekdays, month names, ISO dates, in N days/weeks, 24-hour and am/pm times) + capture overlay
  with Note / To-do / Event tabs, live parsed preview and inline errors; saves notes, to-dos and
  timed/all-day events. Opens from **Ctrl/Cmd+Shift+Space** or tray **Quick capture…** (processed
  on the next poll even while hidden/settings are open; rendered above other dialogs).
  `quick-capture` snapshot/tree scene and parser/headless/tray tests.
- [x] **Clipboard image/file paste:** Edit body `on_input_paste` routes files and PNG images
  through the existing 2 MB attachment pipeline (local and shared editable pages), keeping the
  snippet insertion/caret behavior and falling back to normal text paste; end-to-end headless
  test pastes a file + PNG together and verifies snippets, metadata and plain-text paste.
- [x] **Undo toasts:** `toast_undo` + inline **Undo** button on delete to-do, clear completed,
  delete alarm/group, calendar event delete/save/move and repeat-occurrence splits; undo slices
  now include `CalendarEvent` so event deletes/moves/exclusions restore precisely. Added
  `undo-toast` scene and todo/event undo tests.
- [x] **Richer global search + in-page find:** sidebar search keeps page results (title/body)
  and adds grouped to-do, event and alarm hits with icons/captions and click-to-open; header/
  placeholder updated, Esc clears. In-page find (**Ctrl/Cmd+F**) adds a compact bar with live
  `N of M` count, Enter/Shift+Enter and prev/next buttons, matches highlighted in Preview
  (paragraphs, headings, quotes, lists, code lines and table cells) and Edit body highlights +
  active TextEdit selection, plus mode-switch sync and per-page reset; `note-find` and
  `search` scenes and headless tests.
- [x] **Calendar drag-and-drop + repeat scope:** Month day cells (and Upcoming day groups)
  accept personal event drags with source dimming and accent target highlight; timed events keep
  local wall time, all-day events keep length, cross-day drops toast with Undo. Repeating event
  save/delete/drag prompts **This occurrence / All events / Cancel**: This occurrence adds the
  occurrence start to synced `excluded_ms` and creates/updates a standalone event (or hides a
  dropped occurrence); All events updates/moves the series and shifts exclusions. Added
  `CalendarEvent.excluded_ms` to model/sync payloads and backend validation (max 512), with
  local sync round-trip coverage. `calendar-drag` / `calendar-scope` scenes and full headless
  drag + scope edit/move/delete/undo test.
- [x] **Verification & docs:** Sol `scripts/verify.sh` green — fmt, clippy, **167 unit + 53
  integration = 220 tests**, **63 scene snapshots + 4 scripted flows = 67 PNGs**, **2129 tree
  assertions across 51 scenes**, SEO checks; new screenshots visually inspected. Backend
  `cargo fmt --check`, clippy and tests clean (41 tests including excluded_ms validation). README/SYNC/PLAN
  updated. Shipped in v0.7.0 (section 54).

## 54. Release v0.7.0 (December 28, 2026)

- [x] **Features shipped:** the UX top picks from section 53 — **Ctrl/Cmd+K command palette**
  (actions, pages, to-dos, events, alarms), **Quick Capture** from `Ctrl/Cmd+Shift+Space` or the
  tray menu with natural date/time parsing and live preview, **calendar drag-and-drop** in Month
  and Upcoming plus **This occurrence / All events** repeat scope backed by synced
  `excluded_ms`, **richer sidebar search** across pages/to-dos/events/alarms, **`Ctrl/Cmd+F` in-page find** with Preview/Edit highlights and counts, **clipboard image/file paste** in the
  Edit body, and **inline Undo toasts** covering deletes, clears, groups, calendar events and
  repeat-occurrence splits.
- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.7.0`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README release examples/What's New/latest
  references, and added the **v0.7.0** entry to `src/releases.rs`
  (**Command palette, Quick Capture & calendar polish**); updated landing-page feature list/card
  and `docs/llms.txt` with the new UX features.
- [x] **Tests & screenshots:** updated release-notes headless/tree assertions (nineteen bundled
  releases, v0.7.0 title/summary/highlights) and moved updater mock fixtures/scenes to v0.7.1;
  regenerated all snapshots (sidebar What's New count 19, new `releases-dark.png` entry) and
  visually inspected the release tab, update banner and UX scenes.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.7.0-x86_64.AppImage` (25 MB, SHA-256
  `7b331f8e6c2349ff545a373d3c4e4821ca774ebfdc157da01f02b392b518f268`) and
  `dist/Sol-0.7.0-x86_64-linux` (57 MB, SHA-256
  `480c225964a2d128236cd73b0c7dbad427e3dd48285fe60d3dd2f8de0ee6c002`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **167 unit + 53 integration = 220
  tests**, **63 scene snapshots + 4 flows = 67 PNGs**, **2129 tree assertions across 51 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).
  Backend `cargo fmt --check`, clippy and 41 tests pass.
- [x] **Publish v0.7.0:** pushed `main` (`f21b932`) and annotated tag `v0.7.0`; backend `main`
  pushed (`6f916cf`, auto-deploy via Dokploy; production `/api/health` ok, backend Rust and Docker
  image CI jobs green while the pre-existing Frontend formatting lint job remains red). Sol CI run
  `52309669179` green (Linux headless verification + Windows tests, 5m56s); Release run
  `52309678008` green (Linux 8m24s, Windows 9m30s, publish 34s); GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.7.0 published (not draft/prerelease) with all
  five assets (`Sol-0.7.0-x86_64.AppImage`, `Sol-0.7.0-x86_64-linux`,
  `Sol-0.7.0-Windows-x64-Setup.exe`, `Sol-0.7.0-Windows-x64.exe`, `Sol-0.7.0-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured). GitHub Pages updated
  and the live site reports `softwareVersion` `0.7.0`.

## 55. Monthly-repeat alarms (December 29, 2026; shipped in v0.7.1)

- [x] **Model & scheduling:** added `Alarm.monthly_day: Option<u8>` (serde default) with `is_monthly`,
  `is_once`, `repeat_label` (`Monthly on the 15th`) and `ordinal_day`; store repair clamps 1–31 and
  normalizes monthly alarms to `Repeat::NONE`. Added `alarm::next_monthly_occurrence` with
  start-date bounds, strict-after logic and last-day clamping for shorter months (31 → Feb 28/29,
  Apr 30; 30/29 in February too); `occurrence_after`, due checks, snooze and dismiss handle monthly
  alarms (dismiss keeps them enabled), and calendar alarm expansion includes clamped monthly dates.
- [x] **Editor & UI:** Redesigned the alarm modal into a compact two-column **alarm composer**: a
  priority-tinted time card (typed field + Hour/Minute drum dials), a clear **Once / Weekly /
  Monthly** segmented repeat control, date/start-date row, right-column label/group/2×2 priority grid
  with Test sound, and a live **Coming up** preview showing the next three rings. Weekly mode has
  weekday chips + Every day; Monthly mode swaps them for a `‹ Day 31 ›` stepper (wrap 1–31) plus a
  **Last day** shortcut and clamping explanation. The preview visibly shows clamped dates
  (Dec 31 → Jan 31 → Feb 28) so shorter-month behavior is obvious before saving. Picking a date
  while Monthly is active now automatically updates the monthly day to that date's day-of-month
  (bug fix). Alarm cards, ring overlay, calendar entries, palette and search use `Monthly on the
  Nth` labels. Updated `alarm-monthly`, `alarm-editor`, `alarm-new`, `alarm-calendar` scenes and
  visually inspected all states.
- [x] **Sync & backend:** `AlarmPayload` carries `monthly_day` with serde default on both Sol and
  backend; remote monthly alarms normalize away stale weekly bits; backend validation rejects days
  outside 1–31 and caps payload shape. Added Sol sync round-trip test (`monthly_day: 31` pushed,
  `15` applied, weekly mask cleared) and backend validation assertion. Backend tests all pass (41);
  backend change is local/uncommitted and must deploy with the next Sol release push.
- [x] **Tests & docs:** 173 unit + 54 integration = 227 tests; 64 scene snapshots + 4 flows = 68
  PNGs; **2201 tree assertions across 52 scenes**; `scripts/verify.sh` green; README/llms/SYNC/landing
  feature copy updated. Shipped in v0.7.1 (section 56).

## 56. Release v0.7.1 (December 29, 2026)

- [x] **Features shipped:** monthly-repeat alarms on days 1–31 with last-day clamping for shorter
  months (31 → Feb 28/29, Apr 30; original day preserved), **Last day** shortcut, start-date bounds,
  snooze/dismiss semantics and calendar occurrences; plus a redesigned compact two-column **alarm
  composer** (priority-tinted time card, Once / Weekly / Monthly segmented control, weekday chips
  with Every day, monthly day stepper, 2×2 priority grid with Test sound, and a live **Coming up**
  next-ring preview showing clamping) and the date-picker bug fix where changing the date in Monthly
  mode now updates the monthly day automatically. `Alarm.monthly_day` syncs through Sol and backend
  payloads with 1–31 validation.
- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.7.1`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README release examples/What's New/latest
  references, and added the **v0.7.1** entry to `src/releases.rs` (**Monthly-repeat alarms**);
  updated landing/llms/SYNC alarm copy.
- [x] **Tests & screenshots:** updated release-notes headless/tree assertions (twenty bundled
  releases, v0.7.1 title/summary/highlights), moved updater mock fixtures/scenes to v0.7.2, and
  regenerated all snapshots (What's New count 20, new `alarm-monthly.png`, redesigned `alarm-editor`
  / `alarm-new` / `alarm-calendar` scenes); visually inspected monthly, weekly and one-shot modal
  states plus release notes.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.7.1-x86_64.AppImage` (25 MB, SHA-256
  `078d8fbf41aa133ba7bea12d883efd62c9975156923f0136c48313804c3b9579`) and
  `dist/Sol-0.7.1-x86_64-linux` (57 MB, SHA-256
  `845a9e2992877b64cacb8a6e5dc35a5184d1bd72867707342e5885d0b910c05e`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Verification:** `scripts/verify.sh` green — fmt, clippy, **173 unit + 54 integration = 227
  tests**, **64 scene snapshots + 4 flows = 68 PNGs**, **2201 tree assertions across 52 scenes**,
  SEO checks; Windows cross-check clean (`cargo check --target x86_64-pc-windows-gnu --all-targets`).
  Backend `cargo fmt --check`, clippy and 41 tests pass.
- [x] **Publish v0.7.1:** pushed `main` (`c002a69`) and annotated tag `v0.7.1`; backend `main`
  pushed (`e5f9321`, auto-deploy via Dokploy; production `/api/health` ok, backend Rust CI green
  while the Docker image job was still running and the pre-existing Frontend formatting lint
  remains red). Sol CI run `52472177015` green (Linux headless verification + Windows tests, 4m56s);
  Release run `52472185344` green (12m02s); GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.7.1 published (not draft/prerelease) with all
  five assets (`Sol-0.7.1-x86_64.AppImage`, `Sol-0.7.1-x86_64-linux`,
  `Sol-0.7.1-Windows-x64-Setup.exe`, `Sol-0.7.1-Windows-x64.exe`, `Sol-0.7.1-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured). GitHub Pages updated
  and the live site reports `softwareVersion` `0.7.1`.

## 57. Sharing to-dos & alarms (December 30, 2026)

- [x] **Backend sharing kinds & workspace:** extended `resource_shares` handling to `todo`,
  `todo_group`, `alarm` and `alarm_group` alongside `page`, `group` and `event`.
  `GET /api/shared` now returns `with_me.todo_groups/todos/alarm_groups/alarms` (group-derived items,
  owner badge, schedule/reminder/alarm fields, effective permission) and `by_me` id lists; pending
  invitations include kind-aware titles and item counts. To-do to-do groups use the existing
  `read`/`edit`/`delete` permission model; alarms are forced collaborative (`edit`) with no
  permission levels. Notifications (invite, accept/decline, revoke) use kind-correct titles/nouns,
  and adding items to shared groups creates `shared_item_added` inbox entries.
- [x] **Backend shared mutations:** added `PATCH`/`DELETE /api/shared/todos/{id}`,
  `POST /api/shared/todo-groups/{group_id}/todos`, `PATCH`/`DELETE /api/shared/alarms/{id}` and
  `POST /api/shared/alarm-groups/{group_id}/alarms` (all scoped by `owner_user_id`). Mutations write
  the owner's canonical sync record with actor attribution, validate merged payloads, lock the
  owner row for monotonic timestamps, push `sync_available` to the owner and `workspace_changed` to
  collaborators, and clean up direct shares on delete. Alarm actions cover dismiss (clears snooze,
  disables one-shots), snooze (five-minute re-ring) and set-enabled; to-do completion clears
  reminders. `/api/sync` now sends workspace refresh hints to accepted recipients for todo, to-do
  group, alarm, alarm group and event changes.
- [x] **Sol shared workspace & actions:** added client DTOs/requests for shared to-dos/alarms and
  their mutation endpoints, inline shared to-do editing, add-to-shared-group actions, shared alarm
  enable/edit/delete/add flows, `ShareKind` dialogs for all four new kinds, and owner badges in
  `Shared with you` lists plus the sidebar. Shared to-do group sharing respects edit/delete; alarm
  dialogs hide the permission picker and show **Collaborative**.
- [x] **Shared alarms ring & shared reminders notify:** recipient devices schedule shared alarms
  alongside local ones, including snooze and dismiss from the full-window overlay, tray menu and
  system notification actions, with a **Shared by …** badge and stale-snooze suppression after
  local dismissal. Shared to-do reminders fire once per remind instant with **Complete** /
  **Snooze 10 min** notifications (read-only shares get an informational notification).
- [x] **Tests & docs:** Sol `scripts/verify.sh` green — fmt, clippy, **173 unit + 60 integration
  = 233 tests**, **69 scene snapshots + 4 scripted flows = 73 PNGs**, **2285 tree assertions
  across 57 scenes**, SEO checks; new shared scenes (`todos-shared`, `alarms-shared`, `share-todo`,
  `share-alarm`, `ring-shared`) rendered and visually inspected. Backend `cargo fmt --check`, clippy
  and **43 tests** (including `tests/shared_items.rs` and realtime shared-alarm hint coverage)
  pass. Updated README, SYNC, landing page/llms, backend README and this plan. Shipped in v0.7.2
  (section 58).


## 58. Release v0.7.2 (December 31, 2026)

- [x] **Features shipped:** sharing for to-dos, to-do groups, alarms and alarm groups — todo
  permissions (View only / Can edit / Can edit & delete), permissionless collaborative alarms,
  shared alarm ringing with dismiss/snooze, add-to-shared-group flows, shared reminders with
  Complete/Snooze notifications, group-add/invitation notifications, cross-account realtime sync
  and backend shared mutation endpoints.
- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.7.2`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README release examples/What's New/latest
  references, and added the **v0.7.2** entry to `src/releases.rs` (**Shared to-dos & alarms**);
  moved updater mock fixtures/scenes to v0.7.3.
- [x] **Tests & screenshots:** verified `scripts/verify.sh` — fmt, clippy, **173 unit + 60
  integration = 233 tests**, **69 scene snapshots + 4 scripted flows = 73 PNGs**, **2285 tree
  assertions across 57 scenes**, SEO checks; new shared screenshots and v0.7.2 What's New rendered
  and visually inspected. Backend `cargo fmt --check`, clippy and **43 tests** pass.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com bash scripts/build-appimage.sh`
  produced `dist/Sol-0.7.2-x86_64.AppImage` (25 MB, SHA-256
  `103cfe35f9bd7381abab56331e1991aa8abb6ebb2bd98d29babefc93dc326cdc`) and
  `dist/Sol-0.7.2-x86_64-linux` (58 MB, SHA-256
  `3364aef0399b8798053660ee5e57e382b0c3213a689b8f44afaa707f472a3d63`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build`.
- [x] **Publish v0.7.2:** pushed backend `main` (`d112baa`, auto-deployed via Dokploy; production
  `/api/health` ok and shared to-do/alarm routes live) and Sol `main` (`1a961c6`) plus annotated tag
  `v0.7.2`. Sol CI run `52872758305` green; Pages run `52872755331` green; Release run
  `52872765506` green (Linux 6m20s, Windows 10m21s, publish 35s). GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.7.2 published (not draft/prerelease) with all
  five assets (`Sol-0.7.2-x86_64.AppImage`, `Sol-0.7.2-x86_64-linux`,
  `Sol-0.7.2-Windows-x64-Setup.exe`, `Sol-0.7.2-Windows-x64.exe`, `Sol-0.7.2-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured). Live site reports
  `softwareVersion` `0.7.2`. Backend CI run `52872737595`: Rust green, Frontend failure is the
  pre-existing repo formatting lint, Docker image job was still running at report time.

## 59. Release v0.7.3 (January 2, 2027)

- [x] **Features shipped:** backend remote MCP server (Streamable HTTP `/api/mcp`, personal
  `sol_mcp_…` bearer tokens, JSON-RPC initialize/ping/tools list/call, tools for notes, to-dos,
  groups, calendar events, alarms, shared items and notifications, account-scoped isolation,
  accepted-share permissions, normal sync writes with realtime hints) and Sol Settings **MCP
  access** panel (Enable MCP toggle, MCP address with Copy address, generate multiple keys with
  one-time Copy key, read-only / read & write labels, per-key Revoke, calm errors, persisted local
  toggle).
- [x] **Version & metadata:** bumped `Cargo.toml`/`Cargo.lock` to `0.7.3`, `installer/sol.iss`
  `AppVersion`, `docs/index.html` `softwareVersion`, README release examples/What's New/latest
  references, `docs/SYNC.md`, `docs/llms.txt`, and added the **v0.7.3** entry to `src/releases.rs`
  (**MCP access & personal keys**); moved updater mock fixtures/scenes to v0.7.4.
- [x] **Tests & screenshots:** verified `scripts/verify.sh` — fmt, clippy, **234 tests** (173 unit +
  61 integration), **69 scene snapshots + 6 scripted flows = 75 PNGs**, **2348 tree assertions
  across 57 scenes**, SEO checks; new `settings-mcp` scene and `flow-settings-mcp.png` /
  `flow-settings-mcp-keys.png` rendered and visually inspected, plus regenerated release notes and
  update-available screenshots. Backend `cargo fmt --check`, clippy and **47 tests** (including 3
  new MCP integration tests) pass. Windows cross-check
  `cargo check --target x86_64-pc-windows-gnu --all-targets` passed.
- [x] **Local release build:** `SOL_UPDATE_REPO=AntlersLabs/sol
  SOL_DEFAULT_BACKEND_URL=https://sol-backend.kprsoftware.com cargo build --release` +
  `scripts/build-appimage.sh --no-build` produced `dist/Sol-0.7.3-x86_64.AppImage` (25 MB, SHA-256
  `0ee99d91a3aecdf90af337d6326121569aa1346a50a21165037e4a6ca72a8f46`) and
  `dist/Sol-0.7.3-x86_64-linux` (58 MB, SHA-256
  `ff95164306cf4e29898a9277ef224e7b5f1bac188b4b944272f5c7e7cabe1b70`), and refreshed the local
  install at `~/.local/bin/sol` via `scripts/install-linux.sh --no-build --no-autostart`.
- [x] **Publish backend:** pushed backend `main` (`8cabafc`, auto-deployed via Dokploy; production
  `/api/mcp` answers 401 with `WWW-Authenticate: Bearer realm="sol-mcp"`, a fake `sol_mcp_…`
  token is rejected by the migrated `mcp_tokens` table and `/api/health` is ok). Backend CI run
  `53230171491`: Rust and Docker image jobs succeeded; Frontend failure is the pre-existing
  formatting lint.
- [x] **Publish v0.7.3:** pushed Sol `main` (`8a40aaa`) plus annotated tag `v0.7.3`.
  Sol CI run `53232330701` green (Linux tests/headless + Windows tests); Pages run
  `53232328943` green and the live site reports `softwareVersion` `0.7.3`; Release run
  `53232335933` green (Linux 8m47s, Windows 15m17s, publish 32s). GitHub Release
  https://github.com/AntlersLabs/sol/releases/tag/v0.7.3 published (not draft/prerelease)
  with all five assets (`Sol-0.7.3-x86_64.AppImage`, `Sol-0.7.3-x86_64-linux`,
  `Sol-0.7.3-Windows-x64-Setup.exe`, `Sol-0.7.3-Windows-x64.exe`, `Sol-0.7.3-Windows-x64.zip`).
  Windows jobs used the unsigned path (SignPath variables not configured). Local MCP flow was
  also exercised end-to-end from OpenCode against the local backend before release.
