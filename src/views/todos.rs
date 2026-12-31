//! To-dos: priority, sorting (priority or manual), quick add, inline editing, and Active /
//! Completed lists where completing a to-do fades it out of Active and into Completed.

use chrono::{Datelike, Local, TimeZone, Timelike};
use rune::tok::motion;
use rune::{
    Align, Color, Cursor, Curve, Easing, El, Key, KeyEvent, ScrollSpec, Transition, Tx, col, el,
    row, text, text_input,
};

use crate::app::{GroupPick, State, TodoScheduleTarget, parse_time_hm, today_local};
use crate::icons::{Icon, icon};
use crate::model::{
    Group, GroupKind, Todo, TodoFilter, TodoRepeat, TodoSort, format_date_medium, format_due,
    format_time_hm, month_name,
};
use crate::theme::*;
use crate::widgets::*;
use rune_kit::{Kit, RollingText};

pub fn view(s: &State, p: &Palette) -> El {
    let active = s.store.active_todo_count();
    let done = s.store.completed_todo_count();
    let total = s.store.todos.len();
    let pct = (done * 100 + total / 2).checked_div(total).unwrap_or(0);
    let filled = if total == 0 {
        0
    } else {
        ((done as f32 / total as f32) * 10.0).round() as usize
    };
    let sort = s.store.settings.todo_sort;
    let manual = sort == TodoSort::Manual;

    let header = row()
        .key("todos-toolbar")
        .w_full()
        .h(54.0)
        .px(44.0)
        .center_y()
        .justify_between()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            row()
                .gap(7.0)
                .center_y()
                .child(icon(Icon::Checklist, 14.0, p.text_tertiary))
                .child(text("To-dos").font(LABEL).color(p.text_secondary)),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    ghost_button(
                        "new-todo-group",
                        "New group",
                        Some(Icon::FolderPlus),
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.open_new_group_of(GroupKind::Todos, None, tx)
                    }),
                )
                .child(
                    button("todo-new", "New to-do", Some(Icon::Plus), true, p).on_press(
                        |s: &mut State, tx: &mut Tx| {
                            s.todo_filter = TodoFilter::Active;
                            tx.focus("todo-input", false);
                        },
                    ),
                ),
        );

    let summary = col()
        .w_full()
        .gap(4.0)
        .child(text("To-dos").font(PAGE_TITLE).color(p.text))
        .child(
            text(format!(
                "{} active · {} completed · {} total",
                active, done, total
            ))
            .font(BODY_MD)
            .color(p.text_secondary),
        );

    let mut meter = row().w_full().gap(4.0);
    for i in 0..10 {
        meter = meter.child(
            el().grow(1.0)
                .h(6.0)
                .radius(3.0)
                .fill(if i < filled { p.accent } else { p.switch_off })
                .motion(motion::SNAPPY),
        );
    }
    let progress = row()
        .key("todo-progress")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(meter.grow(1.0))
        .child(
            row().w(44.0).justify_end().child(
                RollingText::new("todo-progress-pct", format!("{pct}%"))
                    .value(pct as f64)
                    .font(LABEL)
                    .color(if done > 0 {
                        p.text_secondary
                    } else {
                        p.text_tertiary
                    })
                    .spring(rune::Spring::new(0.28, 0.0))
                    .build(&Kit::neutral(p.dark)),
            ),
        );

    // Add row: the priority pill picks the priority of the next added to-do.
    let add_priority = s.todo_new_priority;
    let add_priority_color = p.priority(add_priority);
    let priority_button = row()
        .key("todo-priority-add")
        .role("button")
        .label(format!(
            "New to-do priority: {}. Click to change",
            add_priority.label()
        ))
        .help("Priority for the next to-do — click to change")
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(34.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(999.0)
        .fill(p.priority_soft(add_priority))
        .border(1.0, add_priority_color.alpha(0.4))
        .hover_fill(p.panel_hover)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.cycle_new_todo_priority();
            // Keep/return focus to the add input so you can keep typing after picking a priority.
            tx.focus("todo-input", false);
        })
        .child(el().size(7.0, 7.0).radius(3.5).fill(add_priority_color))
        .child(
            text(add_priority.label())
                .font(LABEL)
                .color(add_priority_color),
        )
        .child(icon(Icon::ChevronDown, 12.0, add_priority_color));

    let target_group = s
        .todo_new_group
        .and_then(|gid| s.store.group(GroupKind::Todos, gid));
    let target_name = target_group
        .map(|g| g.name.clone())
        .unwrap_or_else(|| "Ungrouped".to_string());
    let target_tint = if target_group.is_some() {
        p.accent
    } else {
        p.text_secondary
    };
    let group_button = row()
        .key("todo-group-target")
        .role("button")
        .label(format!(
            "Group for new to-dos: {target_name}. Click to change"
        ))
        .help("Group for the next to-do — click to change")
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(34.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(999.0)
        .fill(if target_group.is_some() {
            p.accent_soft
        } else {
            p.panel_hover
        })
        .border(
            1.0,
            if target_group.is_some() {
                p.accent.alpha(0.4)
            } else {
                p.border
            },
        )
        .hover_fill(p.panel_hover)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .press_scale(0.96)
        .on_press(|s: &mut State, tx: &mut Tx| s.open_group_picker_for(GroupPick::NewTodo, tx))
        .child(icon(Icon::Folder, 13.0, target_tint))
        .child(
            text(target_name)
                .font(LABEL)
                .color(target_tint)
                .max_w(96.0)
                .truncate(),
        );

    let add_row = row()
        .key("todo-add-row")
        .w_full()
        .h(52.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .radius(11.0)
        .fill(p.panel)
        .border(1.0, p.border)
        .child(icon(Icon::Plus, 17.0, p.text_secondary))
        .child(
            text_input(&s.todo_new, BODY)
                .key("todo-input")
                .label("Add a to-do")
                .placeholder("Add a to-do, then press Enter", p.text_tertiary)
                .color(p.text)
                .caret(p.accent, p.accent_soft)
                .spellcheck(false)
                .single_line()
                .align_y(Align::Center)
                .grow(1.0)
                .shrink()
                .h(44.0)
                .px(0.0)
                .on_edit(|s: &mut State| &mut s.todo_new)
                .on_submit(|s: &mut State, tx: &mut Tx| s.add_todo(tx)),
        )
        .child(group_button)
        .child(add_schedule_button(s, p))
        .child(priority_button)
        .child(
            button("todo-add", "Add", None, true, p)
                .h(34.0)
                .on_press(|s: &mut State, tx: &mut Tx| s.add_todo(tx)),
        );

    // Active / Completed tabs on the left, sort mode + Clear completed on the right.
    let mut controls = row().key("todo-filters").w_full().gap(6.0).center_y();
    for (filter, count, key) in [
        (TodoFilter::Active, active, "filter-active"),
        (TodoFilter::Completed, done, "filter-completed"),
    ] {
        let selected = s.todo_filter == filter;
        controls = controls.child(
            filter_chip(key, format!("{} ({count})", filter.label()), selected, p)
                .on_press(move |s: &mut State| s.todo_filter = filter),
        );
    }
    controls = controls.child(el().grow(1.0));
    controls = controls.child(text("Sort").font(CAPTION).color(p.text_tertiary));
    controls = controls.child(
        filter_chip("sort-priority", "Priority", sort == TodoSort::Priority, p)
            .on_press(|s: &mut State| s.set_todo_sort(TodoSort::Priority)),
    );
    controls = controls.child(
        filter_chip("sort-manual", "Manual", sort == TodoSort::Manual, p)
            .on_press(|s: &mut State| s.set_todo_sort(TodoSort::Manual)),
    );
    if done > 0 {
        controls = controls.child(
            ghost_button(
                "clear-completed",
                "Clear completed",
                Some(Icon::Trash),
                p.text_secondary,
                p,
            )
            .on_press(|s: &mut State| s.clear_completed()),
        );
    }

    let todos = s.visible_todos();
    let mut list = col().key("todo-list").w_full().gap(2.0);
    if total == 0 {
        list = list.child(empty_state(
            Icon::Checklist,
            "Nothing to do yet",
            "Add your first to-do above. Pick a priority, press Enter, and it lands in the right place.",
            p,
        ));
    } else if todos.is_empty() {
        let msg = match s.todo_filter {
            TodoFilter::Active => {
                "Nothing active — everything is completed. Add a to-do above or open Completed."
            }
            TodoFilter::Completed => "Nothing completed yet. Tick something off!",
        };
        list = list.child(
            col()
                .key("todo-empty-filter")
                .w_full()
                .py(36.0)
                .center()
                .child(
                    text(msg)
                        .font(BODY_MD)
                        .color(p.text_secondary)
                        .align(Align::Center)
                        .max_w(420.0)
                        .wrap(),
                ),
        );
    } else {
        let ungrouped = s.visible_todos_in_group(None);
        let ungrouped_count = ungrouped.len();
        for (index, todo) in ungrouped.into_iter().enumerate() {
            list = list.child(todo_row(s, todo, index, ungrouped_count, manual, p));
        }
        let groups = s.store.groups_of(GroupKind::Todos);
        for (gi, group) in groups.iter().enumerate() {
            list = list.child(todo_group_block(s, group, gi, groups.len(), manual, p));
        }
    }

    let mut page = col()
        .key("todo-page")
        .w_full()
        .max_w(CONTENT_MAX_W)
        .gap(18.0)
        .child(summary)
        .child(progress)
        .child(add_row)
        .child(controls)
        .child(divider(p))
        .child(list);
    if !s.shared.workspace.with_me.todos.is_empty()
        || !s.shared.workspace.with_me.todo_groups.is_empty()
    {
        page = page.child(shared_todos_section(s, manual, p));
    }

    col()
        .key("todos-view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header)
        .child(
            col()
                .key("todos-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .w_full()
                        .items_center()
                        .px(48.0)
                        .pt(34.0)
                        .pb(72.0)
                        .child(page),
                ),
        )
}

fn todo_group_block(
    s: &State,
    group: &Group,
    group_index: usize,
    group_count: usize,
    manual: bool,
    p: &Palette,
) -> El {
    let gid = group.id;
    let name = group.name.clone();
    let collapsed = group.collapsed;
    let items = s.visible_todos_in_group(Some(gid));
    let count = items.len();
    let mut up = icon_button(
        format!("todo-group-up-{gid}"),
        format!("Move group {name} up"),
        Icon::ChevronUp,
        24.0,
        13.0,
        p.text_tertiary,
        p,
    )
    .on_press(move |s: &mut State| s.move_group_of(GroupKind::Todos, gid, -1));
    if group_index == 0 {
        up = up.opacity(0.32);
    }
    let mut down = icon_button(
        format!("todo-group-down-{gid}"),
        format!("Move group {name} down"),
        Icon::ChevronDown,
        24.0,
        13.0,
        p.text_tertiary,
        p,
    )
    .on_press(move |s: &mut State| s.move_group_of(GroupKind::Todos, gid, 1));
    if group_index + 1 >= group_count {
        down = down.opacity(0.32);
    }
    let header = row()
        .key(format!("todo-group-row-{gid}"))
        .w_full()
        .h(34.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(8.0)
        .hover_fill(p.subtle)
        .motion(motion::SNAPPY)
        .child(
            icon_button(
                format!("todo-group-toggle-{gid}"),
                format!(
                    "{} group {name}",
                    if collapsed { "Expand" } else { "Collapse" }
                ),
                if collapsed {
                    Icon::ChevronRight
                } else {
                    Icon::ChevronDown
                },
                24.0,
                14.0,
                p.text_secondary,
                p,
            )
            .on_press(move |s: &mut State| s.toggle_group_of(GroupKind::Todos, gid)),
        )
        .child(icon(Icon::Folder, 14.0, p.text_tertiary))
        .child(
            text(name.clone())
                .key(format!("todo-group-name-{gid}"))
                .font(SIDEBAR_SELECTED)
                .color(p.text)
                .grow(1.0)
                .shrink()
                .truncate(),
        )
        .child(
            text(count.to_string())
                .key(format!("todo-group-count-{gid}"))
                .font(CAPTION)
                .color(p.text_tertiary),
        )
        .child(up)
        .child(down)
        .child(
            icon_button(
                format!("todo-group-share-{gid}"),
                format!("Share group {name}"),
                Icon::Share,
                24.0,
                13.0,
                if s.todo_group_is_shared(gid) {
                    p.accent
                } else {
                    p.text_tertiary
                },
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| s.open_share_for_todo_group(gid, tx)),
        )
        .child(
            icon_button(
                format!("todo-group-rename-{gid}"),
                format!("Rename group {name}"),
                Icon::Edit,
                24.0,
                13.0,
                p.text_tertiary,
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.open_rename_group_of(GroupKind::Todos, gid, tx)
            }),
        )
        .child(
            icon_button(
                format!("todo-group-delete-{gid}"),
                format!("Delete group {name}"),
                Icon::Trash,
                24.0,
                13.0,
                p.text_tertiary,
                p,
            )
            .on_press(move |s: &mut State| s.delete_group_of(GroupKind::Todos, gid)),
        );

    let mut block = col()
        .key(format!("todo-group-{gid}"))
        .role("group")
        .label(format!("To-do group {name}"))
        .w_full()
        .gap(2.0)
        .pt(8.0)
        .child(header);

    if collapsed {
        return block;
    }
    if count == 0 {
        let msg = match s.todo_filter {
            TodoFilter::Active => "No active to-dos in this group yet.",
            TodoFilter::Completed => "No completed to-dos in this group yet.",
        };
        block = block.child(
            row()
                .key(format!("todo-group-empty-{gid}"))
                .w_full()
                .pl(36.0)
                .py(6.0)
                .child(text(msg).font(CAPTION).color(p.text_tertiary)),
        );
    } else {
        let mut rows = col().w_full().gap(2.0).pl(14.0);
        for (index, todo) in items.into_iter().enumerate() {
            rows = rows.child(todo_row(s, todo, index, count, manual, p));
        }
        block = block.child(rows);
    }
    block.child(
        row().w_full().pl(14.0).child(
            ghost_button(
                format!("todo-group-new-{gid}"),
                format!("New to-do in {name}"),
                Some(Icon::Plus),
                p.text_secondary,
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| s.new_todo_in_group(gid, tx)),
        ),
    )
}

fn todo_row(s: &State, todo: &Todo, index: usize, count: usize, manual: bool, p: &Palette) -> El {
    let id = todo.id;
    let done = todo.done;
    let editing = s.todo_edit.as_ref().is_some_and(|(eid, _)| *eid == todo.id);
    let check_label = format!(
        "Mark \"{}\" as {}",
        todo.title,
        if done { "not done" } else { "done" }
    );
    let check = checkbox(format!("todo-check-{id}"), check_label, done, p)
        .on_press(move |s: &mut State| s.toggle_todo(id));

    let mut item = row()
        .key(format!("todo-row-{id}"))
        .w_full()
        .min_h(44.0)
        .px(10.0)
        .py(7.0)
        .gap(8.0)
        .center_y()
        .radius(9.0)
        .hover_fill(p.subtle)
        .motion(motion::SNAPPY)
        // Rows fade in/out when they enter, leave Active after completion, or switch filters.
        .transition(Transition::opacity())
        .transition_motion(
            Curve::tween(0.18, Easing::EASE_OUT),
            Curve::tween(0.16, Easing::EASE_OUT),
        )
        .child(check);

    if editing {
        if let Some((_, edit)) = &s.todo_edit {
            let input = text_input(edit, BODY)
                .key(format!("todo-edit-{id}"))
                .label("Edit to-do")
                .placeholder("To-do title", p.text_tertiary)
                .color(p.text)
                .caret(p.accent, p.accent_soft)
                .spellcheck(false)
                .single_line()
                .align_y(Align::Center)
                .grow(1.0)
                .shrink()
                .h(30.0)
                .px(8.0)
                .radius(7.0)
                .fill(p.canvas)
                .border(1.0, p.accent)
                .on_edit_opt(move |s: &mut State| {
                    s.todo_edit
                        .as_mut()
                        .filter(|(eid, _)| *eid == id)
                        .map(|(_, e)| e)
                })
                .on_submit(|s: &mut State, tx: &mut Tx| {
                    s.commit_todo_edit();
                    tx.instant();
                })
                .on_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
                    if ev.key == Key::Escape {
                        s.commit_todo_edit();
                        tx.instant();
                        true
                    } else {
                        false
                    }
                });
            item = item.child(input);
        }
        return item;
    }

    item = item.child(
        text(todo.title.clone())
            .key(format!("todo-title-{id}"))
            .font(BODY)
            .color(if done { p.text_secondary } else { p.text })
            .grow(1.0)
            .shrink()
            .wrap(),
    );

    // Due / repeat / reminder pill: click to edit the schedule.
    let schedule = todo_schedule_pill(s, todo, p);
    item = item.child(schedule);

    // Priority pill: click to cycle Low → Medium → High → Critical → Low.
    let color = p.priority(todo.priority);
    let priority = row()
        .key(format!("todo-priority-{id}"))
        .role("button")
        .label(format!(
            "Priority: {}. Click to change",
            todo.priority.label()
        ))
        .help("Click to change priority")
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(26.0)
        .px(9.0)
        .gap(6.0)
        .center_y()
        .radius(999.0)
        .fill(p.priority_soft(todo.priority))
        .border(1.0, color.alpha(0.35))
        .hover_fill(p.panel_hover)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .on_press(move |s: &mut State| s.cycle_todo_priority(id))
        .child(el().size(6.0, 6.0).radius(3.0).fill(color))
        .child(text(todo.priority.label()).font(LABEL).color(color));
    item = item.child(priority);

    // Manual reorder: up/down buttons appear only in Manual sort mode.
    if manual {
        let mut up = compact_icon_button(
            format!("todo-up-{id}"),
            format!("Move \"{}\" up", todo.title),
            Icon::ChevronUp,
            p,
        )
        .on_press(move |s: &mut State| s.move_todo(id, -1));
        if index == 0 {
            up = up.opacity(0.32);
        }
        let mut down = compact_icon_button(
            format!("todo-down-{id}"),
            format!("Move \"{}\" down", todo.title),
            Icon::ChevronDown,
            p,
        )
        .on_press(move |s: &mut State| s.move_todo(id, 1));
        if index + 1 >= count {
            down = down.opacity(0.32);
        }
        item = item.child(up).child(down);
    }

    item = item
        .child(
            icon_button(
                format!("todo-share-{id}"),
                "Share to-do",
                Icon::Share,
                28.0,
                15.0,
                if s.todo_is_shared(id) {
                    p.accent
                } else {
                    p.text_secondary
                },
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| s.open_share_for_todo(id, tx)),
        )
        .child(
            compact_icon_button(
                format!("todo-move-{id}"),
                "Move to-do to group",
                Icon::Folder,
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.open_group_picker_for(GroupPick::Todo(id), tx)
            }),
        )
        .child(
            compact_icon_button(format!("todo-edit-btn-{id}"), "Edit to-do", Icon::Edit, p)
                .on_press(move |s: &mut State, tx: &mut Tx| s.begin_todo_edit(id, tx)),
        )
        .child(
            compact_icon_button(format!("todo-delete-{id}"), "Delete to-do", Icon::Trash, p)
                .on_press(move |s: &mut State| s.delete_todo(id)),
        );
    item
}

