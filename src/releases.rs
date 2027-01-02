//! Bundled release notes and author credits shown on the **What's New** tab.
//!
//! Release notes ship inside the binary so they work offline. Keep the newest entry first and
//! make sure its version matches the crate version (the unit test below enforces that).

/// A person credited on the What's New tab (the first entry is the primary author).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Author {
    pub name: &'static str,
    pub handle: &'static str,
    pub role: &'static str,
    pub org: &'static str,
}

/// One grouped list of highlights inside a release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReleaseSection {
    pub heading: &'static str,
    pub items: &'static [&'static str],
}

/// A single release entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReleaseNote {
    /// Bare semantic version, e.g. `0.1.0`.
    pub version: &'static str,
    /// Git tag, e.g. `v0.1.0`.
    pub tag: &'static str,
    /// Human-readable release date.
    pub date: &'static str,
    /// Short headline for the release.
    pub title: &'static str,
    /// One-sentence summary shown under the headline.
    pub summary: &'static str,
    /// Names of the authors credited for this release (must match entries in [`AUTHORS`]).
    pub authors: &'static [&'static str],
    pub sections: &'static [ReleaseSection],
}

pub const REPOSITORY_LABEL: &str = "github.com/AntlersLabs/sol";
pub const REPOSITORY_URL: &str = "https://github.com/AntlersLabs/sol";

/// Authors and maintainers, primary author first.
pub const AUTHORS: &[Author] = &[Author {
    name: "Fahad Bhuiyan",
    handle: "eXeis-ixt",
    role: "Author & maintainer",
    org: "AntlersLabs",
}];

