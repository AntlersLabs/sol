//! Page-group dialogs: create/rename a group and pick which group a page belongs to.

use rune::{Align, Color, Cursor, El, Tx, col, el, row, text, text_input};

use crate::app::State;
use crate::icons::{Icon, icon};
use crate::theme::*;
use crate::widgets::*;

/// Modal for creating a new group or renaming an existing one.
pub fn editor_overlay(s: &State, p: &Palette) -> El {
    let Some(ed) = &s.group_editor else {
        return el();
    };
    let editing = ed.id.is_some();
    let title = if editing { "Rename group" } else { "New group" };
    let hint = if editing {
        "Choose a new name for this group."
    } else if ed.assign_note.is_some() {
        "Name the group — the page will move into it."
    } else {
        "Group pages together in the sidebar. Pages can be moved between groups at any time."
    };
    let return_focus = match ed.id {
        Some(id) => format!("group-rename-{id}"),
        None => {
            if ed.assign_note.is_some() {
                "note-group".to_string()
            } else {
                "new-group".to_string()
            }
        }
    };

    let name_field = text_input(&ed.name, BODY_EDIT)
        .key("group-name")
        .label("Group name")
        .placeholder("e.g. Work, Personal, Ideas", p.text_tertiary)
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

    el().key("group-editor-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(p.scrim)
        .child(dialog)
}

/// Modal listing "Ungrouped" and every group so the selected page can be moved.
pub fn picker_overlay(s: &State, p: &Palette) -> El {
    let Some(note_id) = s.group_picker else {
        return el();
    };
    let Some(note) = s.store.note(note_id) else {
        return el();
    };
    let current = note.group_id;
    let page_title = if note.title.trim().is_empty() {
        "Untitled".to_string()
    } else {
        note.title.trim().to_string()
    };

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

    let mut list = col().w_full().gap(2.0).child(
        option(
            "pick-group-none".to_string(),
            "Ungrouped".to_string(),
            if current.is_none() {
                "Current · show at the top level".to_string()
            } else {
                "Top level".to_string()
            },
            current.is_none(),
            Icon::Note,
        )
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.pick_group(None);
            tx.instant();
        }),
    );
    for group in &s.store.groups {
        let id = group.id;
        let count = s.store.notes_in_group(Some(id)).len();
        let detail = format!("{count} {}", if count == 1 { "page" } else { "pages" });
        list = list.child(
            option(
                format!("pick-group-{id}"),
                group.name.clone(),
                detail,
                current == Some(id),
                Icon::Folder,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.pick_group(Some(id));
                tx.instant();
            }),
        );
    }
    if s.store.groups.is_empty() {
        list = list.child(
            text("No groups yet — create one below and this page moves straight into it.")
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
        .focus_return("note-group")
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
                            text("Move page to group")
                                .key("group-picker-title")
                                .role("heading")
                                .level(2)
                                .font(TITLE_LG)
                                .color(p.text),
                        )
                        .child(
                            text(format!("Choose a group for '{page_title}'."))
                                .font(BODY_MD)
                                .color(p.text_secondary)
                                .wrap(),
                        ),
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

    el().key("group-picker-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(p.scrim)
        .child(dialog)
}