fn shared_todos_section(s: &State, manual: bool, p: &Palette) -> El {
    let todos = &s.shared.workspace.with_me.todos;
    let groups = &s.shared.workspace.with_me.todo_groups;
    let active = todos.iter().filter(|todo| !todo.done).count();
    let completed = todos.iter().filter(|todo| todo.done).count();
    let mut section = col().key("shared-todo-section").w_full().gap(10.0).child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(section_label("Shared with you", p))
            .child(
                text(format!("{active} active · {completed} completed"))
                    .key("shared-todo-count")
                    .font(CAPTION)
                    .color(p.text_tertiary),
            ),
    );
    let mut list = col().key("shared-todo-list").w_full().gap(2.0);
    let mut sorted_groups: Vec<&crate::sync::SharedTodoGroup> = groups.iter().collect();
    sorted_groups.sort_by(|a, b| {
        (a.owner_name.as_str(), a.name.as_str(), a.group_id.as_str()).cmp(&(
            b.owner_name.as_str(),
            b.name.as_str(),
            b.group_id.as_str(),
        ))
    });
    for group in sorted_groups {
        let owner = group.owner_user_id;
        let gid = group.group_id.clone();
        let collapsed = s.shared_group_collapsed(owner, &gid);
        let mut items: Vec<&crate::sync::SharedTodo> = todos
            .iter()
            .filter(|todo| {
                let in_filter = if s.todo_filter == TodoFilter::Completed {
                    todo.done
                } else {
                    !todo.done
                };
                in_filter
                    && todo.owner_user_id == owner
                    && todo.shared_via_group
                    && todo.group_id.as_deref() == Some(gid.as_str())
            })
            .collect();
        items.sort_by(|a, b| {
            b.priority_enum()
                .cmp(&a.priority_enum())
                .then(a.order.cmp(&b.order))
                .then(a.title.as_str().cmp(b.title.as_str()))
                .then(a.todo_id.as_str().cmp(b.todo_id.as_str()))
        });
        let count = items.len();
        let owner_label = group.owner_label();
        let toggle_gid = gid.clone();
        let group_name = group.name.clone();
        let can_edit = group.can_edit();
        let mut block = col()
            .key(format!("shared-todo-group-{owner}-{gid}"))
            .role("group")
            .label(format!(
                "Shared to-do group {} from {}",
                group.name, owner_label
            ))
            .w_full()
            .gap(2.0)
            .pt(8.0)
            .child(
                row()
                    .key(format!("shared-todo-group-row-{owner}-{gid}"))
                    .w_full()
                    .h(34.0)
                    .px(8.0)
                    .gap(4.0)
                    .center_y()
                    .radius(8.0)
                    .hover_fill(p.subtle)
                    .motion(motion::SNAPPY)
                    .child(
                        icon_button(
                            format!("shared-todo-group-toggle-{owner}-{gid}"),
                            format!(
                                "{} shared group {}",
                                if collapsed { "Expand" } else { "Collapse" },
                                group.name
                            ),
                            if collapsed {
                                Icon::ChevronRight
                            } else {
                                Icon::ChevronDown
                            },
                            24.0,
                            14.0,
                            p.text_secondary,
                            p,
                        )
                        .on_press(move |s: &mut State| s.toggle_shared_group(owner, &toggle_gid)),
                    )
                    .child(icon(Icon::Folder, 14.0, p.text_tertiary))
                    .child(
                        text(group.name.clone())
                            .font(SIDEBAR_SELECTED)
                            .color(p.text)
                            .grow(1.0)
                            .shrink()
                            .truncate(),
                    )
                    .child(badge(format!("From {owner_label}"), p))
                    .child(if !group.can_edit() {
                        badge("View only", p)
                    } else {
                        el()
                    })
                    .child(text(count.to_string()).font(CAPTION).color(p.text_tertiary)),
            );
        if !collapsed {
            if items.is_empty() {
                let msg = match s.todo_filter {
                    TodoFilter::Active => "No active shared to-dos in this group.",
                    TodoFilter::Completed => "No completed shared to-dos in this group.",
                };
                block = block.child(
                    row()
                        .w_full()
                        .pl(36.0)
                        .py(6.0)
                        .child(text(msg).font(CAPTION).color(p.text_tertiary)),
                );
            } else {
                let mut rows = col().w_full().gap(2.0).pl(14.0);
                for todo in items {
                    rows = rows.child(shared_todo_row(s, todo, p));
                }
                block = block.child(rows);
            }
            if can_edit {
                block = block.child(
                    row().w_full().pl(14.0).child(
                        ghost_button(
                            format!("shared-todo-group-new-{owner}-{gid}"),
                            format!("New to-do in {group_name}"),
                            Some(Icon::Plus),
                            p.text_secondary,
                            p,
                        )
                        .on_press(move |s: &mut State| s.add_shared_todo(owner, &gid)),
                    ),
                );
            }
        }
        list = list.child(block);
    }
    let mut standalone: Vec<&crate::sync::SharedTodo> = todos
        .iter()
        .filter(|todo| {
            let in_filter = if s.todo_filter == TodoFilter::Completed {
                todo.done
            } else {
                !todo.done
            };
            in_filter && !todo.shared_via_group
        })
        .collect();
    standalone.sort_by(|a, b| {
        b.priority_enum()
            .cmp(&a.priority_enum())
            .then(a.order.cmp(&b.order))
            .then(a.title.as_str().cmp(b.title.as_str()))
            .then(a.todo_id.as_str().cmp(b.todo_id.as_str()))
    });
    for todo in standalone {
        list = list.child(shared_todo_row(s, todo, p));
    }
    let _ = manual;
    section = section.child(list);
    section
}

