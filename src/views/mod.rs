//! Window shell: sidebar, active page, global overlays and the toast.

pub mod account;
pub mod alarms;
pub mod calendar;
pub mod capture;
pub mod comments;
pub mod groups;
pub mod history;
pub mod notes;
pub mod palette;
pub mod releases;
pub mod sharing;
pub mod todos;

use rune::tok::motion;
use rune::{
    Color, Cursor, Curve, DragPayload, Easing, El, ScrollSpec, SurfaceFit, Transition, Tx, col, el,
    row, text, text_input,
};

use crate::app::{Section, SidebarDrag, State, SyncPhase, UpdatePhase};
use crate::icons::{Icon, icon};
use crate::model::{ThemePref, format_updated};
use crate::theme::*;
use crate::widgets::*;

/// The whole window: sidebar + active page + overlays, inside one full-size root.
pub fn view(s: &State, cx: &mut rune::Cx<State>) -> El {
    let system_dark = cx.system_dark();
    let dark = s.dark(system_dark);
    let p = palette(dark);

    let page = match s.section {
        Section::Notes => notes::view(s, &p),
        Section::Todos => todos::view(s, &p),
        Section::Calendar => calendar::view(s, &p),
        Section::Alarms => alarms::view(s, &p),
        Section::Releases => releases::view(s, &p),
    };
    let page = col()
        .key(match s.section {
            Section::Notes => "section-notes",
            Section::Todos => "section-todos",
            Section::Calendar => "section-calendar",
            Section::Alarms => "section-alarms",
            Section::Releases => "section-releases",
        })
        .w_full()
        .h_full()
        .min_h(0.0)
        .transition(Transition::asymmetric(
            Transition::opacity().combined(Transition::offset(0.0, 8.0)),
            Transition::none(),
        ))
        .transition_motion(
            Curve::tween(0.2, Easing::EASE_OUT),
            Curve::tween(0.1, Easing::EASE_IN),
        )
        .child(page)
        .on_drop_files(|s: &mut State, paths, _tx| {
            if s.section == Section::Notes && !s.trash_open {
                s.attach_paths(paths);
            }
        })
        .on_drop_file_handles(|s: &mut State, handles, _tx| {
            if s.section == Section::Notes && !s.trash_open {
                s.attach_handles(handles);
            }
        });
    #[cfg(not(target_os = "windows"))]
    let shell = row().key("shell").w_full().h_full().min_h(0.0);
    #[cfg(target_os = "windows")]
    let shell = row().key("shell").w_full().min_h(0.0);
    let shell = shell
        .child(sidebar(s, &p, system_dark))
        .child(vertical_divider(&p))
        .child(
            el().key("main")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .h_full()
                .child(page),
        );
    let mut root = el().key("root").w_full().h_full().fill(p.canvas);
    #[cfg(target_os = "windows")]
    {
        // Rune draws the caption buttons over this band; keep their symbols readable on our theme.
        cx.caption_color(p.text);
        root = root.child(
            col()
                .w_full()
                .h_full()
                .min_h(0.0)
                .child(window_titlebar(&p))
                .child(shell.grow(1.0).min_h(0.0)),
        );
    }
    #[cfg(not(target_os = "windows"))]
    {
        root = root.child(shell);
    }

    if let Some((message, _)) = &s.toast {
        let mut toast = row()
            .key("toast")
            .role("status")
            .pin(None, None, Some(24.0), Some(24.0))
            .px(14.0)
            .py(9.0)
            .gap(8.0)
            .center_y()
            .radius(9.0)
            .fill(p.panel)
            .border(1.0, p.border_strong)
            .shadow(6.0, 18.0, p.shadow)
            .transition(
                Transition::offset(0.0, 14.0)
                    .combined(Transition::scale(0.96))
                    .combined(Transition::opacity()),
            )
            .transition_motion(
                Curve::tween(0.22, Easing::EASE_OUT),
                Curve::tween(0.14, Easing::EASE_IN),
            )
            .enter_in_instant()
            .child(el().size(6.0, 6.0).radius(3.0).fill(p.accent))
            .child(text(message.clone()).font(LABEL).color(p.text));
        if s.toast_undo {
            toast = toast.child(
                ghost_button("toast-undo", "Undo", None, p.accent, &p)
                    .h(26.0)
                    .px(8.0)
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.undo_action();
                        tx.instant();
                    }),
            );
        }
        root = root.child(toast);
    }

    if s.shared.people_open && s.active_collab_session().is_some() {
        root = root.child(sharing::people_backdrop(&p));
        root = root.child(sharing::people_overlay(s, &p));
    }
    if s.format_shortcuts_open
        && s.section == Section::Notes
        && !s.note_preview
        && (s.selected_note.is_some() || s.selected_shared.is_some())
    {
        root = root.child(notes::format_shortcuts_backdrop(&p));
        root = root.child(notes::format_shortcuts_overlay(s, &p));
    }
    if s.history_open && s.section == Section::Notes && !s.trash_open {
        root = root.child(history::backdrop(&p));
        root = root.child(history::overlay(s, &p));
    }
    if s.note_menu_open && s.section == Section::Notes && !s.trash_open {
        root = root.child(notes::note_menu_backdrop(&p));
        root = root.child(notes::note_menu_overlay(s, &p));
    }
    if s.social.comments_open {
        root = root.child(comments::comments_backdrop(&p));
        root = root.child(comments::comments_overlay(s, &p));
    }
    if s.social.notifications_open {
        root = root.child(comments::notifications_backdrop(&p));
        root = root.child(comments::notifications_overlay(s, &p));
    }

    if s.settings_open {
        root = root.child(settings_overlay(s, &p));
    }
    if s.account_open {
        root = root.child(account::overlay(s, &p));
    }
    if s.calendar.editor.is_some() {
        root = root.child(calendar::editor_overlay(s, &p));
        if s.calendar.date_picker.is_some() {
            root = root.child(calendar::date_picker_overlay(s, &p));
        }
    }
    if s.calendar.scope_prompt.is_some() {
        root = root.child(calendar::scope_prompt_overlay(s, &p));
    }
    if s.calendar.day_date.is_some() {
        root = root.child(calendar::day_overlay(s, &p));
    }
    if s.calendar.shared_view.is_some() {
        root = root.child(calendar::shared_view_overlay(s, &p));
    }
    if s.shared.dialog.is_some() {
        root = root.child(sharing::dialog_overlay(s, &p));
    }
    if s.alarm_editor.is_some() {
        root = root.child(alarms::editor_overlay(s, &p));
        if s.alarm_editor.as_ref().is_some_and(|ed| ed.calendar_open) {
            root = root.child(alarms::calendar_overlay(s, &p));
        }
    }
    if s.group_picker.is_some() {
        root = root.child(groups::picker_overlay(s, &p));
    }
    if s.group_editor.is_some() {
        root = root.child(groups::editor_overlay(s, &p));
    }
    if s.trash_confirm.is_some() {
        root = root.child(notes::trash_confirm_overlay(s, &p));
    }
    if s.todo_schedule.is_some() {
        root = root.child(todos::todo_schedule_overlay(s, &p));
    }
    // Global quick surfaces stay above page-level dialogs so tray capture always works.
    if s.command_palette.is_some() {
        root = root.child(palette::overlay(s, &p));
    }
    if s.quick_capture.is_some() {
        root = root.child(capture::overlay(s, &p));
    }
    if let Some(ring) = &s.ring {
        root = root.child(alarms::ring_overlay(s, ring, &p));
    }
    root
}

/// Slim draggable title-bar band used on Windows with Rune's custom frame: the sidebar colour
/// continues behind it, the rest is canvas, and Rune's minimize/maximize/close buttons sit at the
/// right. Nothing is printed at the left, so there is no duplicate app name or generic icon.
#[cfg(target_os = "windows")]
fn window_titlebar(p: &Palette) -> El {
    row()
        .key("window-titlebar")
        .w_full()
        .h(crate::theme::WINDOWS_TITLEBAR_H)
        .min_h(crate::theme::WINDOWS_TITLEBAR_H)
        .window_drag()
        .child(el().w(SIDEBAR_W).h_full().fill(p.sidebar))
        .child(el().grow(1.0).h_full().fill(p.canvas))
}

