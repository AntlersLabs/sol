//! Reminder scheduler helpers for to-dos with due dates.

use crate::model::Todo;

/// Active to-dos whose reminder instant has arrived and was not announced yet.
pub fn due_reminders(todos: &[Todo], now_ms: i64) -> Vec<&Todo> {
    let mut due: Vec<&Todo> = todos
        .iter()
        .filter(|todo| {
            !todo.done
                && todo.remind_ms.is_some_and(|at| at <= now_ms)
                && todo.reminded_for_ms != todo.remind_ms
        })
        .collect();
    due.sort_by_key(|todo| (todo.remind_ms, todo.id));
    due
}

/// Earliest pending reminder instant among active to-dos.
pub fn next_reminder_ms(todos: &[Todo], after_ms: i64) -> Option<i64> {
    todos
        .iter()
        .filter(|todo| {
            !todo.done
                && todo.remind_ms.is_some_and(|at| at > after_ms)
                && todo.reminded_for_ms != todo.remind_ms
        })
        .filter_map(|todo| todo.remind_ms)
        .min()
}

/// Removes pending reminder metadata from a completed to-do.
pub fn clear_on_complete(todo: &mut Todo) {
    todo.remind_ms = None;
    todo.reminded_for_ms = None;
}

pub const SNOOZE_TODO_MS: i64 = 10 * 60 * 1000;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Store, TodoRepeat};

    #[test]
    fn due_next_and_clear_reminders() {
        let mut store = Store::empty();
        let a = store.add_todo("A", 0);
        let b = store.add_todo("B", 0);
        let c = store.add_todo("C", 0);
        store.todo_mut(a).unwrap().remind_ms = Some(1_000);
        store.todo_mut(a).unwrap().due_ms = Some(2_000);
        store.todo_mut(b).unwrap().remind_ms = Some(3_000);
        store.todo_mut(b).unwrap().due_ms = Some(4_000);
        store.todo_mut(c).unwrap().done = true;
        store.todo_mut(c).unwrap().remind_ms = Some(500);

        assert!(due_reminders(&store.todos, 999).is_empty());
        let due = due_reminders(&store.todos, 1_000);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, a);
        assert_eq!(next_reminder_ms(&store.todos, 1_000), Some(3_000));
        assert_eq!(next_reminder_ms(&store.todos, 3_000), None);
        store.todo_mut(a).unwrap().reminded_for_ms = Some(1_000);
        assert!(due_reminders(&store.todos, 2_000).is_empty());
        store.todo_mut(a).unwrap().remind_ms = Some(2_000);
        assert_eq!(due_reminders(&store.todos, 2_000).len(), 1);

        let mut todo = store.todo(a).unwrap().clone();
        todo.due_ms = Some(10);
        todo.repeat = Some(TodoRepeat::Daily);
        clear_on_complete(&mut todo);
        assert!(todo.remind_ms.is_none());
        assert!(todo.reminded_for_ms.is_none());
    }
}