/// Release notes, newest first. The newest entry is the running build's release.
pub const RELEASES: &[ReleaseNote] = &[
    ReleaseNote {
        version: "0.7.3",
        tag: "v0.7.3",
        date: "January 2, 2027",
        title: "MCP access & personal keys",
        summary: "Connect AI clients like OpenCode or Claude to your Sol account over the remote MCP server, with Settings controls to copy the MCP address, generate personal keys and revoke them anytime.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "MCP in Settings",
                items: &[
                    "Turn on Enable MCP in Settings to show your Sol MCP address with a Copy address button. Generate a key for each AI client; the new key appears once with a Copy key button so you can store it safely.",
                    "Every key shows whether it has read-only or read & write access, and you can revoke any key immediately without signing out your devices.",
                ],
            },
            ReleaseSection {
                heading: "Remote MCP for your Sol account",
                items: &[
                    "The Sol backend now exposes an authenticated MCP server over Streamable HTTP with tools for notes, to-dos, groups, calendar events, alarms, shared-with-you items and notifications.",
                    "Tool calls are scoped to the Sol account that owns the key and respect sharing permissions; changes write through normal sync so they arrive on your devices.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.7.2",
        tag: "v0.7.2",
        date: "December 31, 2026",
        title: "Shared to-dos & alarms",
        summary: "Share to-dos and to-do groups with permissions, share alarms and alarm groups with no permission levels so they ring on recipients' devices, and stay in sync with notifications, reminders and dismiss/snooze actions.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Shared to-dos",
                items: &[
                    "Every to-do and to-do group now has a Share button. Invite another Sol account with View only, Can edit, or Can edit & delete; accepted items appear under Shared with you and in the sidebar with the owner's badge.",
                    "Recipients can tick, edit, add to shared groups and delete when allowed, while reminders fire on recipient devices with Complete and Snooze 10 min actions.",
                ],
            },
            ReleaseSection {
                heading: "Shared alarms",
                items: &[
                    "Share individual alarms or whole alarm groups with no permission levels. Shared alarms appear under Shared with you, ring on every accepted device with a Shared by badge and the normal alarm overlay/notification, and any recipient can snooze or dismiss them.",
                    "Anyone with access can edit, toggle, delete or add alarms to a shared alarm group; dismiss and snooze updates sync back to the owner.",
                ],
            },
            ReleaseSection {
                heading: "Notifications & sync",
                items: &[
                    "Invitations, accepts, declines, revocations and items added to shared groups appear in the notification inbox with kind-aware titles.",
                    "Shared to-do and alarm changes sync back through the owner's canonical records with realtime workspace refresh hints, and shared to-do reminders notify each recipient.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.7.1",
        tag: "v0.7.1",
        date: "December 29, 2026",
        title: "Monthly-repeat alarms",
        summary: "Alarms can now repeat on a chosen day of every month — with a Last day shortcut, automatic last-day clamping for shorter months, a redesigned two-column alarm composer and live next-ring preview — and sync safely across devices.",
        authors: &["Fahad Bhuiyan"],
        sections: &[ReleaseSection {
            heading: "Monthly-repeat alarms",
            items: &[
                "Choose Monthly in the alarm editor and step to any day from 1 to 31, or press Last day; shorter months clamp to their final day (31st → Feb 28/29, Apr 30) and return to the chosen day next month.",
                "The redesigned two-column alarm composer adds a live Coming up preview, clearer Once / Weekly / Monthly modes and a date picker that updates the monthly day automatically. Monthly alarms work with reminders, snooze, calendar entries, search, the command palette and the ring overlay, while the original day syncs across devices and is validated by the backend.",
            ],
        }],
    },
    ReleaseNote {
        version: "0.7.0",
        tag: "v0.7.0",
        date: "December 28, 2026",
        title: "Command palette, Quick Capture & calendar polish",
        summary: "Sol now has a Ctrl/Cmd+K command palette, tray/shortcut Quick Capture with natural dates, calendar drag-and-drop with repeat scope, richer search and find, clipboard attachments and inline Undo toasts.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Command palette & Quick Capture",
                items: &[
                    "Press Ctrl/Cmd+K for a calm command palette that searches actions, pages, to-dos, events and alarms; arrow keys move, Enter opens and Esc closes.",
                    "Open Quick Capture with Ctrl/Cmd+Shift+Space or the tray menu's Quick capture… item to add a note, to-do or event in one line, with natural hints like tomorrow 3pm or Dec 31 previewed live before saving.",
                ],
            },
            ReleaseSection {
                heading: "Calendar drag-and-drop & repeat scope",
                items: &[
                    "Drag personal events between days in Month or Upcoming while keeping local times and all-day lengths; the target day highlights and moves are undoable.",
                    "Editing, moving or deleting a repeating occurrence now asks This occurrence or All events; per-occurrence exclusions sync across devices and are validated by the backend.",
                ],
            },
            ReleaseSection {
                heading: "Search, paste & undo",
                items: &[
                    "Sidebar search now finds matching pages, to-dos, events and alarms in grouped results, while Ctrl/Cmd+F adds in-page find with live counts and Preview/Edit highlights.",
                    "Paste images or files straight into a note's Edit body as attachments, and use the inline Undo button on delete, clear, event and repeat-occurrence toasts.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.6.9",
        tag: "v0.6.9",
        date: "December 28, 2026",
        title: "Rock-solid Windows CI",
        summary: "Windows CI updater tests no longer flake on fresh connections, keeping main checks and release pipelines reliably green.",
        authors: &["Fahad Bhuiyan"],
        sections: &[ReleaseSection {
            heading: "Windows CI reliability",
            items: &[
                "The updater mock server now switches accepted sockets back to blocking mode and waits for complete HTTP headers before routing, matching Windows socket inheritance behavior.",
                "Update-check test failures now include the underlying error message for faster diagnosis.",
            ],
        }],
    },
    ReleaseNote {
        version: "0.6.8",
        tag: "v0.6.8",
        date: "December 28, 2026",
        title: "Calm shared-page permissions",
        summary: "Shared-page edit and delete permissions now stay consistent during live collaboration, so the permission label, metadata and Delete button no longer pulse while collaborators poll the page.",
        authors: &["Fahad Bhuiyan"],
        sections: &[ReleaseSection {
            heading: "Stable live permissions",
            items: &[
                "Pushed collaborative page snapshots now preserve your own effective access; only the response to your own collab poll can change edit and delete permission, preventing temporary Can edit & delete flicker while someone else is editing.",
                "The header still reserves the Delete action slot so shared-page controls stay steady, with a regression test covering permission flicker from another viewer's poll.",
            ],
        }],
    },
    ReleaseNote {
        version: "0.6.7",
        tag: "v0.6.7",
        date: "December 28, 2026",
        title: "Steady shared-page header",
        summary: "Live permission changes on a shared page no longer slide the header controls — the optional Delete action now reserves its space so Live, Edit/Preview and page tools stay put.",
        authors: &["Fahad Bhuiyan"],
        sections: &[ReleaseSection {
            heading: "Stable shared-page toolbar",
            items: &[
                "The shared-page header reserves the Delete button's footprint, so gaining or losing Can edit & delete access no longer shifts the Live presence pill, Edit/Preview tabs or comments, export and history buttons.",
                "A regression test locks the Page history button position before and after a live delete-permission update.",
            ],
        }],
    },
    ReleaseNote {
        version: "0.6.6",
        tag: "v0.6.6",
        date: "December 28, 2026",
        title: "High-resolution Ocean avatars",
        summary: "Sol now accepts larger Ocean profile photos — up to 10 MiB — so high-resolution account avatars load in the sidebar and Account window instead of falling back to initials.",
        authors: &["Fahad Bhuiyan"],
        sections: &[ReleaseSection {
            heading: "Ocean profile photos",
            items: &[
                "Raised the avatar download limit from 2 MiB to 10 MiB so multi-megabyte Ocean CDN photos (for example 3054×3109 JPEGs around 2.6 MB) display correctly in the sidebar and Account window.",
                "Avatar downloads remain HTTPS-only, credential-free and size-capped, with a regression test covering multi-megabyte photos.",
            ],
        }],
    },
    ReleaseNote {
        version: "0.6.5",
        tag: "v0.6.5",
        date: "December 28, 2026",
        title: "Native calendar, realtime push & fresh icons",
        summary: "Sol now has a Month and Upcoming calendar for events, dated to-dos and alarms with ICS import/export, reminders and view-only sharing, plus instant WebSocket push with polling fallback and Keyline Icons duotone artwork.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Calendar — Month & Upcoming",
                items: &[
                    "A new Calendar section (Ctrl/Cmd+3) combines personal events, dated to-dos and enabled alarms in a Monday-first month grid and an Upcoming timeline grouped by day.",
                    "Create events with all-day ranges, guarded 24-hour start/end times, daily through yearly repeats, reminders, notes, location and five calm palette tints; date buttons open a month picker.",
                    "Import and export RFC 5545-style .ics files with all-day dates, repeats and reminders; click a dated to-do or alarm chip to jump straight to its editor.",
                    "Share events with other Sol accounts as view-only calendar entries; owner edits refresh shared copies, shared events appear under Shared with me, and revoking access removes them.",
                ],
            },
            ReleaseSection {
                heading: "Realtime WebSocket push",
                items: &[
                    "Signed-in Sol clients keep an authenticated WebSocket open for live notifications, shares, comments, sync hints and collaborative page updates, falling back automatically to HTTP polling whenever it disconnects.",
                    "Background reconnects with backoff, 15-second pings and polling catch-up keep edits reliable; the socket shares the existing HTTPS port at /api/ws with no separate hostname or port to configure.",
                ],
            },
            ReleaseSection {
                heading: "Keyline icons & calendar polish",
                items: &[
                    "All app icons now use the two-tone Keyline Icons duotone set rendered as crisp Rune vector layers across dark and light themes.",
                    "Event start/end time fields use the same live 24-hour guardrails as alarms and to-dos, with vertically centered text and clear inline validation.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.6.4",
        tag: "v0.6.4",
        date: "December 27, 2026",
        title: "Guarded time inputs & tactile alarm dials",
        summary: "Alarm and to-do time fields now guard typed input with live 24-hour shaping, and the alarm editor replaces steppers with a tactile Hour / Minute drum picker.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Time-input guardrails",
                items: &[
                    "Typed time fields keep only digits and a colon, insert the colon automatically (11564 → 11:56, 90000 → 9:00), cap at five characters, and enforce 24-hour hour/minute limits while you type.",
                    "Minutes require two digits; partial or invalid times mark the field and switch the schedule hint to \"Use 24-hour HH:MM, like 09:30.\" until fixed, clearing stale save errors on the next keystroke.",
                ],
            },
            ReleaseSection {
                heading: "Tactile alarm dials",
                items: &[
                    "The alarm editor replaces the old Hour / 5 min steppers with Rune Kit drum dials for Hour and Minute — scroll, drag, tap a neighbour row, or use arrow keys; the dials and guarded typed field stay mirrored.",
                    "Dial columns use Sol's accent indicator bands and fading neighbour values, expose accessible Hour/Minute spin-button roles, and the alarm time field widens so HH:MM plus the caret never clips.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.6.3",
        tag: "v0.6.3",
        date: "December 27, 2026",
        title: "Undo, reminders, comments, Markdown & auto-updates",
        summary: "Sol gains undo/redo, Trash and page history, scheduled to-dos, attachments with R2 sync, threaded comments and notifications, a mobile PWA companion, richer Markdown with highlighted code, and automatic updates.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Undo, Trash & history",
                items: &[
                    "Undo and redo with Ctrl/Cmd+Z and Ctrl+Cmd+Shift+Z (or Ctrl+Y) cover typing, page and list changes, and editable shared drafts.",
                    "Deleting a page moves it to Trash for 30 days, where it can be restored or deleted forever; Page history shows local and synced revisions with who made them and restores any version.",
                ],
            },
            ReleaseSection {
                heading: "To-dos that plan ahead",
                items: &[
                    "Set an optional due date and time, add a reminder (at due time, 10 minutes, 1 hour or 1 day before) with Complete and Snooze 10 min notifications, and repeat tasks daily, on weekdays, weekly, monthly or yearly.",
                    "The schedule dialog keeps calendar dates, time, reminders and repeat choices in one place; overdue, today and tomorrow show inline and repeating tasks spawn their next occurrence automatically.",
                ],
            },
            ReleaseSection {
                heading: "Attachments, import & export",
                items: &[
                    "Add images and files up to 2 MB with the paperclip or by dropping them on a page; images render inline in Preview and other files show as attachment cards. Synced attachments are stored in Cloudflare R2 and downloaded on demand for shared pages.",
                    "Import Markdown files or ZIP bundles with frontmatter and relative images, export a page as Markdown, zip or PDF, or export the whole workspace with assets.",
                ],
            },
            ReleaseSection {
                heading: "Comments, mentions & notifications",
                items: &[
                    "Threaded page comments appear in a side drawer with Open and Resolved filters, replies, quotes, edit/delete and owner resolve; @mentions suggest collaborators as you type.",
                    "A notification inbox collects mentions, comments, invitations and access changes with unread counts, mark-all-read and optional desktop alerts while hidden; comment and notification cards use the same quiet name flags as live collaboration.",
                ],
            },
            ReleaseSection {
                heading: "Mobile companion at /app",
                items: &[
                    "Open /app on the sync backend from a phone to install the Sol PWA: read notes, tick to-dos, quick-capture new pages and to-dos, and check invitations even offline with queued sync.",
                ],
            },
            ReleaseSection {
                heading: "Richer Markdown & highlighted code",
                items: &[
                    "Preview now renders GFM tables with aligned columns, strikethrough, nested lists, Heading 4–6 and fenced code blocks with a language header, line numbers and one-click Copy.",
                    "Code blocks are syntax-highlighted in dark and light themes for Rust, Python, JavaScript/TypeScript, JSON, Shell, HTML/XML, CSS, SQL, YAML, TOML and common C-like languages.",
                ],
            },
            ReleaseSection {
                heading: "Automatic updates",
                items: &[
                    "Sol now downloads new releases automatically in the background and installs them when it quits or next starts, with a quiet \"Installs when Sol quits or restarts\" state and an optional Restart now button.",
                    "Turn Install updates automatically off in Settings → Updates to return to the manual Update and Restart & update flow; read-only system installs are left untouched.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.6.2",
        tag: "v0.6.2",
        date: "December 26, 2026",
        title: "Drag-and-drop rearranging & sharing permissions",
        summary: "Sidebar pages and groups can be dragged again to rearrange, and sharing now lets the owner choose View only, Can edit, or Can edit & delete per person (with delete off by default).",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Drag pages & groups",
                items: &[
                    "Drag any sidebar page onto another page to place it before or after; drop a page on a group header to move it into that group, and collapsed groups expand automatically.",
                    "Drag group rows onto each other to reorder groups; the source row dims, a preview follows the pointer, and the drop target shows an accent highlight and insertion line.",
                    "Double-click still opens inline up/down/done controls with arrow-key support, and search results stay flat without dragging.",
                ],
            },
            ReleaseSection {
                heading: "Sharing permissions",
                items: &[
                    "Each invitation now has a permission: View only, Can edit, or Can edit & delete. Can edit is the default, so delete stays off until you explicitly allow it.",
                    "Click a person's permission pill in the Share dialog to change it at any time between View only, Can edit and Can edit & delete; invitations show the chosen permission before accepting.",
                    "View only pages open read-only without Edit mode or the body editor; Can edit allows live collaboration without Delete; Can edit & delete adds Delete and lets that person remove the page. The server enforces every permission.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.6.1",
        tag: "v0.6.1",
        date: "December 26, 2026",
        title: "Production sync built in",
        summary: "Official Sol builds now connect to the production Sol backend automatically, so Ocean sign-in and sync work out of the box with no setup or environment variables.",
        authors: &["Fahad Bhuiyan"],
        sections: &[ReleaseSection {
            heading: "Built-in backend",
            items: &[
                "Windows and Linux release builds now target https://sol-backend.kprsoftware.com by default — end users do not need to set environment variables or run any commands.",
                "SOL_BACKEND_URL remains an optional runtime override for testing another deployment, while local development builds keep http://127.0.0.1:8000 as their default.",
                "Includes everything from v0.6.0: Ocean accounts and local-first sync, internal invitations, live sharing and collaboration, the compact formatting toolbar and double-click sidebar rearranging.",
            ],
        }],
    },
    ReleaseNote {
        version: "0.6.0",
        tag: "v0.6.0",
        date: "December 26, 2026",
        title: "Ocean accounts, sync, sharing & invitations",
        summary: "Sol now signs in with Ocean to sync across devices, invite other Sol accounts to pages and groups, and collaborate live — plus a compact formatting toolbar and double-click sidebar rearranging.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Ocean accounts & local-first sync",
                items: &[
                    "Sign in with Ocean from the Account window to sync pages, to-dos, alarms, groups and settings across devices every 30 seconds, with Sync now, profile photo, device sessions and sign out.",
                    "Sol stays local-first: everything saves to store.json immediately and works offline; sign-in uses a browser callback and keeps the Ocean client secret on the backend.",
                    "First sync merges cloud data safely before uploading, preserves edits made during a request, refreshes sessions transparently and explains failures in plain language.",
                ],
            },
            ReleaseSection {
                heading: "Sharing pages, groups & live collaboration",
                items: &[
                    "Share any page from its toolbar or a whole group from the sidebar; search other Sol accounts by name or email and send an invitation. Only internal Sol accounts can be invited, and unknown emails are rejected.",
                    "Invitations appear in the recipient's sidebar with Accept and Decline; access starts only after acceptance. Senders can cancel a pending invitation or revoke accepted access, and group access automatically covers every page in the group, including pages added later.",
                    "Open accepted shared pages for live presence and collaborative editing: a compact Live avatar cluster opens Who's here, inline flags and caret bars show where people are working, and edits flow within about a second with base-checked conflict handling. Only the owner can delete a shared page.",
                ],
            },
            ReleaseSection {
                heading: "Editor & sidebar polish",
                items: &[
                    "Edit mode now has a compact single-row formatting toolbar grouped by text styles, blocks and lists, including Heading 3, plus an on-demand Formatting shortcuts sheet.",
                    "Double-click any page or group row in the sidebar to reveal inline up/down/done controls; arrow keys also rearrange, and Escape or Done leaves the mode without cluttering normal rows.",
                    "Calm flat surfaces, quiet Invitations cards and plain-language errors keep sharing and collaboration easy for non-technical people.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.5.0",
        tag: "v0.5.0",
        date: "December 25, 2026",
        title: "Groups for to-dos & alarms, and motion polish",
        summary: "To-dos and alarms can now live in collapsible groups, and the UI gains spring entrances, a pulsing alarm glow, rolling countdown digits and animated theme switching.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Groups for to-dos & alarms",
                items: &[
                    "To-dos can be grouped: create groups from the To-dos toolbar, start new to-dos inside a group with New to-do in …, or move any to-do with its folder button. Groups collapse, rename, reorder and delete without deleting the to-dos.",
                    "Alarms can be grouped too: create alarm groups from the Alarms toolbar, pick a group right inside the alarm editor, or move existing alarms with the folder button.",
                    "The To-dos add row has a group pill so several to-dos can be added straight into the same group. Deleting a group keeps every to-do and alarm and moves it back to Ungrouped; group order and collapse state are saved, and older stores load with empty groups.",
                ],
            },
            ReleaseSection {
                heading: "Motion & visual polish",
                items: &[
                    "Dialogs, backdrops and toasts spring in with fade and scale, while section switches and Preview ↔ Edit crossfade softly with a small rise.",
                    "The ringing alarm pulses with a priority-coloured glow and a breathing priority dot; theme switching animates the palette colours.",
                    "The next-alarm countdown and the to-do progress percentage roll changed digits smoothly; primary buttons gain a subtle highlight, buttons scale on press, and the sidebar brand and update banner pick up soft accent gradients. Motion follows the system Reduce Motion setting.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.4.2",
        tag: "v0.4.2",
        date: "December 25, 2026",
        title: "Clickable links & scrollable editor",
        summary: "Preview links now open in your browser, Preview text can be selected and copied, and long notes scroll in Edit mode.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Preview: links, selection & copy",
                items: &[
                    "Bare https:// and http:// URLs plus Markdown [label](url) and mailto: links are now clickable and open in your browser or mail app.",
                    "Links use the accent colour with an underline, show the destination on hover, and offer Open Link and Copy Link on right-click.",
                    "Preview text is selectable: drag across paragraphs, double-click a word, or press Ctrl/Cmd+A to select the whole page; copy with Ctrl/Cmd+C, including list prefixes.",
                ],
            },
            ReleaseSection {
                heading: "Edit: long notes scroll",
                items: &[
                    "The Edit body grows with the note and the page scrolls with the mouse wheel instead of clipping long text inside a fixed-height box.",
                    "The page follows the caret while typing at the bottom of a long note.",
                ],
            },
            ReleaseSection {
                heading: "Windows code signing",
                items: &[
                    "The Windows release pipeline is wired for SignPath Foundation signing: Sol.exe and Inno Setup's engine/uninstaller are signed first, the installer embeds the signed engine, and the installer itself is signed in a second request.",
                    "Signing activates once the SignPath project is approved and the signing variables are configured in the repository.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.4.1",
        tag: "v0.4.1",
        date: "December 25, 2026",
        title: "Windows update fix & page reordering",
        summary: "Fixes the Windows update-check TLS error, and pages and groups can now be reordered with arrow buttons in the sidebar.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Page & group reordering",
                items: &[
                    "Pages can be reordered up or down inside their group (or Ungrouped) with the arrow buttons on each sidebar row; pinned pages stay above unpinned ones.",
                    "Groups can be moved up or down among the other groups using the arrow buttons on the group row.",
                    "Manual order is saved with your data and stays put when a page is edited; search results stay flat without reorder controls.",
                ],
            },
            ReleaseSection {
                heading: "Fixes",
                items: &[
                    "Windows builds now explicitly attach the native Schannel TLS connector to update checks and downloads, so Check for updates reaches GitHub again instead of failing with “no TLS backend is configured”.",
                    "If you are on v0.3.1 or v0.4.0 on Windows, install this version once from the installer; automatic updates work from here on.",
                ],
            },
            ReleaseSection {
                heading: "Everything from v0.4.0",
                items: &[
                    "Collapsible sidebar page groups: create, rename, delete (pages are kept), move pages between groups or Ungrouped, start new pages inside a group and search across every group.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.4.0",
        tag: "v0.4.0",
        date: "December 25, 2026",
        title: "Page groups",
        summary: "Organize pages into collapsible groups — create, rename, move pages between them, and delete groups without losing pages.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Page groups",
                items: &[
                    "New group button next to Pages creates a named group in the sidebar; the folder button on a page moves it between groups or back to Ungrouped.",
                    "Groups show a page count and expand/collapse state (saved with your data), and start new pages right inside a group.",
                    "Rename or delete a group from its row — deleting a group keeps every page and moves its pages back to Ungrouped.",
                    "Search finds matching pages across every group, even collapsed ones, and the page breadcrumb shows the current group.",
                ],
            },
            ReleaseSection {
                heading: "Everything from v0.3.1",
                items: &[
                    "Actionable system notifications with Snooze 5 min and Dismiss buttons, plus tray alarm actions.",
                    "SOL logo embedded in Sol.exe and every window, with a clean custom Windows title bar.",
                    "Windows installer with Start Menu search, optional desktop shortcut and uninstaller; fresh installs start with one Welcome page.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.3.1",
        tag: "v0.3.1",
        date: "December 25, 2026",
        title: "SOL icon, clean title bar & alarm notifications",
        summary: "Sol shows its real SOL logo and a clean Windows title bar, and alarms now pop up actionable system notifications with Snooze and Dismiss.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Actionable alarm notifications",
                items: &[
                    "Alarm rings now pop up a system notification with buttons — Snooze 5 min and Dismiss — on Windows and Linux (where the notification server supports actions).",
                    "Clicking the notification body brings Sol forward; snoozing or dismissing from the notification stops the sound and clears the alert.",
                    "The tray menu also shows Snooze 5 min and Dismiss alarm at the top while an alarm is ringing.",
                    "The notification is removed automatically when you snooze or dismiss from the app window too.",
                ],
            },
            ReleaseSection {
                heading: "Branding & window",
                items: &[
                    "Sol.exe now embeds the SOL logo, so Windows shows it in Explorer, the taskbar, Alt+Tab and the Start Menu shortcut.",
                    "Every window also sets the SOL logo as its live window icon on Windows and Linux.",
                    "Windows uses a clean Rune-drawn title bar with native minimize, maximize and close buttons — no generic window icon or duplicate “Sol” label in the top-left corner.",
                ],
            },
            ReleaseSection {
                heading: "Everything from v0.3.0",
                items: &[
                    "Windows installer with a Start Menu shortcut searchable in Windows Search, optional desktop shortcut and uninstaller.",
                    "Fresh installs start with one Welcome page — no demo notes, to-dos or alarms — and the sidebar tagline reads “Project of Lab's rat division”.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.3.0",
        tag: "v0.3.0",
        date: "December 25, 2026",
        title: "Windows installer & a cleaner start",
        summary: "A proper Windows installer with Start Menu search, no more console window, and fresh installs that start with just a Welcome page.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Windows installer",
                items: &[
                    "Download Sol-0.3.0-Windows-x64-Setup.exe for a proper install: Start Menu shortcut searchable in Windows Search, optional desktop shortcut and an uninstaller.",
                    "Release builds on Windows are GUI apps now — no terminal window opens behind Sol.",
                    "The portable Sol-0.3.0-Windows-x64.exe and zip are still available in the release.",
                ],
            },
            ReleaseSection {
                heading: "Cleaner fresh installs",
                items: &[
                    "New installations start with a single Welcome page — no demo notes, pre-filled to-dos or sample alarms.",
                    "Existing notes, to-dos and alarms are kept when you update; only brand-new data folders get the clean start.",
                ],
            },
            ReleaseSection {
                heading: "Branding",
                items: &["The sidebar tagline now reads “Project of Lab's rat division”."],
            },
        ],
    },
    ReleaseNote {
        version: "0.2.0",
        tag: "v0.2.0",
        date: "December 25, 2026",
        title: "Background alarms & What's New",
        summary: "Alarms now keep ringing after the window is closed, and a new What's New tab shows release notes and who made Sol.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Background alarms & system tray",
                items: &[
                    "Closing the window hides Sol in the system tray instead of quitting — alarms keep ringing while the window is hidden.",
                    "Tray menu with Open Sol, Mute alarm sounds and Quit Sol; launching Sol again reopens the hidden window.",
                    "An alarm ring brings the window back to the front and sends a desktop notification.",
                    "Sol runs as a single instance, so a second launch reopens the running app instead of starting a duplicate.",
                ],
            },
            ReleaseSection {
                heading: "What's New tab",
                items: &[
                    "New What's New tab in the sidebar (or Ctrl+4) with release notes and highlights for every release.",
                    "Author card credits Fahad Bhuiyan (@eXeis-ixt) as author & maintainer, with a byline on each release.",
                    "A notice points to the Update buttons whenever a newer release is available.",
                ],
            },
            ReleaseSection {
                heading: "Fixes & polish",
                items: &[
                    "The Release workflow now checks out the repository before publishing a GitHub Release, so tags publish all four downloads reliably.",
                    "The in-app updater checks AntlersLabs/sol releases and installs verified downloads in place.",
                ],
            },
            ReleaseSection {
                heading: "Also included from v0.1.0",
                items: &[
                    "Formatted notes that open in Preview by default, with an Edit tab, formatting bar and keyboard shortcuts.",
                    "Prioritised to-dos with Priority or Manual sorting and Active / Completed tabs.",
                    "Four distinct alarm priority sounds, calendar date picker, live countdown and snooze.",
                ],
            },
        ],
    },
    ReleaseNote {
        version: "0.1.0",
        tag: "v0.1.0",
        date: "December 25, 2026",
        title: "First release",
        summary: "A calm Notion-like home for notes, to-dos and alarms — with in-app updates.",
        authors: &["Fahad Bhuiyan"],
        sections: &[
            ReleaseSection {
                heading: "Notes & editing",
                items: &[
                    "Formatted Preview opens by default — raw Markdown stays out of the way.",
                    "Edit mode has a formatting bar with visible kbd shortcut chips for bold, italic, code, headings, lists, checklists and quotes.",
                    "Formatting shortcuts work on selections and toggle off; italic and nested bold-italic render in Preview.",
                    "Pages autosave, can be pinned, and are searchable across titles and content.",
                ],
            },
            ReleaseSection {
                heading: "To-dos",
                items: &[
                    "Four priorities — Low, Medium, High and Critical — with Priority or Manual sorting.",
                    "Active and Completed tabs: completing a to-do fades it out of Active; progress meter and Clear completed.",
                ],
            },
            ReleaseSection {
                heading: "Alarms",
                items: &[
                    "Four priority sounds, Snooze 5 min, Dismiss, and priority-ordered ringing.",
                    "Calendar date picker for one-shot alarms; repeating alarms start on a chosen date.",
                    "A live countdown that ticks every second during the final hour.",
                    "Open Sol at startup on Windows and Linux.",
                ],
            },
            ReleaseSection {
                heading: "Updates",
                items: &[
                    "The in-app Update button checks GitHub Releases, verifies the download and installs in place with a restart.",
                ],
            },
        ],
    },
];

/// The running version's release notes (the newest entry).
pub fn current() -> &'static ReleaseNote {
    &RELEASES[0]
}

/// Initials for the round avatar: first letter of the first and last word of a name.
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    match (words.first(), words.last()) {
        (Some(first), Some(last)) => {
            let a = first.chars().next().unwrap_or('?');
            let b = last.chars().next().unwrap_or('?');
            if words.len() == 1 {
                a.to_uppercase().collect()
            } else {
                format!("{}{}", a.to_uppercase(), b.to_uppercase())
            }
        }
        _ => "?".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_release_note_matches_the_crate_version_and_has_content() {
        let latest = current();
        assert_eq!(latest.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(latest.tag, format!("v{}", env!("CARGO_PKG_VERSION")));
        assert!(!latest.title.is_empty() && !latest.summary.is_empty() && !latest.date.is_empty());
        assert!(!latest.sections.is_empty());
        for section in latest.sections {
            assert!(!section.heading.is_empty());
            assert!(
                !section.items.is_empty(),
                "{} has no items",
                section.heading
            );
            assert!(section.items.iter().all(|item| !item.trim().is_empty()));
        }
        // Newest first.
        assert!(
            RELEASES
                .windows(2)
                .all(|pair| pair[0].version > pair[1].version)
        );
    }

    #[test]
    fn authors_are_credited_and_primary_author_is_fahad() {
        let primary = &AUTHORS[0];
        assert_eq!(primary.name, "Fahad Bhuiyan");
        assert_eq!(primary.handle, "eXeis-ixt");
        assert_eq!(primary.role, "Author & maintainer");
        assert!(RELEASES.iter().all(|release| {
            !release.authors.is_empty()
                && release
                    .authors
                    .iter()
                    .all(|name| AUTHORS.iter().any(|a| a.name == *name))
        }));
        assert!(current().authors.contains(&primary.name));
    }

    #[test]
    fn author_initials_use_first_and_last_names() {
        assert_eq!(initials("Fahad Bhuiyan"), "FB");
        assert_eq!(initials("Fahad"), "F");
        assert_eq!(initials("Mary Jane Watson"), "MW");
        assert_eq!(initials("   "), "?");
    }
}
