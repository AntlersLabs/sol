//! Sol — Notion-like notes, to-dos and alarms for Windows and Linux, built with Rune.

#![forbid(unsafe_code)]
// Release builds on Windows are GUI apps: no console window flashes open behind Sol.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    // The downloaded new binary runs in helper mode to replace the installed copy and relaunch.
    if let Some(code) = sol::updater::run_helper_if_requested() {
        std::process::exit(code);
    }
    sol::entry::run();
}