fn sidebar(s: &State, p: &Palette, system_dark: bool) -> El {
    let notes_count = s.active_note_count();
    let active_todos = s.store.active_todo_count()
        + s.shared
            .workspace
            .with_me
            .todos
            .iter()
            .filter(|todo| !todo.done)
            .count();
    let enabled_alarms = s.store.alarms.iter().filter(|a| a.enabled).count()
        + s.shared
            .workspace
            .with_me
            .alarms
            .iter()
            .filter(|alarm| alarm.enabled)
            .count();
    let calendar_count = s.store.events.len() + s.shared.workspace.with_me.events.len();

    let mut nav = col().w_full().px(8.0).gap(2.0);
    for (section, count) in [
        (Section::Notes, notes_count),
        (Section::Todos, active_todos),
        (Section::Calendar, calendar_count),
        (Section::Alarms, enabled_alarms),
        (Section::Releases, crate::releases::RELEASES.len()),
    ] {
        nav = nav.child(nav_item(s, section, count, p));
    }

    let mut sidebar = col()
        .key("sidebar")
        .w(SIDEBAR_W)
        .h_full()
        .min_h(0.0)
        .fill(p.sidebar)
        .child(brand(s, p))
        .child(nav)
        .child(divider_wrap(p))
        .child(pages_header(s, p))
        .child(search_box(s, p))
        .child(pages_list(s, p));
    // A visible Update button whenever a newer GitHub release is known (available, downloading
    // or downloaded and waiting for a restart).
    if let Some(banner) = update_banner(s, p) {
        sidebar = sidebar.child(banner);
    }
    sidebar.child(sidebar_footer(s, p, system_dark))
}

fn update_banner(s: &State, p: &Palette) -> Option<El> {
    let info = s.update.info.as_ref()?;
    let auto_ready = s.update.phase == UpdatePhase::Ready && s.store.settings.auto_update;
    let (title, subtitle) = match s.update.phase {
        UpdatePhase::Available => (
            format!("Update {} available", info.tag),
            "Ready to download and install.".to_string(),
        ),
        UpdatePhase::Downloading => (
            format!("Downloading {}…", info.tag),
            "Fetching in the background.".to_string(),
        ),
        UpdatePhase::Ready if auto_ready => (
            format!("Update {} ready", info.tag),
            "Installs when Sol quits or restarts.".to_string(),
        ),
        UpdatePhase::Ready => (
            format!("Update {} ready", info.tag),
            "Restart to finish updating.".to_string(),
        ),
        _ => return None,
    };
    let mut card = if auto_ready {
        // Automatic updates stay quiet: no call to action needed, just a calm ready state.
        col()
            .key("update-banner")
            .w_full()
            .px(11.0)
            .py(10.0)
            .gap(8.0)
            .radius(10.0)
            .fill(p.panel)
            .border(1.0, p.border)
    } else {
        col()
            .key("update-banner")
            .w_full()
            .px(11.0)
            .py(10.0)
            .gap(8.0)
            .radius(10.0)
            .fill(p.accent_soft)
            .border(1.0, p.accent.alpha(0.4))
            .radial_gradient(
                [0.0, 0.0],
                230.0,
                [
                    (0.0, p.accent.alpha(if p.dark { 0.24 } else { 0.16 })),
                    (1.0, Color::TRANSPARENT),
                ],
            )
    }
    .child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(icon(
                Icon::Download,
                16.0,
                if auto_ready {
                    p.text_secondary
                } else {
                    p.accent
                },
            ))
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .gap(2.0)
                    .child(text(title).font(LABEL).color(p.text).truncate())
                    .child(
                        text(subtitle)
                            .font(CAPTION)
                            .color(p.text_secondary)
                            .truncate(),
                    ),
            ),
    );
    card = match s.update.phase {
        UpdatePhase::Available => card.child(
            button(
                "update-install",
                format!("Update to {}", info.tag),
                None,
                true,
                p,
            )
            .h(30.0)
            .on_press(|s: &mut State| s.start_update_download()),
        ),
        UpdatePhase::Downloading => card.child(
            row()
                .w_full()
                .center()
                .h(24.0)
                .child(text("Downloading…").font(CAPTION).color(p.accent)),
        ),
        UpdatePhase::Ready if auto_ready => card.child(
            button("update-restart-banner", "Restart now", None, false, p)
                .h(30.0)
                .on_press(|s: &mut State| s.apply_update_and_restart()),
        ),
        UpdatePhase::Ready => card.child(
            button("update-restart-banner", "Restart & update", None, true, p)
                .h(30.0)
                .on_press(|s: &mut State| s.apply_update_and_restart()),
        ),
        _ => card,
    };
    Some(row().w_full().px(8.0).pb(8.0).child(card))
}

fn updates_block(s: &State, p: &Palette) -> El {
    let phase = s.update.phase;
    let auto_on = s.store.settings.auto_update;
    let tag = s
        .update
        .info
        .as_ref()
        .map(|i| i.tag.as_str())
        .unwrap_or("new");
    let (status, color) = match phase {
        UpdatePhase::Idle => ("Not checked yet.".to_string(), p.text_secondary),
        UpdatePhase::Checking => (
            "Checking GitHub for a newer release…".to_string(),
            p.text_secondary,
        ),
        UpdatePhase::UpToDate => ("You're on the latest version.".to_string(), p.success),
        UpdatePhase::Available => (format!("Sol {tag} is available."), p.accent),
        UpdatePhase::Downloading => (format!("Downloading Sol {tag}…"), p.accent),
        UpdatePhase::Ready if auto_on => (
            format!("Sol {tag} is ready — installs when Sol quits or restarts."),
            p.accent,
        ),
        UpdatePhase::Ready => (
            format!("Sol {tag} is downloaded — restart to finish updating."),
            p.accent,
        ),
        UpdatePhase::Failed => (
            format!(
                "Update failed: {}",
                s.update.error.as_deref().unwrap_or("unknown error")
            ),
            p.danger,
        ),
    };
    let action = match phase {
        UpdatePhase::Checking | UpdatePhase::Downloading => None,
        UpdatePhase::Available => Some(
            button(
                "update-install-settings",
                "Update now",
                Some(Icon::Download),
                true,
                p,
            )
            .on_press(|s: &mut State| s.start_update_download()),
        ),
        UpdatePhase::Ready if auto_on => Some(
            button("update-restart-settings", "Restart now", None, false, p)
                .on_press(|s: &mut State| s.apply_update_and_restart()),
        ),
        UpdatePhase::Ready => Some(
            button("update-restart-settings", "Restart & update", None, true, p)
                .on_press(|s: &mut State| s.apply_update_and_restart()),
        ),
        _ => Some(
            button("update-check", "Check for updates", None, false, p)
                .on_press(|s: &mut State| s.start_update_check()),
        ),
    };
    let mut block = col()
        .w_full()
        .gap(8.0)
        .child(section_label("Updates", p))
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .gap(2.0)
                        .grow(1.0)
                        .shrink()
                        .child(
                            text(format!("Sol v{}", crate::updater::CURRENT_VERSION))
                                .font(BODY_STRONG)
                                .color(p.text),
                        )
                        .child(
                            text(status)
                                .key("update-status")
                                .font(CAPTION)
                                .color(color)
                                .wrap(),
                        ),
                )
                .child(action.unwrap_or_else(el)),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .gap(2.0)
                        .grow(1.0)
                        .shrink()
                        .child(
                            text("Install updates automatically")
                                .font(BODY_STRONG)
                                .color(p.text),
                        )
                        .child(
                            text(
                                "Download new releases quietly and install them when Sol quits or restarts.",
                            )
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .wrap(),
                        ),
                )
                .child(
                    toggle_switch(
                        "auto-update-switch",
                        "Install updates automatically",
                        auto_on,
                        p,
                    )
                    .on_press(|s: &mut State| s.toggle_auto_update()),
                ),
        );
    if phase == UpdatePhase::Failed {
        block = block.child(
            text("Check your connection or try again later. Manual installs from GitHub Releases always work too.")
                .font(CAPTION)
                .color(p.text_tertiary)
                .wrap(),
        );
    }
    block
}

