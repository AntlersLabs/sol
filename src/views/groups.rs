//! Group dialogs: create/rename a page, to-do or alarm group and pick the group an item belongs to.

use rune::tok::motion;
use rune::{Align, Color, Cursor, El, Tx, col, el, row, text, text_input};

use crate::app::{GroupPick, State};
use crate::icons::{Icon, icon};
use crate::model::GroupKind;
use crate::theme::*;
use crate::widgets::*;

fn rename_key(kind: GroupKind, id: u64) -> String {
    match kind {
        GroupKind::Pages => format!("group-rename-{id}"),
        GroupKind::Todos => format!("todo-group-rename-{id}"),
        GroupKind::Alarms => format!("alarm-group-rename-{id}"),
    }
}

fn new_group_key(kind: GroupKind) -> &'static str {
    match kind {
        GroupKind::Pages => "new-group",
        GroupKind::Todos => "new-todo-group",
        GroupKind::Alarms => "new-alarm-group",
    }
}

/// Modal for creating a new group or renaming an existing one.
pub fn editor_overlay(s: &State, p: &Palette) -> El {
    let Some(ed) = &s.group_editor else {
        return el();
    };
    let editing = ed.id.is_some();
    let title = if editing { "Rename group" } else { "New group" };
    let hint = if editing {
        "Choose a new name for this group.".to_string()
    } else if let Some(assign) = ed.assign {
        match assign {
            GroupPick::Page(_) => "Name the group — the page will move into it.".to_string(),
            GroupPick::Todo(_) => "Name the group — the to-do will move into it.".to_string(),
            GroupPick::Alarm(_) => "Name the group — the alarm will move into it.".to_string(),
            GroupPick::NewTodo => "Name the group — new to-dos will go into it.".to_string(),
        }
    } else {
        match ed.kind {
            GroupKind::Pages => {
                "Group pages together in the sidebar. Pages can be moved between groups at any time.".to_string()
            }
            GroupKind::Todos => {
                "Group to-dos together. To-dos can be moved between groups at any time.".to_string()
            }
            GroupKind::Alarms => {
                "Group alarms together. Alarms can be moved between groups at any time.".to_string()
            }
        }
    };
    let placeholder = match ed.kind {
        GroupKind::Pages => "e.g. Work, Personal, Ideas",
        GroupKind::Todos => "e.g. Work, Errands, Someday",
        GroupKind::Alarms => "e.g. Mornings, Work, Weekends",
    };
    let return_focus = match ed.id {
        Some(id) => rename_key(ed.kind, id),
        None => match ed.assign {
            Some(GroupPick::Page(_)) => "note-group".to_string(),
            Some(GroupPick::Todo(id)) => format!("todo-move-{id}"),
            Some(GroupPick::Alarm(id)) => format!("alarm-move-{id}"),
            Some(GroupPick::NewTodo) => "todo-group-target".to_string(),
            None => new_group_key(ed.kind).to_string(),
        },
    };

    let name_field = text_input(&ed.name, BODY_EDIT)
        .key("group-name")
        .label("Group name")
        .placeholder(placeholder, p.text_tertiary)
        .color(p.text)
        .caret(p.accent, p.accent_soft)
        .required(true)
        .invalid(ed.error.is_some())
        .single_line()
        .align_y(Align::Center)
        .w_full()
        .h(42.0)
        .px(11.0)
        .radius(9.0)
        .fill(p.panel)
        .border(1.0, p.border_strong)
        .focus_border(p.accent)
        .on_edit_opt(|s: &mut State| s.group_editor.as_mut().map(|e| &mut e.name))
        .on_submit(|s: &mut State, tx: &mut Tx| {
            if s.save_group_editor() {
                tx.instant();
            } else {
                tx.focus("group-name", false);
            }
        });

    let mut dialog = col()
        .key("group-editor-dialog")
        .role("dialog")
        .labelled_by("group-editor-title")
        .w(390.0)
        .padding(22.0)
        .gap(12.0)
        .radius(16.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, tx: &mut Tx| {
            s.close_group_editor();
            tx.instant();
        })
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_group_editor();
            tx.instant();
        })
        .focus_return(return_focus)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    col()
                        .gap(2.0)
                        .child(
                            text(title)
                                .key("group-editor-title")
                                .role("heading")
                                .level(2)
                                .font(TITLE_LG)
                                .color(p.text),
                        )
                        .child(text(hint).font(BODY_MD).color(p.text_secondary).wrap()),
                )
                .child(
                    icon_button(
                        "group-editor-close",
                        "Close group dialog",
                        Icon::Close,
                        30.0,
                        16.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.close_group_editor();
                        tx.instant();
                    }),
                ),
        )
        .child(name_field);
    if let Some(err) = &ed.error {
        dialog = dialog.child(
            text(err)
                .key("group-error")
                .role("alert")
                .font(CAPTION)
                .color(p.danger),
        );
    }
    dialog = dialog.child(
        row()
            .w_full()
            .justify_end()
            .gap(8.0)
            .child(button("group-cancel", "Cancel", None, false, p).on_press(
                |s: &mut State, tx: &mut Tx| {
                    s.close_group_editor();
                    tx.instant();
                },
            ))
            .child(
                button(
                    "group-save",
                    if editing {
                        "Save group"
                    } else {
                        "Create group"
                    },
                    None,
                    true,
                    p,
                )
                .on_press(|s: &mut State, tx: &mut Tx| {
                    if s.save_group_editor() {
                        tx.instant();
                    } else {
                        tx.focus("group-name", false);
                    }
                }),
            ),
    );

    modal_backdrop("group-editor-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_group_editor();
            tx.instant();
        })
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.close_group_editor();
            tx.instant();
        })
        .child(modal_card(dialog))
}