fn shared_todo_row(s: &State, todo: &crate::sync::SharedTodo, p: &Palette) -> El {
    let owner = todo.owner_user_id;
    let todo_id = todo.todo_id.clone();
    let key = todo.key();
    let done = todo.done;
    let can_edit = todo.can_edit();
    let can_delete = todo.can_delete();
    let owner_label = todo.owner_label();
    let editing = s
        .shared
        .todo_edit
        .as_ref()
        .is_some_and(|(edit_key, _)| edit_key == &key);
    let mut item = row()
        .key(format!("shared-todo-row-{owner}-{todo_id}"))
        .role("group")
        .label(format!("Shared to-do: {}", todo.title))
        .w_full()
        .min_h(44.0)
        .px(10.0)
        .py(7.0)
        .gap(8.0)
        .center_y()
        .radius(9.0)
        .hover_fill(p.subtle)
        .motion(motion::SNAPPY)
        .child(
            checkbox(
                format!("shared-todo-check-{owner}-{todo_id}"),
                format!(
                    "Mark \"{}\" as {}",
                    todo.title,
                    if done { "not done" } else { "done" }
                ),
                done,
                p,
            )
            .on_press(move |s: &mut State| {
                if can_edit {
                    s.toggle_shared_todo(&key, !done);
                } else {
                    s.toast("This to-do is view-only");
                }
            }),
        );
    if editing
        && let Some((edit_key, edit)) = &s.shared.todo_edit
        && edit_key == &todo.key()
    {
        let edit_key = edit_key.clone();
        let input = text_input(edit, BODY)
            .key(format!("shared-todo-edit-{owner}-{todo_id}"))
            .label("Edit shared to-do")
            .placeholder("To-do title", p.text_tertiary)
            .color(p.text)
            .caret(p.accent, p.accent_soft)
            .spellcheck(false)
            .single_line()
            .align_y(Align::Center)
            .grow(1.0)
            .shrink()
            .h(30.0)
            .px(8.0)
            .radius(7.0)
            .fill(p.canvas)
            .border(1.0, p.accent)
            .on_edit_opt(move |s: &mut State| {
                s.shared
                    .todo_edit
                    .as_mut()
                    .filter(|(key, _)| key == &edit_key)
                    .map(|(_, edit)| edit)
            })
            .on_submit(|s: &mut State, tx: &mut Tx| {
                s.commit_shared_todo_edit();
                tx.instant();
            })
            .on_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
                if ev.key == Key::Escape {
                    s.cancel_shared_todo_edit();
                    tx.instant();
                    true
                } else {
                    false
                }
            });
        return item.child(input);
    }
    item = item.child(
        text(todo.title.clone())
            .key(format!("shared-todo-title-{owner}-{todo_id}"))
            .font(BODY)
            .color(if done { p.text_secondary } else { p.text })
            .grow(1.0)
            .shrink()
            .wrap(),
    );
    if let Some(badge_el) = shared_todo_schedule_badge(todo, s.now_ms(), p) {
        item = item.child(badge_el);
    }
    let color = p.priority(todo.priority_enum());
    item = item.child(
        row()
            .h(26.0)
            .px(9.0)
            .gap(6.0)
            .center_y()
            .radius(999.0)
            .fill(p.priority_soft(todo.priority_enum()))
            .border(1.0, color.alpha(0.35))
            .child(el().size(6.0, 6.0).radius(3.0).fill(color))
            .child(text(todo.priority_enum().label()).font(LABEL).color(color)),
    );
    if !todo.shared_via_group {
        item = item.child(badge(format!("From {owner_label}"), p));
    }
    if !can_edit {
        item = item.child(badge("View only", p));
    }
    if can_edit {
        let edit_id = todo.todo_id.clone();
        item = item.child(
            compact_icon_button(
                format!("shared-todo-edit-btn-{owner}-{todo_id}"),
                "Edit shared to-do",
                Icon::Edit,
                p,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.begin_shared_todo_edit(owner, &edit_id, tx)
            }),
        );
    }
    if can_delete {
        let delete_id = todo.todo_id.clone();
        item = item.child(
            compact_icon_button(
                format!("shared-todo-delete-{owner}-{todo_id}"),
                "Delete shared to-do",
                Icon::Trash,
                p,
            )
            .on_press(move |s: &mut State| s.delete_shared_todo(owner, &delete_id)),
        );
    }
    item
}