fn brand(s: &State, p: &Palette) -> El {
    // The embedded SOL logo (rendered from assets/SOL logo.svg) is the brand mark; a vector sun is
    // the fallback before setup runs or in bare unit tests.
    let mark = match s.logo.as_ref().filter(|img| img.size().is_some()) {
        Some(logo) => el()
            .key("brand-logo")
            .size(34.0, 34.0)
            .pixels_fit(logo.pixels(), SurfaceFit::Fit),
        None => el()
            .size(34.0, 34.0)
            .radius(10.0)
            .fill(p.brand)
            .center()
            .shadow(2.0, 8.0, p.brand.alpha(0.25))
            .child(icon(Icon::Sun, 19.0, p.on_brand)),
    };
    row()
        .px(16.0)
        .pt(16.0)
        .pb(12.0)
        .gap(10.0)
        .center_y()
        .radial_gradient(
            [0.0, 0.0],
            210.0,
            [
                (0.0, p.accent.alpha(if p.dark { 0.13 } else { 0.08 })),
                (1.0, Color::TRANSPARENT),
            ],
        )
        .child(mark)
        .child(
            col()
                .gap(1.0)
                .child(text("Sol").font(WORKSPACE).color(p.text))
                .child(
                    text("Project of Lab's rat division")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                ),
        )
}

fn nav_item(s: &State, section: Section, count: usize, p: &Palette) -> El {
    let active = s.section == section;
    let (key, kind) = match section {
        Section::Notes => ("nav-notes", Icon::Note),
        Section::Todos => ("nav-todos", Icon::Checklist),
        Section::Calendar => ("nav-calendar", Icon::Calendar),
        Section::Alarms => ("nav-alarms", Icon::Bell),
        Section::Releases => ("nav-releases", Icon::Sparkles),
    };
    row()
        .key(key)
        .role("button")
        .label(format!("{} ({count})", section.label()))
        .focus_selected(active)
        .a11y_selected(active)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(7.0)
        .fill(if active {
            p.selected
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if active { p.selected } else { p.subtle })
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .on_press(move |s: &mut State| s.set_section(section))
        .child(icon(
            kind,
            17.0,
            if active { p.text } else { p.text_secondary },
        ))
        .child(
            text(section.label())
                .font(if active { SIDEBAR_SELECTED } else { SIDEBAR })
                .color(if active { p.text } else { p.text_secondary }),
        )
        .child(el().grow(1.0))
        .child(text(count.to_string()).font(CAPTION).color(p.text_tertiary))
}

fn divider_wrap(p: &Palette) -> El {
    row().w_full().px(14.0).py(8.0).child(divider(p))
}

fn pages_header(s: &State, p: &Palette) -> El {
    let searching = !s.note_search.text.trim().is_empty();
    row()
        .w_full()
        .px(16.0)
        .pb(6.0)
        .center_y()
        .justify_between()
        .child(section_label(if searching { "Search" } else { "Pages" }, p))
        .child(
            row()
                .gap(2.0)
                .center_y()
                .child(
                    icon_button(
                        "new-group",
                        "New group",
                        Icon::FolderPlus,
                        26.0,
                        15.0,
                        p.text_secondary,
                        p,
                    )
                    .help("New group — group pages together")
                    .on_press(|s: &mut State, tx: &mut Tx| s.open_new_group(None, tx)),
                )
                .child(
                    icon_button(
                        "new-note",
                        "New page",
                        Icon::Plus,
                        26.0,
                        15.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| s.new_note(tx)),
                ),
        )
}

fn search_box(s: &State, p: &Palette) -> El {
    row().w_full().px(8.0).pb(8.0).child(
        text_input(&s.note_search, BODY_MD)
            .key("note-search")
            .label("Search notes, to-dos, events and alarms")
            .placeholder("Search everything", p.text_tertiary)
            .color(p.text)
            .caret(p.accent, p.accent_soft)
            .single_line()
            .align_y(rune::Align::Center)
            .w_full()
            .h(30.0)
            .px(9.0)
            .radius(7.0)
            .fill(if p.dark {
                Color::WHITE.alpha(0.045)
            } else {
                Color::BLACK.alpha(0.04)
            })
            .border(1.0, p.border)
            .focus_border(p.accent)
            .on_edit(|s: &mut State| &mut s.note_search)
            .on_input_key(|s: &mut State, ev: &rune::KeyEvent, _tx: &mut Tx| {
                if ev.key == rune::Key::Escape && !s.note_search.text.is_empty() {
                    s.note_search.replace_text("");
                    true
                } else {
                    false
                }
            }),
    )
}

fn accepts_sidebar_drop(target: SidebarDrag, drag: SidebarDrag) -> bool {
    match (drag, target) {
        (SidebarDrag::Page(drag), SidebarDrag::Page(target)) => drag != target,
        (SidebarDrag::Page(_), SidebarDrag::Group(_)) => true,
        (SidebarDrag::Group(drag), SidebarDrag::Group(target)) => drag != target,
        _ => false,
    }
}

/// Makes a sidebar row an in-app drag source carrying its page/group id.
fn sidebar_drag_source(el: El, item: SidebarDrag) -> El {
    el.on_drag_payload(move |_: &State| Some(DragPayload::new(item)))
        .on_payload_drag_start(|s: &mut State, payload, _tx| {
            if let Some(drag) = payload.downcast_ref::<SidebarDrag>() {
                s.begin_sidebar_drag(*drag);
            }
        })
        .on_payload_drag_end(|s: &mut State, _outcome, _tx| s.finish_sidebar_drag())
}

/// Lets a sidebar row accept compatible page/group drags and report hover/drop placement.
fn sidebar_drop_target(el: El, target: SidebarDrag) -> El {
    el.accepts_payload(move |_: &State, payload| {
        payload
            .downcast_ref::<SidebarDrag>()
            .is_some_and(|drag| accepts_sidebar_drop(target, *drag))
    })
    .on_payload_hover(move |s: &mut State, hover, _tx| {
        let Some(drag) = hover.downcast_ref::<SidebarDrag>().copied() else {
            return;
        };
        if hover.over() {
            let after = matches!(
                (drag, target),
                (SidebarDrag::Page(_), SidebarDrag::Page(_))
                    | (SidebarDrag::Group(_), SidebarDrag::Group(_))
            ) && hover.point().is_some_and(|point| point.y > point.h * 0.5);
            s.hover_sidebar_drop(drag, target, after);
        } else if hover.left() {
            s.clear_sidebar_drop(target);
        }
    })
    .on_payload_drop(move |s: &mut State, payload, point, _tx| {
        let Some(drag) = payload.downcast_ref::<SidebarDrag>().copied() else {
            return;
        };
        let after = matches!(
            (drag, target),
            (SidebarDrag::Page(_), SidebarDrag::Page(_))
                | (SidebarDrag::Group(_), SidebarDrag::Group(_))
        ) && point.y > point.h * 0.5;
        s.drop_sidebar_item(drag, target, after);
    })
}

fn page_row(
    s: &State,
    note: &crate::model::Note,
    p: &Palette,
    grouped: bool,
    reorderable: bool,
) -> El {
    let id = note.id;
    let selected = s.section == Section::Notes && s.selected_note == Some(id);
    let arranging = reorderable && s.arrange_is_page(id);
    let dragging = reorderable && s.sidebar_dragging == Some(SidebarDrag::Page(id));
    let drop_here = if reorderable {
        s.sidebar_drop
            .filter(|drop| drop.target == SidebarDrag::Page(id))
    } else {
        None
    };
    let drop_before =
        drop_here.is_some_and(|drop| !drop.after && matches!(drop.drag, SidebarDrag::Page(_)));
    let drop_after =
        drop_here.is_some_and(|drop| drop.after && matches!(drop.drag, SidebarDrag::Page(_)));
    let title = if note.title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        note.title.clone()
    };
    let mut item = row()
        .key(format!("page-{id}"))
        .role("button")
        .label(title.clone())
        .help("Drag or double-click to rearrange")
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(30.0)
        .pl(if grouped { 24.0 } else { 9.0 })
        .pr(if arranging { 4.0 } else { 9.0 })
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if drop_here.is_some() || arranging {
            p.accent_soft
        } else if selected {
            p.selected
        } else if dragging {
            p.subtle
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if drop_here.is_some() || arranging {
            p.accent_soft
        } else if selected {
            p.selected
        } else {
            p.subtle
        })
        .press_fill(p.panel_press)
        .on_press(move |s: &mut State, tx: &mut Tx| s.select_note(id, tx))
        .child(icon(
            Icon::Note,
            14.5,
            if selected || arranging {
                p.text
            } else {
                p.text_tertiary
            },
        ))
        .child(
            text(title.clone())
                .font(if selected || arranging {
                    SIDEBAR_SELECTED
                } else {
                    SIDEBAR
                })
                .color(if selected || arranging {
                    p.text
                } else {
                    p.text_secondary
                })
                .grow(1.0)
                .truncate(),
        );
    if reorderable {
        item = item.on_double_press(move |s: &mut State| s.begin_page_arrange(id));
        if drop_before || drop_after {
            item = item.border_sides(
                [
                    if drop_before { 2.0 } else { 0.0 },
                    0.0,
                    if drop_after { 2.0 } else { 0.0 },
                    0.0,
                ],
                p.accent,
            );
        }
        item = sidebar_drop_target(
            sidebar_drag_source(item, SidebarDrag::Page(id)),
            SidebarDrag::Page(id),
        );
    }
    if arranging {
        let can_up = s.store.can_move_note(id, -1);
        let can_down = s.store.can_move_note(id, 1);
        let mut up = icon_button(
            format!("page-up-{id}"),
            format!("Move page {id} up"),
            Icon::ChevronUp,
            22.0,
            12.0,
            p.text_secondary,
            p,
        )
        .on_press(move |s: &mut State| s.move_note(id, -1));
        if !can_up {
            up = up.opacity(0.32);
        }
        let mut down = icon_button(
            format!("page-down-{id}"),
            format!("Move page {id} down"),
            Icon::ChevronDown,
            22.0,
            12.0,
            p.text_secondary,
            p,
        )
        .on_press(move |s: &mut State| s.move_note(id, 1));
        if !can_down {
            down = down.opacity(0.32);
        }
        let done = icon_button(
            format!("page-arrange-done-{id}"),
            format!("Done rearranging {title}"),
            Icon::Check,
            22.0,
            12.5,
            p.accent,
            p,
        )
        .on_press(|s: &mut State| s.end_arrange());
        item = item.child(up).child(down).child(done);
    } else {
        if s.note_is_shared(id) {
            item = item.child(icon(Icon::Share, 11.5, p.accent));
        }
        if note.pinned {
            item = item.child(icon(Icon::Pin, 12.0, p.text_tertiary));
        }
    }
    item
}

