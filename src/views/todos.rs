//! To-dos: priority, sorting (priority or manual), quick add, inline editing, and Active /
//! Completed lists where completing a to-do fades it out of Active and into Completed.

use rune::tok::motion;
use rune::{
    Align, Cursor, Curve, Easing, El, Key, KeyEvent, ScrollSpec, Transition, Tx, col, el, row,
    text, text_input,
};

use crate::app::State;
use crate::icons::{Icon, icon};
use crate::model::{Todo, TodoFilter, TodoSort};
use crate::theme::*;
use crate::widgets::*;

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
            button("todo-new", "New to-do", Some(Icon::Plus), true, p).on_press(
                |s: &mut State, tx: &mut Tx| {
                    s.todo_filter = TodoFilter::Active;
                    tx.focus("todo-input", false);
                },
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
            text(format!("{pct}%"))
                .key("todo-progress-pct")
                .font(LABEL)
                .color(if done > 0 {
                    p.text_secondary
                } else {
                    p.text_tertiary
                })
                .w(40.0)
                .align(Align::End),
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
    let row_count = todos.len();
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
        for (index, todo) in todos.into_iter().enumerate() {
            list = list.child(todo_row(s, todo, index, row_count, manual, p));
        }
    }

    let page = col()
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
            compact_icon_button(format!("todo-edit-btn-{id}"), "Edit to-do", Icon::Edit, p)
                .on_press(move |s: &mut State, tx: &mut Tx| s.begin_todo_edit(id, tx)),
        )
        .child(
            compact_icon_button(format!("todo-delete-{id}"), "Delete to-do", Icon::Trash, p)
                .on_press(move |s: &mut State| s.delete_todo(id)),
        );
    item
}