fn shared_todo_schedule_badge(todo: &crate::sync::SharedTodo, now: i64, p: &Palette) -> Option<El> {
    if todo.due_ms.is_none() && todo.remind_ms.is_none() && todo.repeat.is_none() {
        return None;
    }
    let mut label = todo
        .due_ms
        .map(|due| due_label(due, todo.done, now))
        .unwrap_or_else(|| "Scheduled".to_string());
    if let Some(remind) = todo.remind_ms {
        let when = Local
            .timestamp_millis_opt(remind)
            .earliest()
            .map(|dt| format_time_hm(dt.hour() as u8, dt.minute() as u8))
            .unwrap_or_default();
        label = format!("{label} · remind {when}");
    }
    Some(
        row()
            .h(26.0)
            .px(8.0)
            .gap(5.0)
            .center_y()
            .radius(999.0)
            .fill(p.subtle)
            .border(1.0, p.border)
            .child(icon(Icon::Calendar, 12.5, p.text_secondary))
            .child(
                text(label)
                    .font(CAPTION)
                    .color(p.text_secondary)
                    .max_w(190.0)
                    .truncate(),
            ),
    )
}

// ----- schedule controls & dialog ---------------------------------------------------------

fn repeat_short(repeat: &TodoRepeat) -> String {
    match repeat {
        TodoRepeat::Daily => "Daily".into(),
        TodoRepeat::Weekdays => "Weekdays".into(),
        TodoRepeat::Weekly { .. } => "Weekly".into(),
        TodoRepeat::Monthly => "Monthly".into(),
        TodoRepeat::Yearly => "Yearly".into(),
    }
}