fn group_block(s: &State, group: &crate::model::PageGroup, p: &Palette) -> El {
    let id = group.id;
    let name = group.name.clone();
    let collapsed = group.collapsed;
    let notes = s.store.notes_in_group(Some(id));
    let arranging = s.arrange_is_group(id);
    let dragging = s.sidebar_dragging == Some(SidebarDrag::Group(id));
    let drop_here = s
        .sidebar_drop
        .filter(|drop| drop.target == SidebarDrag::Group(id));
    let group_drop = drop_here.filter(|drop| matches!(drop.drag, SidebarDrag::Group(_)));
    let drop_before = group_drop.is_some_and(|drop| !drop.after);
    let drop_after = group_drop.is_some_and(|drop| drop.after);
    let into_group = drop_here.is_some_and(|drop| matches!(drop.drag, SidebarDrag::Page(_)));
    let group_index = s.store.groups.iter().position(|g| g.id == id).unwrap_or(0);
    let group_count = s.store.groups.len();

    let mut header = row()
        .key(format!("group-row-{id}"))
        .role("group")
        .label(format!("Group {name}"))
        .help("Drag to move · double-click to rearrange")
        .on_double_press(move |s: &mut State| s.begin_group_arrange(id))
        .w_full()
        .h(30.0)
        .pl(3.0)
        .pr(if arranging { 4.0 } else { 3.0 })
        .gap(1.0)
        .center_y()
        .radius(6.0)
        .fill(if arranging || drop_here.is_some() {
            p.accent_soft
        } else if dragging {
            p.subtle
        } else {
            Color::TRANSPARENT
        })
        .child(
            icon_button(
                format!("group-toggle-{id}"),
                if collapsed {
                    format!("Expand group {name}")
                } else {
                    format!("Collapse group {name}")
                },
                if collapsed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                22.0,
                13.0,
                p.text_secondary,
                p,
            )
            .on_press(move |s: &mut State| s.toggle_group(id)),
        )
        .child(icon(Icon::Folder, 14.0, p.text_secondary))
        .child(
            text(name.clone())
                .key(format!("group-name-{id}"))
                .font(LABEL)
                .color(p.text)
                .grow(1.0)
                .truncate(),
        )
        .child(
            text(notes.len().to_string())
                .key(format!("group-count-{id}"))
                .font(CAPTION)
                .color(p.text_tertiary),
        );

    if arranging {
        let mut group_up = icon_button(
            format!("group-up-{id}"),
            format!("Move group {name} up"),
            Icon::ChevronUp,
            22.0,
            12.0,
            p.text_secondary,
            p,
        )
        .on_press(move |s: &mut State| s.move_group(id, -1));
        if group_index == 0 {
            group_up = group_up.opacity(0.32);
        }
        let mut group_down = icon_button(
            format!("group-down-{id}"),
            format!("Move group {name} down"),
            Icon::ChevronDown,
            22.0,
            12.0,
            p.text_secondary,
            p,
        )
        .on_press(move |s: &mut State| s.move_group(id, 1));
        if group_index + 1 >= group_count {
            group_down = group_down.opacity(0.32);
        }
        let done = icon_button(
            format!("group-arrange-done-{id}"),
            format!("Done rearranging {name}"),
            Icon::Check,
            22.0,
            12.5,
            p.accent,
            p,
        )
        .on_press(|s: &mut State| s.end_arrange());
        header = header.child(group_up).child(group_down).child(done);
    } else {
        header = header
            .child(
                icon_button(
                    format!("group-share-{id}"),
                    format!("Share group {name}"),
                    Icon::Share,
                    20.0,
                    11.0,
                    if s.group_is_shared(id) {
                        p.accent
                    } else {
                        p.text_tertiary
                    },
                    p,
                )
                .on_press(move |s: &mut State, tx: &mut Tx| s.open_share_for_group(id, tx)),
            )
            .child(
                icon_button(
                    format!("group-rename-{id}"),
                    format!("Rename group {name}"),
                    Icon::Edit,
                    20.0,
                    11.0,
                    p.text_tertiary,
                    p,
                )
                .on_press(move |s: &mut State, tx: &mut Tx| s.open_rename_group(id, tx)),
            )
            .child(
                icon_button(
                    format!("group-delete-{id}"),
                    format!("Delete group {name}"),
                    Icon::Trash,
                    20.0,
                    11.0,
                    p.text_tertiary,
                    p,
                )
                .on_press(move |s: &mut State| s.delete_group(id)),
            );
    }

    if drop_before || drop_after {
        header = header.border_sides(
            [
                if drop_before { 2.0 } else { 0.0 },
                0.0,
                if drop_after { 2.0 } else { 0.0 },
                0.0,
            ],
            p.accent,
        );
    } else if into_group {
        header = header.border(1.0, p.accent.alpha(0.65));
    }
    header = sidebar_drop_target(
        sidebar_drag_source(header, SidebarDrag::Group(id)),
        SidebarDrag::Group(id),
    );

    let mut block = col()
        .key(format!("group-{id}"))
        .w_full()
        .gap(1.0)
        .pt(4.0)
        .child(header);
    if !collapsed {
        for note in notes {
            block = block.child(page_row(s, note, p, true, true));
        }
        if s.store.notes_in_group(Some(id)).is_empty() {
            block = block.child(
                text("No pages in this group yet.")
                    .key(format!("group-empty-{id}"))
                    .font(CAPTION)
                    .color(p.text_tertiary)
                    .pl(34.0)
                    .py(5.0),
            );
        }
        block = block.child(
            row()
                .key(format!("group-new-page-{id}"))
                .role("button")
                .label(format!("New page in {name}"))
                .focusable(true)
                .focus_on_press()
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w_full()
                .h(26.0)
                .pl(34.0)
                .pr(9.0)
                .gap(6.0)
                .center_y()
                .radius(6.0)
                .hover_fill(p.subtle)
                .press_fill(p.panel_press)
                .on_press(move |s: &mut State, tx: &mut Tx| s.new_note_in_group(id, tx))
                .child(icon(Icon::Plus, 12.0, p.text_tertiary))
                .child(
                    text(format!("New page in {name}"))
                        .font(CAPTION)
                        .color(p.text_tertiary)
                        .truncate(),
                ),
        );
    }
    block
}