/// Modal listing "Ungrouped" and every group of the target's kind so an item can be moved.
pub fn picker_overlay(s: &State, p: &Palette) -> El {
    let Some(target) = s.group_picker else {
        return el();
    };
    let kind = target.kind();
    let singular = match kind {
        GroupKind::Pages => "page",
        GroupKind::Todos => "to-do",
        GroupKind::Alarms => "alarm",
    };
    let ungrouped_icon = match kind {
        GroupKind::Pages => Icon::Note,
        GroupKind::Todos => Icon::Checklist,
        GroupKind::Alarms => Icon::Bell,
    };
    let (title, subtitle, item_title, current, return_focus): (
        &str,
        String,
        String,
        Option<u64>,
        String,
    ) = match target {
        GroupPick::Page(note_id) => {
            let Some(note) = s.store.note(note_id) else {
                return el();
            };
            let title = if note.title.trim().is_empty() {
                "Untitled".to_string()
            } else {
                note.title.trim().to_string()
            };
            (
                "Move page to group",
                format!("Choose a group for '{title}'."),
                title,
                note.group_id,
                "note-group".to_string(),
            )
        }
        GroupPick::Todo(todo_id) => {
            let Some(todo) = s.store.todo(todo_id) else {
                return el();
            };
            (
                "Move to-do to group",
                format!("Choose a group for '{}'.", todo.title),
                todo.title.clone(),
                todo.group_id,
                format!("todo-move-{todo_id}"),
            )
        }
        GroupPick::Alarm(alarm_id) => {
            let Some(alarm) = s.store.alarm(alarm_id) else {
                return el();
            };
            let label = if alarm.label.trim().is_empty() {
                "Alarm".to_string()
            } else {
                alarm.label.trim().to_string()
            };
            (
                "Move alarm to group",
                format!("Choose a group for '{label}'."),
                label,
                alarm.group_id,
                format!("alarm-move-{alarm_id}"),
            )
        }
        GroupPick::NewTodo => (
            "Group for new to-dos",
            "Choose a group for the next to-do you add.".to_string(),
            String::new(),
            s.todo_new_group
                .filter(|gid| s.store.group(GroupKind::Todos, *gid).is_some()),
            "todo-group-target".to_string(),
        ),
    };
    let _ = item_title;

    let option =
        |key: String, label: String, detail: String, selected: bool, icon_kind: Icon| -> El {
            let mut row_el = row()
                .key(key)
                .role("button")
                .label(label.clone())
                .description(detail.clone())
                .a11y_selected(selected)
                .focus_selected(selected)
                .focusable(true)
                .focus_on_press()
                .press_on_return()
                .cursor(Cursor::Pointer)
                .w_full()
                .h(36.0)
                .px(10.0)
                .gap(9.0)
                .center_y()
                .radius(8.0)
                .fill(if selected {
                    p.accent_soft
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if selected { p.accent_soft } else { p.subtle })
                .press_fill(p.panel_press)
                .motion(motion::SNAPPY)
                .child(icon(
                    icon_kind,
                    15.0,
                    if selected { p.accent } else { p.text_secondary },
                ))
                .child(
                    text(label)
                        .font(if selected { LABEL } else { BODY })
                        .color(if selected { p.accent } else { p.text })
                        .grow(1.0)
                        .truncate(),
                )
                .child(text(detail).font(CAPTION).color(p.text_tertiary));
            if selected {
                row_el = row_el.child(icon(Icon::Check, 13.0, p.accent));
            }
            row_el
        };

    let ungrouped_detail = match target {
        GroupPick::NewTodo => {
            if current.is_none() {
                "Current · add without a group".to_string()
            } else {
                "Add without a group".to_string()
            }
        }
        _ => {
            if current.is_none() {
                "Current · show at the top level".to_string()
            } else {
                "Top level".to_string()
            }
        }
    };
    let mut list = col().w_full().gap(2.0).child(
        option(
            "pick-group-none".to_string(),
            "Ungrouped".to_string(),
            ungrouped_detail,
            current.is_none(),
            ungrouped_icon,
        )
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.pick_group(None, tx);
            tx.instant();
        }),
    );
    for group in s.store.groups_of(kind) {
        let id = group.id;
        let count = match kind {
            GroupKind::Pages => s
                .store
                .notes
                .iter()
                .filter(|n| n.group_id == Some(id))
                .count(),
            GroupKind::Todos => s
                .store
                .todos
                .iter()
                .filter(|t| t.group_id == Some(id))
                .count(),
            GroupKind::Alarms => s
                .store
                .alarms
                .iter()
                .filter(|a| a.group_id == Some(id))
                .count(),
        };
        let detail = format!(
            "{count} {}",
            if count == 1 { singular } else { kind.plural() }
        );
        list = list.child(
            option(
                format!("pick-group-{id}"),
                group.name.clone(),
                detail,
                current == Some(id),
                Icon::Folder,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.pick_group(Some(id), tx);
                tx.instant();
            }),
        );
    }
    if s.store.groups_of(kind).is_empty() {
        let empty = match target {
            GroupPick::NewTodo => {
                "No groups yet — create one below and new to-dos go straight into it."
            }
            GroupPick::Page(_) => {
                "No groups yet — create one below and this page moves straight into it."
            }
            GroupPick::Todo(_) => {
                "No groups yet — create one below and this to-do moves straight into it."
            }
            GroupPick::Alarm(_) => {
                "No groups yet — create one below and this alarm moves straight into it."
            }
        };
        list = list.child(
            text(empty)
                .key("group-picker-empty")
                .font(CAPTION)
                .color(p.text_tertiary)
                .wrap()
                .px(10.0)
                .py(6.0),
        );
    }

    let dialog = col()
        .key("group-picker-dialog")
        .role("dialog")
        .labelled_by("group-picker-title")
        .w(390.0)
        .padding(22.0)
        .gap(12.0)
        .radius(16.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .modal_tx(true, |s: &mut State, tx: &mut Tx| {
            s.close_group_picker();
            tx.instant();
        })
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_group_picker();
            tx.instant();
        })
        .focus_return(return_focus.clone())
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
                            text(title)
                                .key("group-picker-title")
                                .role("heading")
                                .level(2)
                                .font(TITLE_LG)
                                .color(p.text),
                        )
                        .child(text(subtitle).font(BODY_MD).color(p.text_secondary).wrap()),
                )
                .child(
                    icon_button(
                        "group-picker-close",
                        "Close group picker",
                        Icon::Close,
                        30.0,
                        16.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.close_group_picker();
                        tx.instant();
                    }),
                ),
        )
        .child(
            col()
                .key("group-picker-list")
                .w_full()
                .gap(2.0)
                .max_h(240.0)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(divider(p))
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(8.0)
                .child(
                    button(
                        "pick-group-new",
                        "New group…",
                        Some(Icon::FolderPlus),
                        false,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| s.new_group_from_picker(tx)),
                )
                .child(
                    button("pick-group-cancel", "Cancel", None, false, p).on_press(
                        |s: &mut State, tx: &mut Tx| {
                            s.close_group_picker();
                            tx.instant();
                        },
                    ),
                ),
        );

    modal_backdrop("group-picker-backdrop", p)
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.close_group_picker();
            tx.instant();
        })
        .child(modal_card(dialog))
}