fn repeat_full(repeat: &TodoRepeat) -> String {
    repeat.label()
}

fn due_text_color(due_ms: i64, done: bool, now: i64, p: &Palette) -> Color {
    if done {
        return p.text_tertiary;
    }
    let Some(due) = Local.timestamp_millis_opt(due_ms).earliest() else {
        return p.text_secondary;
    };
    let today = today_local(now);
    let days = (due.date_naive() - today).num_days();
    if days < 0 {
        p.danger
    } else if days == 0 {
        p.accent
    } else {
        p.text_secondary
    }
}

fn due_label(due_ms: i64, done: bool, now: i64) -> String {
    let Some(due) = Local.timestamp_millis_opt(due_ms).earliest() else {
        return "Scheduled".into();
    };
    let today = today_local(now);
    let days = (due.date_naive() - today).num_days();
    if days < 0 && !done {
        let date = due.format("%b %-d").to_string();
        format!("Overdue · {date}")
    } else {
        format_due(due_ms, now)
    }
}

fn schedule_pill_base(key: String, label: String, tint: Color, fill: Color, p: &Palette) -> El {
    el().key(key)
        .role("button")
        .label(label.clone())
        .help(label)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(26.0)
        .px(8.0)
        .gap(5.0)
        .center_y()
        .radius(999.0)
        .fill(fill)
        .border(1.0, p.border)
        .hover_fill(p.panel_hover)
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .child(icon(Icon::Calendar, 12.5, tint))
}