fn search_section_label(label: &str, key: &str, p: &Palette) -> El {
    row()
        .key(format!("search-section-{key}"))
        .w_full()
        .px(9.0)
        .pt(9.0)
        .pb(2.0)
        .child(
            text(label.to_uppercase())
                .font(SECTION)
                .color(p.text_tertiary),
        )
}

fn search_hit_row(hit: &crate::search::SearchHit, p: &Palette) -> El {
    use crate::search::SearchHitKind;
    let kind = hit.kind.clone();
    row()
        .key(hit.key.clone())
        .role("button")
        .label(format!("{}: {}", hit.kind_label, hit.title))
        .description(hit.description.clone())
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(30.0)
        .px(9.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .hover_fill(p.subtle)
        .press_fill(p.panel_press)
        .on_press(move |s: &mut State, tx: &mut Tx| match kind {
            SearchHitKind::Todo(id) => {
                let done = s.store.todo(id).is_some_and(|todo| todo.done);
                s.set_section(Section::Todos);
                s.todo_filter = if done {
                    crate::model::TodoFilter::Completed
                } else {
                    crate::model::TodoFilter::Active
                };
                s.begin_todo_edit(id, tx);
            }
            SearchHitKind::Event(id) => {
                s.set_section(Section::Calendar);
                if let Some(event) = s.store.event(id).cloned() {
                    let date = crate::model::local_date_of(event.start_ms);
                    s.calendar.year = chrono::Datelike::year(&date);
                    s.calendar.month = chrono::Datelike::month(&date);
                    s.calendar.selected_date = date;
                }
                s.open_edit_event(id, tx);
            }
            SearchHitKind::Alarm(id) => {
                s.set_section(Section::Alarms);
                s.open_edit_alarm(id);
            }
        })
        .child(icon(hit.icon, 14.0, p.text_tertiary))
        .child(
            text(hit.title.clone())
                .font(SIDEBAR)
                .color(p.text_secondary)
                .grow(1.0)
                .truncate(),
        )
        .child(
            text(hit.caption.clone())
                .font(CAPTION)
                .color(p.text_tertiary),
        )
}

fn pages_list(s: &State, p: &Palette) -> El {
    let searching = !s.note_search.text.trim().is_empty();
    let mut list = col().w_full().gap(1.0);
    if searching {
        // Search stays flat across all groups (including collapsed ones) and includes matching
        // to-dos, events and alarms so the sidebar search works across Sol.
        let notes = s.visible_notes();
        let hits = crate::search::search_hits(s);
        if notes.is_empty() && hits.is_empty() {
            list = list.child(
                col()
                    .px(10.0)
                    .py(14.0)
                    .gap(3.0)
                    .child(text("No matches").font(LABEL).color(p.text_secondary))
                    .child(
                        text("Try a page, to-do, event or alarm name.")
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .wrap(),
                    ),
            );
        } else {
            if !notes.is_empty() {
                if !hits.is_empty() {
                    list = list.child(search_section_label("Pages", "pages", p));
                }
                for note in notes {
                    list = list.child(page_row(s, note, p, false, false));
                }
            }
            let mut last_kind: Option<&'static str> = None;
            for hit in hits {
                if last_kind != Some(hit.kind_label) {
                    let (label, key) = match hit.kind_label {
                        "To-do" => ("To-dos", "todos"),
                        "Event" => ("Events", "events"),
                        _ => ("Alarms", "alarms"),
                    };
                    list = list.child(search_section_label(label, key, p));
                    last_kind = Some(hit.kind_label);
                }
                list = list.child(search_hit_row(&hit, p));
            }
        }
    } else {
        let ungrouped = s.store.notes_in_group(None);
        let has_groups = !s.store.groups.is_empty();
        if ungrouped.is_empty() && !has_groups {
            list = list.child(
                col().px(10.0).py(14.0).child(
                    text("No pages yet. Create your first one.")
                        .font(CAPTION)
                        .color(p.text_tertiary)
                        .wrap(),
                ),
            );
        }
        for note in ungrouped {
            list = list.child(page_row(s, note, p, false, true));
        }
        for group in &s.store.groups {
            list = list.child(group_block(s, group, p));
        }
        if s.store.trashed_count() > 0 || s.trash_open {
            list = list.child(trash_row(s, p));
        }
        if s.sync.data.signed_in() && sharing::has_shared_items(s) {
            list = list.child(sharing::shared_sidebar(s, p));
        }
    }
    col()
        .key("pages-list")
        .role("list")
        .label("Pages")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(8.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(list)
}

fn trash_row(s: &State, p: &Palette) -> El {
    let count = s.store.trashed_count();
    let selected = s.trash_open && s.section == Section::Notes;
    row()
        .key("trash-row")
        .role("button")
        .label(format!("Trash ({count})"))
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .w_full()
        .h(30.0)
        .px(9.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if selected {
            p.selected
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(if selected { p.selected } else { p.subtle })
        .press_fill(p.panel_press)
        .on_press(|s: &mut State| s.open_trash())
        .child(icon(
            Icon::Trash,
            14.0,
            if selected { p.text } else { p.text_tertiary },
        ))
        .child(
            text("Trash")
                .font(if selected { SIDEBAR_SELECTED } else { SIDEBAR })
                .color(if selected { p.text } else { p.text_secondary })
                .grow(1.0),
        )
        .child(text(count.to_string()).font(CAPTION).color(p.text_tertiary))
}

fn sidebar_footer(s: &State, p: &Palette, _system_dark: bool) -> El {
    let (status, status_color) = if s.storage.is_none() {
        ("Demo data · nothing is written to disk", p.text_tertiary)
    } else if let Some(_err) = &s.save_error {
        ("Couldn't save changes", p.danger)
    } else if s.dirty {
        ("Saving changes…", p.text_secondary)
    } else if s.saved_flash.is_some() {
        ("Saved", p.success)
    } else {
        ("All changes saved", p.text_tertiary)
    };

    let theme_pref = s.store.settings.theme;
    let theme_icon = if s.dark(true) { Icon::Moon } else { Icon::Sun };
    let theme_btn = row()
        .key("theme-toggle")
        .role("button")
        .label(format!("Theme: {}. Switch theme", theme_pref.label()))
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .grow(1.0)
        .h(30.0)
        .px(9.0)
        .gap(8.0)
        .center_y()
        .radius(7.0)
        .hover_fill(p.subtle)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State, tx: &mut Tx| s.cycle_theme_tx(tx))
        .child(icon(theme_icon, 15.0, p.text_secondary))
        .child(text(theme_pref.label()).font(LABEL).color(p.text_secondary));

    let settings_btn = icon_button(
        "open-settings",
        "Settings",
        Icon::Settings,
        30.0,
        16.0,
        p.text_secondary,
        p,
    )
    .on_press(|s: &mut State| s.open_settings());

    let unread = s.social.unread_count.max(0);
    let mut notifications_btn = row()
        .key("notifications-open")
        .role("button")
        .label(if unread > 0 {
            format!("Notifications ({unread} unread)")
        } else {
            "Notifications".to_string()
        })
        .help("Notifications")
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(if unread > 0 { 7.0 } else { 8.0 })
        .gap(4.0)
        .center_y()
        .radius(7.0)
        .fill(if s.social.notifications_open {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(p.subtle)
        .press_fill(p.panel_press)
        .on_press(|s: &mut State| s.toggle_notifications())
        .child(icon(
            Icon::Bell,
            15.0,
            if unread > 0 || s.social.notifications_open {
                p.accent
            } else {
                p.text_secondary
            },
        ));
    if unread > 0 {
        notifications_btn = notifications_btn.child(
            text(if unread > 99 {
                "99+".to_string()
            } else {
                unread.to_string()
            })
            .font(CAPTION)
            .color(p.accent),
        );
    }

    col()
        .w_full()
        .px(8.0)
        .pb(10.0)
        .gap(6.0)
        .child(account_row(s, p))
        .child(row().w_full().px(6.0).child(divider(p)))
        .child(
            row()
                .key("save-status")
                .w_full()
                .px(9.0)
                .gap(7.0)
                .center_y()
                .child(el().size(5.0, 5.0).radius(2.5).fill(status_color))
                .child(text(status).font(CAPTION).color(status_color)),
        )
        .child(
            row()
                .w_full()
                .gap(4.0)
                .center_y()
                .child(notifications_btn)
                .child(theme_btn)
                .child(settings_btn),
        )
}

fn setting_choice(key: &'static str, label: &'static str, selected: bool, p: &Palette) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focus_selected(selected)
        .a11y_selected(selected)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(32.0)
        .px(14.0)
        .center_y()
        .radius(8.0)
        .fill(if selected {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .border(
            1.0,
            if selected {
                p.accent.alpha(0.45)
            } else {
                p.border
            },
        )
        .hover_fill(if selected { p.accent_soft } else { p.subtle })
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .child(
            text(label)
                .font(BUTTON)
                .color(if selected { p.accent } else { p.text_secondary }),
        )
}

fn sync_status(s: &State, p: &Palette) -> (String, Color) {
    if let Some(phase) = s.sync.phase {
        let text = match phase {
            SyncPhase::StartingAuth => "Connecting…",
            SyncPhase::AwaitingBrowser => "Waiting for browser…",
            SyncPhase::Exchanging => "Signing in…",
            SyncPhase::Syncing => "Syncing…",
        };
        return (text.to_string(), p.accent);
    }
    if s.sync.error.is_some() {
        return ("Sync paused".to_string(), p.danger);
    }
    if let Some(ms) = s.sync.data.last_sync_ms {
        return (
            format!("Synced {}", format_updated(ms, s.now_ms())),
            p.success,
        );
    }
    ("Waiting to sync".to_string(), p.text_secondary)
}

fn account_row(s: &State, p: &Palette) -> El {
    let row_base = row()
        .key("account-row")
        .role("button")
        .w_full()
        .min_h(42.0)
        .px(8.0)
        .py(5.0)
        .gap(9.0)
        .center_y()
        .radius(8.0)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .hover_fill(p.subtle)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State| s.open_account());

    if let Some(session) = &s.sync.data.session {
        let user = &session.user;
        let (status, color) = sync_status(s, p);
        row_base
            .label(format!("Account: {} — {}. Open account", user.name, status))
            .child(account::avatar(s, &user.name, &user.email, 28.0, p))
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .gap(1.0)
                    .child(text(user.name.clone()).font(LABEL).color(p.text).truncate())
                    .child(
                        row()
                            .w_full()
                            .gap(5.0)
                            .center_y()
                            .child(el().size(5.0, 5.0).radius(2.5).fill(color))
                            .child(text(status).font(CAPTION).color(color).truncate()),
                    ),
            )
            .child(icon(Icon::ChevronRight, 14.0, p.text_tertiary))
    } else {
        let label = match s.sync.phase {
            Some(SyncPhase::StartingAuth | SyncPhase::Exchanging) => "Signing in…",
            Some(SyncPhase::AwaitingBrowser) => "Finish signing in",
            _ => "Sign in to sync",
        };
        row_base
            .label(format!("Account: {label}"))
            .child(
                el().size(28.0, 28.0)
                    .center()
                    .radius(10.0)
                    .fill(p.accent_soft)
                    .child(account::ocean_mark(s, 21.0, p)),
            )
            .child(text(label).font(LABEL).color(p.text).grow(1.0).truncate())
            .child(icon(Icon::ChevronRight, 14.0, p.text_tertiary))
    }
}

/// Compact Account entry inside Settings; the full profile/auth experience lives in its own window.
fn account_block(s: &State, p: &Palette) -> El {
    let card = if let Some(session) = &s.sync.data.session {
        let user = &session.user;
        row()
            .key("account-summary")
            .w_full()
            .min_h(54.0)
            .px(12.0)
            .py(8.0)
            .gap(10.0)
            .center_y()
            .radius(12.0)
            .fill(p.panel)
            .border(1.0, p.border)
            .child(account::avatar(s, &user.name, &user.email, 32.0, p))
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .gap(1.0)
                    .child(
                        text(user.name.clone())
                            .key("account-name")
                            .font(BODY_STRONG)
                            .color(p.text)
                            .truncate(),
                    )
                    .child(
                        text(user.email.clone())
                            .key("account-email")
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .truncate(),
                    ),
            )
            .child(
                button("account-open", "Manage", None, false, p)
                    .on_press(|s: &mut State| s.open_account()),
            )
    } else {
        row()
            .key("account-summary")
            .w_full()
            .min_h(54.0)
            .px(12.0)
            .py(8.0)
            .gap(10.0)
            .center_y()
            .radius(12.0)
            .fill(p.panel)
            .border(1.0, p.border)
            .child(
                el().size(32.0, 32.0)
                    .center()
                    .radius(10.0)
                    .fill(p.accent_soft)
                    .child(account::ocean_mark(s, 23.0, p)),
            )
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .gap(1.0)
                    .child(
                        text("Sync across your devices")
                            .font(BODY_STRONG)
                            .color(p.text)
                            .truncate(),
                    )
                    .child(
                        text("Sign in with Ocean")
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .truncate(),
                    ),
            )
            .child(
                button("account-open", "Sign in", None, true, p)
                    .on_press(|s: &mut State| s.open_account()),
            )
    };
    col()
        .key("account-block")
        .w_full()
        .gap(6.0)
        .child(section_label("Account", p))
        .child(card)
}

fn mcp_new_key_card(key: &crate::sync::CreatedMcpToken, p: &Palette) -> El {
    let secret = key.token.clone();
    col()
        .key("mcp-new-key")
        .role("group")
        .label("New MCP key")
        .w_full()
        .gap(6.0)
        .px(12.0)
        .py(10.0)
        .radius(10.0)
        .fill(p.accent_soft)
        .border(1.0, p.accent.alpha(0.32))
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(8.0)
                .child(text("New key — copy it now").font(LABEL).color(p.text))
                .child(
                    ghost_button("mcp-copy-key", "Copy key", None, p.accent, p).on_press(
                        move |s: &mut State, tx: &mut Tx| {
                            tx.copy(secret.clone());
                            s.toast("MCP key copied");
                        },
                    ),
                ),
        )
        .child(
            text(key.token.clone())
                .key("mcp-new-key-token")
                .font(MONO_SMALL)
                .color(p.text)
                .wrap_anywhere(),
        )
        .child(
            text("Sol won't show this key again. Store it somewhere safe.")
                .font(CAPTION)
                .color(p.text_tertiary)
                .wrap(),
        )
}

fn mcp_key_row(token: &crate::sync::McpToken, loading: bool, p: &Palette) -> El {
    let id = token.id;
    let title = token.name.trim();
    let title = if title.is_empty() {
        "MCP key".to_string()
    } else {
        title.to_string()
    };
    let has_write = token
        .scopes
        .iter()
        .any(|scope| scope.eq_ignore_ascii_case("write"));
    let scopes = if has_write {
        "Read & write access"
    } else {
        "Read only access"
    };
    row()
        .key(format!("mcp-key-{id}"))
        .role("group")
        .label(title.clone())
        .w_full()
        .gap(10.0)
        .center_y()
        .px(12.0)
        .py(8.0)
        .radius(10.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(icon(Icon::Sparkles, 16.0, p.accent))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(1.0)
                .child(text(title).font(LABEL).color(p.text).truncate())
                .child(text(scopes).font(CAPTION).color(p.text_tertiary).truncate()),
        )
        .child(
            ghost_button(
                format!("mcp-revoke-{id}"),
                "Revoke",
                None,
                p.text_secondary,
                p,
            )
            .on_press(move |s: &mut State| {
                if !loading {
                    s.revoke_mcp_key(id);
                }
            }),
        )
}

fn mcp_block(s: &State, p: &Palette) -> El {
    let enabled = s.store.settings.mcp_enabled;
    let mut block = col()
        .key("mcp-section")
        .w_full()
        .gap(8.0)
        .child(section_label("MCP", p))
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .gap(2.0)
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .child(text("Enable MCP").font(BODY_STRONG).color(p.text))
                        .child(
                            text("Connect AI clients to your Sol notes, to-dos, alarms and calendar.")
                                .font(CAPTION)
                                .color(p.text_tertiary)
                                .wrap(),
                        ),
                )
                .child(
                    toggle_switch("mcp-switch", "Enable MCP", enabled, p)
                        .on_press(|s: &mut State| s.toggle_mcp_enabled()),
                ),
        );
    if !enabled {
        return block;
    }
    if !s.sync.data.signed_in() {
        return block.child(
            text("Sign in with Ocean above to create and manage MCP keys.")
                .key("mcp-signed-out")
                .font(CAPTION)
                .color(p.text_secondary)
                .wrap(),
        );
    }
    let url = format!("{}/api/mcp", s.sync_base_url());
    let copy_url = url.clone();
    block = block.child(
        col()
            .w_full()
            .gap(6.0)
            .px(12.0)
            .py(10.0)
            .radius(10.0)
            .fill(p.panel)
            .border(1.0, p.border)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .justify_between()
                    .gap(8.0)
                    .child(text("MCP address").font(LABEL).color(p.text))
                    .child(
                        ghost_button("mcp-copy-url", "Copy address", None, p.accent, p).on_press(
                            move |s: &mut State, tx: &mut Tx| {
                                tx.copy(copy_url.clone());
                                s.toast("MCP address copied");
                            },
                        ),
                    ),
            )
            .child(
                text(url)
                    .key("mcp-url")
                    .font(MONO_SMALL)
                    .color(p.text)
                    .wrap_anywhere(),
            )
            .child(
                text("Use this address in your AI client with a key below.")
                    .font(CAPTION)
                    .color(p.text_tertiary)
                    .wrap(),
            ),
    );
    block = block.child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .gap(8.0)
            .child(text("Access keys").font(LABEL).color(p.text))
            .child(
                button("mcp-generate", "Generate key", Some(Icon::Plus), false, p)
                    .on_press(|s: &mut State| s.generate_mcp_key()),
            ),
    );
    block = block.child(
        text("Keys can read and update your Sol content. Revoke any key you no longer use.")
            .font(CAPTION)
            .color(p.text_tertiary)
            .wrap(),
    );
    if let Some(key) = &s.sync.mcp_new_key {
        block = block.child(mcp_new_key_card(key, p));
    }
    if let Some(error) = &s.sync.mcp_error {
        let mut error_row = row().w_full().gap(8.0).center_y().justify_between().child(
            text(error.clone())
                .key("mcp-error")
                .role("alert")
                .font(CAPTION)
                .color(p.danger)
                .wrap(),
        );
        if !s.sync.mcp_tokens_loaded {
            error_row = error_row.child(
                ghost_button("mcp-retry", "Try again", None, p.accent, p)
                    .on_press(|s: &mut State| s.retry_mcp_tokens()),
            );
        }
        block = block.child(error_row);
    }
    if s.sync.mcp_tokens.is_empty() {
        if s.sync.mcp_tokens_loading {
            block = block.child(
                text("Loading keys…")
                    .key("mcp-loading")
                    .font(CAPTION)
                    .color(p.text_tertiary),
            );
        } else if s.sync.mcp_error.is_none() {
            block = block.child(
                text("No keys yet.")
                    .key("mcp-empty")
                    .font(CAPTION)
                    .color(p.text_tertiary),
            );
        }
    } else {
        for token in &s.sync.mcp_tokens {
            block = block.child(mcp_key_row(token, s.sync.mcp_tokens_loading, p));
        }
    }
    block
}