fn todo_schedule_pill(s: &State, todo: &Todo, p: &Palette) -> El {
    let id = todo.id;
    let now = s.now_ms();
    let schedule_open = s
        .todo_schedule
        .as_ref()
        .is_some_and(|ed| ed.target == TodoScheduleTarget::Todo(id));
    let has_schedule = todo.due_ms.is_some() || todo.repeat.is_some() || todo.remind_ms.is_some();
    if !has_schedule {
        let mut btn = compact_icon_button(
            format!("todo-schedule-{id}"),
            "Schedule to-do",
            Icon::Calendar,
            p,
        )
        .on_press(move |s: &mut State, tx: &mut Tx| s.open_todo_schedule_for(Some(id), tx));
        if schedule_open {
            btn = btn.fill(p.accent_soft);
        }
        return btn;
    }
    let tint = todo
        .due_ms
        .map(|due| due_text_color(due, todo.done, now, p))
        .unwrap_or(if todo.remind_ms.is_some() {
            p.accent
        } else {
            p.text_secondary
        });
    let mut label = todo
        .due_ms
        .map(|due| due_label(due, todo.done, now))
        .unwrap_or_else(|| {
            todo.repeat
                .as_ref()
                .map(repeat_short)
                .unwrap_or_else(|| "Scheduled".into())
        });
    let mut tooltip = if todo.due_ms.is_some() {
        if label.starts_with("Overdue") {
            label.clone()
        } else {
            format!("Due {label}")
        }
    } else {
        "Scheduled".to_string()
    };
    if let Some(repeat) = &todo.repeat {
        tooltip.push_str(&format!(" · {}", repeat_full(repeat)));
        if todo.due_ms.is_none() {
            label = repeat_short(repeat);
        }
    }
    if let Some(remind) = todo.remind_ms {
        let when = Local
            .timestamp_millis_opt(remind)
            .earliest()
            .map(|dt| format_time_hm(dt.hour() as u8, dt.minute() as u8))
            .unwrap_or_default();
        tooltip.push_str(&format!(" · reminder {when}"));
    }
    let fill = if schedule_open {
        p.accent_soft
    } else if todo.due_ms.is_some()
        && todo_text_is_overdue(todo.due_ms.unwrap_or(0), todo.done, now)
    {
        p.danger_soft
    } else {
        p.subtle
    };
    let mut pill = schedule_pill_base(
        format!("todo-schedule-{id}"),
        format!("Schedule: {tooltip}"),
        tint,
        fill,
        p,
    )
    .on_press(move |s: &mut State, tx: &mut Tx| s.open_todo_schedule_for(Some(id), tx))
    .child(
        text(label)
            .font(CAPTION)
            .color(if tint == p.text_secondary {
                p.text_secondary
            } else {
                tint
            })
            .max_w(130.0)
            .truncate(),
    );
    if todo.repeat.is_some() {
        pill = pill.child(icon(Icon::Sync, 11.0, p.text_tertiary));
    }
    if todo.remind_ms.is_some() {
        pill = pill.child(icon(Icon::Bell, 11.0, p.accent));
    }
    pill
}

fn todo_text_is_overdue(due_ms: i64, done: bool, now: i64) -> bool {
    if done {
        return false;
    }
    let Some(due) = Local.timestamp_millis_opt(due_ms).earliest() else {
        return false;
    };
    due.date_naive() < today_local(now)
}

fn add_schedule_button(s: &State, p: &Palette) -> El {
    let value = &s.todo_new_schedule;
    let now = s.now_ms();
    let active = value.due_ms.is_some() || value.repeat.is_some() || value.remind_ms.is_some();
    let open = s
        .todo_schedule
        .as_ref()
        .is_some_and(|ed| ed.target == TodoScheduleTarget::New);
    let label = value
        .due_ms
        .map(|due| due_label(due, false, now))
        .or_else(|| value.repeat.as_ref().map(repeat_short))
        .unwrap_or_else(|| "Schedule".into());
    let tint = if active || open {
        p.accent
    } else {
        p.text_secondary
    };
    let fill = if open || active {
        p.accent_soft
    } else {
        p.panel_hover
    };
    let mut btn = schedule_pill_base(
        "todo-schedule-add".to_string(),
        if active {
            format!("Schedule for the next to-do: {label}")
        } else {
            "Schedule for the next to-do".to_string()
        },
        tint,
        fill,
        p,
    )
    .on_press(|s: &mut State, tx: &mut Tx| s.open_todo_schedule_for(None, tx))
    .child(
        text(label)
            .font(CAPTION)
            .color(tint)
            .max_w(100.0)
            .truncate(),
    );
    if value.repeat.is_some() {
        btn = btn.child(icon(Icon::Sync, 11.0, p.text_tertiary));
    }
    if value.remind_ms.is_some() {
        btn = btn.child(icon(Icon::Bell, 11.0, p.accent));
    }
    btn
}

fn schedule_chip(key: String, label: &str, active: bool, p: &Palette) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .a11y_selected(active)
        .focus_selected(active)
        .focusable(true)
        .focus_on_press()
        .press_on_return()
        .cursor(Cursor::Pointer)
        .h(28.0)
        .px(9.0)
        .center_y()
        .radius(999.0)
        .fill(if active { p.accent_soft } else { p.panel })
        .border(
            1.0,
            if active {
                p.accent.alpha(0.55)
            } else {
                p.border
            },
        )
        .hover_fill(if active { p.accent_soft } else { p.panel_hover })
        .press_fill(p.panel_press)
        .motion(motion::SNAPPY)
        .child(
            text(label)
                .font(CAPTION)
                .color(if active { p.text } else { p.text_secondary }),
        )
}

pub fn todo_schedule_overlay(s: &State, p: &Palette) -> El {
    let Some(ed) = &s.todo_schedule else {
        return el();
    };
    let editing = match ed.target {
        TodoScheduleTarget::New => "New to-do".to_string(),
        TodoScheduleTarget::Todo(id) => s
            .store
            .todo(id)
            .map(|t| {
                if t.title.trim().is_empty() {
                    "To-do".to_string()
                } else {
                    t.title.clone()
                }
            })
            .unwrap_or_else(|| "To-do".to_string()),
    };
    let due_label_text = ed
        .due_date
        .map(format_date_medium)
        .unwrap_or_else(|| "No due date".to_string());
    let now = s.now_ms();
    let today = today_local(now);

    // Calendar grid for the selected month.
    let year = ed.calendar_year;
    let month = ed.calendar_month;
    let first = chrono::NaiveDate::from_ymd_opt(year, month, 1);
    let days_in_month = first
        .and_then(|d| d.checked_add_months(chrono::Months::new(1)))
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(30);
    let lead = first
        .map(|d| d.weekday().num_days_from_monday() as usize)
        .unwrap_or(0);
    let mut calendar = col().key("schedule-calendar").w_full().gap(4.0);
    calendar = calendar
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    icon_button(
                        "schedule-cal-prev",
                        "Previous month",
                        Icon::ChevronLeft,
                        26.0,
                        13.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.todo_schedule_step_month(-1)),
                )
                .child(
                    text(format!("{} {}", month_name(month), year))
                        .key("schedule-cal-label")
                        .font(LABEL)
                        .color(p.text),
                )
                .child(
                    icon_button(
                        "schedule-cal-next",
                        "Next month",
                        Icon::ChevronRight,
                        26.0,
                        13.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.todo_schedule_step_month(1)),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(3.0)
                .children(["M", "T", "W", "T", "F", "S", "S"].map(|d| {
                    el().grow(1.0)
                        .center()
                        .child(text(d).font(CAPTION).color(p.text_tertiary))
                })),
        );
    let mut cell = 0usize;
    let total = lead + days_in_month as usize;
    let weeks = total.div_ceil(7);
    for _ in 0..weeks {
        let mut week = row().w_full().gap(3.0);
        for _ in 0..7 {
            if cell < lead || cell >= total {
                week = week.child(el().grow(1.0).h(30.0));
            } else {
                let day = (cell - lead + 1) as u32;
                let date = chrono::NaiveDate::from_ymd_opt(year, month, day);
                let selected = ed.due_date.is_some() && ed.due_date == date;
                let is_today = date == Some(today);
                let mut day_el = el()
                    .key(format!("schedule-day-{day}"))
                    .role("button")
                    .label(format!("{} {}", month_name(month), day))
                    .a11y_selected(selected)
                    .focus_selected(selected)
                    .focusable(true)
                    .focus_on_press()
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .grow(1.0)
                    .h(30.0)
                    .center_y()
                    .justify_center()
                    .radius(7.0)
                    .fill(if selected {
                        p.accent_soft
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(
                        1.0,
                        if selected {
                            p.accent
                        } else if is_today {
                            p.border_strong
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                    .hover_fill(if selected { p.accent_soft } else { p.subtle })
                    .press_fill(p.panel_press)
                    .motion(motion::SNAPPY)
                    .on_press(move |s: &mut State| s.todo_schedule_pick_day(day))
                    .child(text(day.to_string()).font(CAPTION).color(if selected {
                        p.text
                    } else if is_today {
                        p.accent
                    } else {
                        p.text_secondary
                    }));
                if let Some(date) = date
                    && selected
                {
                    let _ = date;
                    day_el = day_el.border(1.5, p.accent);
                }
                week = week.child(day_el);
            }
            cell += 1;
        }
        calendar = calendar.child(week);
    }

    let date_col = col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    col()
                        .gap(1.0)
                        .child(text("Due date").font(LABEL).color(p.text))
                        .child(
                            text(due_label_text)
                                .key("schedule-due-label")
                                .font(CAPTION)
                                .color(if ed.due_date.is_some() {
                                    p.accent
                                } else {
                                    p.text_tertiary
                                }),
                        ),
                )
                .child(
                    row()
                        .gap(4.0)
                        .center_y()
                        .child(
                            ghost_button("schedule-today", "Today", None, p.accent, p)
                                .on_press(|s: &mut State| s.todo_schedule_quick_date(0)),
                        )
                        .child(
                            ghost_button(
                                "schedule-tomorrow",
                                "Tomorrow",
                                None,
                                p.text_secondary,
                                p,
                            )
                            .on_press(|s: &mut State| s.todo_schedule_quick_date(1)),
                        )
                        .child(
                            ghost_button(
                                "schedule-next-week",
                                "Next week",
                                None,
                                p.text_secondary,
                                p,
                            )
                            .on_press(|s: &mut State| s.todo_schedule_quick_date(7)),
                        ),
                ),
        )
        .child(calendar);

    let time_valid =
        ed.time_buf.text.trim().is_empty() || parse_time_hm(&ed.time_buf.text).is_some();
    let time_field = text_input(&ed.time_buf, BODY_MD)
        .key("schedule-time")
        .label("Due time")
        .placeholder("09:00", p.text_tertiary)
        .color(p.text)
        .fill(p.panel)
        .border(
            1.0,
            if time_valid {
                p.border_strong
            } else {
                p.danger
            },
        )
        .focus_border(p.accent)
        .caret(p.accent, p.accent_soft)
        .invalid(!time_valid)
        .single_line()
        .max_len(5)
        .align_y(Align::Center)
        .h(34.0)
        .px(10.0)
        .radius(8.0)
        .w(110.0)
        .on_edit_opt(|s: &mut State| s.todo_schedule.as_mut().map(|ed| &mut ed.time_buf))
        .on_input_change(|s: &mut State, _tx: &mut Tx| s.sanitize_todo_schedule_time_edit());

    let reminder_options: [(&str, Option<i32>, &str); 5] = [
        ("none", None, "None"),
        ("0", Some(0), "At due time"),
        ("10", Some(10), "10 min before"),
        ("60", Some(60), "1 hour before"),
        ("1440", Some(1440), "1 day before"),
    ];
    let mut reminders = row().w_full().gap(5.0).wrap();
    for (key, value, label) in reminder_options {
        reminders = reminders.child(
            schedule_chip(
                format!("schedule-remind-{key}"),
                label,
                ed.reminder_offset_min == value,
                p,
            )
            .on_press(move |s: &mut State| s.todo_schedule_set_reminder(value)),
        );
    }

    let repeat_options: [(&str, Option<TodoRepeat>, &str); 6] = [
        ("none", None, "None"),
        ("daily", Some(TodoRepeat::Daily), "Daily"),
        ("weekdays", Some(TodoRepeat::Weekdays), "Weekdays"),
        (
            "weekly",
            Some(TodoRepeat::Weekly {
                days: ed.weekly_days,
            }),
            "Weekly",
        ),
        ("monthly", Some(TodoRepeat::Monthly), "Monthly"),
        ("yearly", Some(TodoRepeat::Yearly), "Yearly"),
    ];
    let mut repeats = row().w_full().gap(5.0).wrap();
    for (key, value, label) in repeat_options {
        let active = matches!(
            (&ed.repeat, &value),
            (None, None)
                | (Some(TodoRepeat::Daily), Some(TodoRepeat::Daily))
                | (Some(TodoRepeat::Weekdays), Some(TodoRepeat::Weekdays))
                | (
                    Some(TodoRepeat::Weekly { .. }),
                    Some(TodoRepeat::Weekly { .. })
                )
                | (Some(TodoRepeat::Monthly), Some(TodoRepeat::Monthly))
                | (Some(TodoRepeat::Yearly), Some(TodoRepeat::Yearly))
        );
        repeats = repeats.child(
            schedule_chip(format!("schedule-repeat-{key}"), label, active, p)
                .on_press(move |s: &mut State| s.todo_schedule_set_repeat(value.clone())),
        );
    }

    let weekly = if matches!(ed.repeat, Some(TodoRepeat::Weekly { .. })) {
        let mut days_row = row().w_full().gap(4.0).center_y();
        for (index, label) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
            let idx = index as u8;
            let active = ed.weekly_days & (1 << idx) != 0;
            days_row = days_row.child(
                el().key(format!("schedule-weekday-{index}"))
                    .role("button")
                    .label(format!("Repeat on {label}"))
                    .a11y_selected(active)
                    .focus_selected(active)
                    .focusable(true)
                    .focus_on_press()
                    .press_on_return()
                    .cursor(Cursor::Pointer)
                    .size(30.0, 30.0)
                    .center()
                    .radius(8.0)
                    .fill(if active { p.accent_soft } else { p.panel })
                    .border(
                        1.0,
                        if active {
                            p.accent.alpha(0.55)
                        } else {
                            p.border
                        },
                    )
                    .hover_fill(if active { p.accent_soft } else { p.panel_hover })
                    .motion(motion::SNAPPY)
                    .on_press(move |s: &mut State| s.todo_schedule_toggle_weekday(idx))
                    .child(text(*label).font(CAPTION).color(if active {
                        p.text
                    } else {
                        p.text_secondary
                    })),
            );
        }
        Some(
            col()
                .w_full()
                .gap(5.0)
                .child(text("Repeat on").font(CAPTION).color(p.text_tertiary))
                .child(days_row),
        )
    } else {
        None
    };

    let mut card = col()
        .key("todo-schedule-dialog")
        .role("dialog")
        .label("Schedule to-do")
        .w(430.0)
        .padding(22.0)
        .gap(13.0)
        .radius(18.0)
        .fill(p.canvas)
        .border(1.0, p.border_strong)
        .shadow(20.0, 60.0, p.shadow)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .child(
                    el().size(34.0, 34.0)
                        .center()
                        .radius(9.0)
                        .fill(p.accent_soft)
                        .child(icon(Icon::Calendar, 17.0, p.accent)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .min_w(0.0)
                        .gap(1.0)
                        .child(text("Schedule to-do").font(TITLE_MD).color(p.text))
                        .child(
                            text(editing)
                                .font(CAPTION)
                                .color(p.text_tertiary)
                                .truncate(),
                        ),
                )
                .child(
                    icon_button(
                        "schedule-close",
                        "Close schedule",
                        Icon::Close,
                        28.0,
                        14.0,
                        p.text_secondary,
                        p,
                    )
                    .on_press(|s: &mut State| s.close_todo_schedule()),
                ),
        )
        .child(date_col)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    col().gap(2.0).grow(1.0)
                        .child(text("Time").font(LABEL).color(p.text))
                        .child(
                            text(if time_valid {
                                "Optional — leave blank for 09:00. A reminder needs a time."
                            } else {
                                "Use 24-hour HH:MM, like 09:30."
                            })
                            .key("schedule-time-hint")
                            .font(CAPTION)
                            .color(if time_valid { p.text_tertiary } else { p.danger })
                            .wrap(),
                        ),
                )
                .child(time_field),
        )
        .child(divider(p))
        .child(
            col().w_full().gap(6.0)
                .child(text("Remind me").font(LABEL).color(p.text))
                .child(reminders)
                .child(
                    text("Reminders appear in Sol and as desktop notifications while Sol is running.")
                        .font(CAPTION)
                        .color(p.text_tertiary)
                        .wrap(),
                ),
        )
        .child(
            col().w_full().gap(6.0)
                .child(text("Repeat").font(LABEL).color(p.text))
                .child(repeats),
        );
    if let Some(days) = weekly {
        card = card.child(days);
    }
    if let Some(err) = &ed.error {
        card = card.child(
            text(err.clone())
                .key("schedule-error")
                .role("alert")
                .font(CAPTION)
                .color(p.danger)
                .wrap(),
        );
    }
    card = card.child(divider(p)).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                ghost_button(
                    "schedule-clear",
                    "Clear schedule",
                    Some(Icon::Close),
                    p.text_secondary,
                    p,
                )
                .on_press(|s: &mut State| s.todo_schedule_clear()),
            )
            .child(el().grow(1.0))
            .child(
                button("schedule-cancel", "Cancel", None, false, p)
                    .on_press(|s: &mut State| s.close_todo_schedule()),
            )
            .child(
                button("schedule-save", "Save schedule", None, true, p).on_press(
                    |s: &mut State| {
                        s.save_todo_schedule();
                    },
                ),
            ),
    );

    modal_backdrop("todo-schedule-backdrop", p)
        .on_escape(|s: &mut State, tx: &mut Tx| {
            s.close_todo_schedule();
            tx.instant();
        })
        .on_press(|s: &mut State| s.close_todo_schedule())
        .child(modal_card(card))
}