fn settings_overlay(s: &State, p: &Palette) -> El {
    let theme = s.store.settings.theme;
    let volume = s.store.settings.volume;
    let muted = s.store.settings.muted;

    let theme_row = col()
        .w_full()
        .gap(8.0)
        .child(section_label("Appearance", p))
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(
                    setting_choice("theme-system", "System", theme == ThemePref::System, p)
                        .on_press(|s: &mut State, tx: &mut Tx| {
                            s.set_theme_tx(ThemePref::System, tx)
                        }),
                )
                .child(
                    setting_choice("theme-dark", "Dark", theme == ThemePref::Dark, p)
                        .on_press(|s: &mut State, tx: &mut Tx| s.set_theme_tx(ThemePref::Dark, tx)),
                )
                .child(
                    setting_choice("theme-light", "Light", theme == ThemePref::Light, p).on_press(
                        |s: &mut State, tx: &mut Tx| s.set_theme_tx(ThemePref::Light, tx),
                    ),
                ),
        )
        .child(
            text("Dark is the default. System follows your operating system appearance.")
                .font(CAPTION)
                .color(p.text_tertiary)
                .wrap(),
        );

    let mut meter = row().w_full().gap(4.0);
    let filled = ((volume as f32 / 100.0) * 10.0).round() as usize;
    for i in 0..10 {
        meter = meter.child(
            el().grow(1.0)
                .h(5.0)
                .radius(2.5)
                .fill(if i < filled && !muted {
                    p.accent
                } else {
                    p.switch_off
                }),
        );
    }

    let volume_row = col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    col()
                        .gap(2.0)
                        .child(text("Alarm volume").font(BODY_STRONG).color(p.text))
                        .child(
                            text("Higher priorities ring louder and faster.")
                                .font(CAPTION)
                                .color(p.text_tertiary),
                        ),
                )
                .child(
                    row()
                        .gap(4.0)
                        .center_y()
                        .child(
                            icon_button(
                                "volume-down",
                                "Lower volume",
                                Icon::Minus,
                                30.0,
                                15.0,
                                p.text_secondary,
                                p,
                            )
                            .on_press(|s: &mut State| s.volume_step(-10)),
                        )
                        .child(
                            text(format!("{volume}%"))
                                .key("volume-value")
                                .font(BUTTON)
                                .color(if muted { p.text_tertiary } else { p.text })
                                .w(44.0)
                                .align(rune::Align::Center),
                        )
                        .child(
                            icon_button(
                                "volume-up",
                                "Raise volume",
                                Icon::Plus,
                                30.0,
                                15.0,
                                p.text_secondary,
                                p,
                            )
                            .on_press(|s: &mut State| s.volume_step(10)),
                        ),
                ),
        )
        .child(meter);

    let mute_row = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(12.0)
        .child(
            col()
                .gap(2.0)
                .child(text("Mute alarm sounds").font(BODY_STRONG).color(p.text))
                .child(
                    text("Alarms still appear on screen when muted.")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                ),
        )
        .child(
            toggle_switch("mute-switch", "Mute alarm sounds", muted, p)
                .on_press(|s: &mut State| s.toggle_mute()),
        );

    // Launch at sign-in: applies immediately to the OS in real sessions (never in demo/headless).
    let startup_on = s.store.settings.open_at_startup;
    let startup_hint = if cfg!(target_os = "windows") {
        "Adds Sol to your Windows startup apps for this account."
    } else {
        "Adds Sol to your desktop's autostart apps (XDG autostart)."
    };
    let mut startup_block = col().w_full().gap(10.0).child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .gap(12.0)
            .child(
                col()
                    .gap(2.0)
                    .grow(1.0)
                    .shrink()
                    .child(text("Open Sol at startup").font(BODY_STRONG).color(p.text))
                    .child(
                        text(startup_hint)
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .wrap(),
                    ),
            )
            .child(
                toggle_switch("autostart-switch", "Open Sol at startup", startup_on, p)
                    .on_press(|s: &mut State| s.toggle_open_at_startup()),
            ),
    );
    // Closing hides to the system tray by default so alarms keep ringing after the window is gone.
    let tray_on = s.store.settings.close_to_tray;
    let tray_hint = if s.tray_error.is_some() {
        "System tray unavailable — closing the window will quit Sol."
    } else if s.tray_host_shown == Some(false) {
        "Closing hides Sol to keep alarms ringing. No tray host detected — launch Sol again to reopen."
    } else {
        "Closing the window hides Sol in the tray so alarms keep ringing. Quit from the tray menu to exit."
    };
    startup_block = startup_block.child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .gap(12.0)
            .child(
                col()
                    .gap(2.0)
                    .grow(1.0)
                    .shrink()
                    .child(
                        text("Keep alarms running when closed")
                            .font(BODY_STRONG)
                            .color(p.text),
                    )
                    .child(
                        text(tray_hint)
                            .key("tray-hint")
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .wrap(),
                    ),
            )
            .child(
                toggle_switch("tray-switch", "Keep alarms running when closed", tray_on, p)
                    .on_press(|s: &mut State| s.toggle_close_to_tray()),
            ),
    );
    let reminders_on = s.store.settings.todo_reminders;
    startup_block = startup_block.child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .gap(12.0)
            .child(
                col()
                    .gap(2.0)
                    .grow(1.0)
                    .shrink()
                    .child(text("To-do reminders").font(BODY_STRONG).color(p.text))
                    .child(
                        text("Remind you and show a desktop notification when a to-do with a due time comes up.")
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .wrap(),
                    ),
            )
            .child(
                toggle_switch(
                    "todo-reminders-switch",
                    "To-do reminders",
                    reminders_on,
                    p,
                )
                .on_press(|s: &mut State| s.toggle_todo_reminders()),
            ),
    );
    let social_desktop_on = s.store.settings.desktop_social_notifications;
    startup_block = startup_block.child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .gap(12.0)
            .child(
                col()
                    .gap(2.0)
                    .grow(1.0)
                    .shrink()
                    .child(
                        text("Comment & invitation alerts")
                            .font(BODY_STRONG)
                            .color(p.text),
                    )
                    .child(
                        text("Show a desktop notification for new mentions, comments and invitations while Sol is hidden in the tray.")
                            .font(CAPTION)
                            .color(p.text_tertiary)
                            .wrap(),
                    ),
            )
            .child(
                toggle_switch(
                    "social-desktop-switch",
                    "Comment & invitation alerts",
                    social_desktop_on,
                    p,
                )
                .on_press(|s: &mut State| {
                    s.store.settings.desktop_social_notifications =
                        !s.store.settings.desktop_social_notifications;
                    s.touch();
                }),
            ),
    );
    if let Some(err) = &s.tray_error {
        startup_block = startup_block.child(
            text(format!("System tray: {err}"))
                .key("tray-error")
                .role("alert")
                .font(CAPTION)
                .color(p.danger)
                .wrap(),
        );
    }
    if let Some(err) = &s.autostart_error {
        startup_block = startup_block.child(
            text(format!("Startup setting: {err}"))
                .key("autostart-error")
                .role("alert")
                .font(CAPTION)
                .color(p.danger)
                .wrap(),
        );
    }

    let data_text = match &s.storage {
        Some(storage) => format!("Data file: {}", storage.file().display()),
        None => "Demo workspace — nothing is written to disk in headless or demo runs.".to_string(),
    };
    let data_row = col()
        .w_full()
        .gap(6.0)
        .child(section_label("Data", p))
        .child(
            text(data_text)
                .key("data-path")
                .font(MONO_SMALL)
                .color(p.text_secondary)
                .wrap(),
        )
        .child(
            text(
                "Changes save automatically. Alarms ring while Sol is open or running in the tray.",
            )
            .font(CAPTION)
            .color(p.text_tertiary)
            .wrap(),
        )
        .child(
            text("Account session and sync cursor live in sync.json next to the data file.")
                .font(CAPTION)
                .color(p.text_tertiary)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .wrap()
                .child(
                    button(
                        "settings-import",
                        "Import Markdown…",
                        Some(Icon::Upload),
                        false,
                        p,
                    )
                    .on_press(|_s: &mut State, tx: &mut Tx| {
                        let opts = rune::FileDialogOptions {
                            title: "Import Markdown or Sol export".into(),
                            filters: vec![(
                                "Markdown & export ZIP".into(),
                                vec!["md".into(), "markdown".into(), "txt".into(), "zip".into()],
                            )],
                            ..Default::default()
                        };
                        tx.pick_files(opts, |s: &mut State, res, _| {
                            if let Ok(Some(handles)) = res {
                                s.import_markdown_handles(&handles);
                            }
                        });
                    }),
                )
                .child(
                    button(
                        "settings-export-all",
                        "Export all (.zip)…",
                        Some(Icon::Download),
                        false,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.export_current(crate::app::ExportKind::AllZip, tx)
                    }),
                ),
        );

    let settings_body = col()
        .key("settings-body")
        .w_full()
        .max_h(384.0)
        .gap(14.0)
        .pr(4.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(theme_row)
        .child(divider(p))
        .child(volume_row)
        .child(mute_row)
        .child(startup_block)
        .child(updates_block(s, p))
        .child(divider(p))
        .child(data_row)
        .child(divider(p))
        .child(mcp_block(s, p));

    let dialog = col()
        .key("settings-dialog")
        .role("dialog")
        .label("Settings")
        .w(480.0)
        .padding(20.0)
        .gap(10.0)
        .radius(16.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, _tx: &mut Tx| s.close_settings())
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_settings();
            tx.instant();
        })
        .focus_return("open-settings")
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .gap(2.0)
                        .child(text("Settings").font(TITLE_LG).color(p.text))
                        .child(
                            text("Make Sol feel right for you.")
                                .font(BODY_MD)
                                .color(p.text_secondary),
                        ),
                )
                .child(
                    icon_button(
                        "settings-close",
                        "Close settings",
                        Icon::Close,
                        32.0,
                        17.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.close_settings();
                        tx.instant();
                    }),
                ),
        )
        .child(account_block(s, p))
        .child(divider(p))
        .child(settings_body)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    text("Scroll for more settings")
                        .font(CAPTION)
                        .color(p.text_tertiary),
                )
                .child(button("settings-done", "Done", None, true, p).on_press(
                    |s: &mut State, tx: &mut Tx| {
                        s.close_settings();
                        tx.instant();
                    },
                )),
        );

    modal_backdrop("settings-backdrop", p).child(modal_card(dialog))
}
