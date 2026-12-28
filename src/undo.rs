//! Bounded in-memory undo/redo history for local store mutations.
//!
//! Each entry remembers only the records that actually changed (with their positions), so undo
//! restores a precise change without touching unrelated records or settings. Text edits are
//! coalesced by the app before being handed to [`UndoStack::record`].

use crate::model::{Alarm, CalendarEvent, Group, Note, Store, Todo};

const MAX_ENTRIES: usize = 80;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoreSlice {
    notes: Vec<(usize, Note)>,
    todos: Vec<(usize, Todo)>,
    alarms: Vec<(usize, Alarm)>,
    groups: Vec<(usize, Group)>,
    todo_groups: Vec<(usize, Group)>,
    alarm_groups: Vec<(usize, Group)>,
    events: Vec<(usize, CalendarEvent)>,
}

impl StoreSlice {
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
            && self.todos.is_empty()
            && self.alarms.is_empty()
            && self.groups.is_empty()
            && self.todo_groups.is_empty()
            && self.alarm_groups.is_empty()
            && self.events.is_empty()
    }

    /// Computes the changed items (before positions and after positions) across all record kinds.
    pub fn diff(before: &Store, after: &Store) -> (StoreSlice, StoreSlice) {
        let mut b = StoreSlice::default();
        let mut a = StoreSlice::default();
        (b.notes, a.notes) = diff_vec(&before.notes, &after.notes, |n| n.id);
        (b.todos, a.todos) = diff_vec(&before.todos, &after.todos, |t| t.id);
        (b.alarms, a.alarms) = diff_vec(&before.alarms, &after.alarms, |x| x.id);
        (b.groups, a.groups) = diff_vec(&before.groups, &after.groups, |g| g.id);
        (b.todo_groups, a.todo_groups) =
            diff_vec(&before.todo_groups, &after.todo_groups, |g| g.id);
        (b.alarm_groups, a.alarm_groups) =
            diff_vec(&before.alarm_groups, &after.alarm_groups, |g| g.id);
        (b.events, a.events) = diff_vec(&before.events, &after.events, |e| e.id);
        (b, a)
    }

    pub fn apply(&self, store: &mut Store) {
        apply_vec(&mut store.notes, &self.notes, &[], |n| n.id);
        apply_vec(&mut store.todos, &self.todos, &[], |t| t.id);
        apply_vec(&mut store.alarms, &self.alarms, &[], |a| a.id);
        apply_vec(&mut store.groups, &self.groups, &[], |g| g.id);
        apply_vec(&mut store.todo_groups, &self.todo_groups, &[], |g| g.id);
        apply_vec(&mut store.alarm_groups, &self.alarm_groups, &[], |g| g.id);
        apply_vec(&mut store.events, &self.events, &[], |e| e.id);
    }

    /// Restores this slice while also removing ids that only exist on the opposite side.
    fn apply_replacing(&self, other: &StoreSlice, store: &mut Store) {
        apply_vec(&mut store.notes, &self.notes, &other.notes, |n| n.id);
        apply_vec(&mut store.todos, &self.todos, &other.todos, |t| t.id);
        apply_vec(&mut store.alarms, &self.alarms, &other.alarms, |a| a.id);
        apply_vec(&mut store.groups, &self.groups, &other.groups, |g| g.id);
        apply_vec(
            &mut store.todo_groups,
            &self.todo_groups,
            &other.todo_groups,
            |g| g.id,
        );
        apply_vec(
            &mut store.alarm_groups,
            &self.alarm_groups,
            &other.alarm_groups,
            |g| g.id,
        );
        apply_vec(&mut store.events, &self.events, &other.events, |e| e.id);
    }
}

type IndexedPair<T> = (Vec<(usize, T)>, Vec<(usize, T)>);

fn diff_vec<T: Clone + PartialEq>(
    before: &[T],
    after: &[T],
    id_of: impl Fn(&T) -> u64 + Copy,
) -> IndexedPair<T> {
    let mut b = Vec::new();
    let mut a = Vec::new();
    for (index, item) in before.iter().enumerate() {
        let id = id_of(item);
        match after.iter().enumerate().find(|(_, x)| id_of(x) == id) {
            Some((ai, after_item)) => {
                if after_item != item {
                    b.push((index, item.clone()));
                    a.push((ai, after_item.clone()));
                }
            }
            None => b.push((index, item.clone())),
        }
    }
    for (index, item) in after.iter().enumerate() {
        let id = id_of(item);
        if !before.iter().any(|x| id_of(x) == id) {
            a.push((index, item.clone()));
        }
    }
    (b, a)
}

fn apply_vec<T: Clone>(
    store: &mut Vec<T>,
    items: &[(usize, T)],
    other: &[(usize, T)],
    id_of: impl Fn(&T) -> u64,
) {
    if items.is_empty() && other.is_empty() {
        return;
    }
    let touched: Vec<u64> = items
        .iter()
        .chain(other.iter())
        .map(|(_, item)| id_of(item))
        .collect();
    store.retain(|item| !touched.contains(&id_of(item)));
    let mut sorted: Vec<&(usize, T)> = items.iter().collect();
    sorted.sort_by_key(|(index, _)| *index);
    for (index, item) in sorted {
        let pos = (*index).min(store.len());
        store.insert(pos, item.clone());
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoEntry {
    pub label: String,
    pub before: StoreSlice,
    pub after: StoreSlice,
}

#[derive(Clone, Debug, Default)]
pub struct UndoStack {
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
}

impl UndoStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    /// Records the change between two full store snapshots. Returns true when something changed.
    pub fn record(&mut self, label: impl Into<String>, before: &Store, after: &Store) -> bool {
        let (b, a) = StoreSlice::diff(before, after);
        if b.is_empty() && a.is_empty() {
            return false;
        }
        self.undo.push(UndoEntry {
            label: label.into(),
            before: b,
            after: a,
        });
        if self.undo.len() > MAX_ENTRIES {
            self.undo.remove(0);
        }
        self.redo.clear();
        true
    }

    pub fn undo(&mut self, store: &mut Store) -> Option<String> {
        let entry = self.undo.pop()?;
        entry.before.apply_replacing(&entry.after, store);
        let label = entry.label.clone();
        self.redo.push(entry);
        Some(label)
    }

    pub fn redo(&mut self, store: &mut Store) -> Option<String> {
        let entry = self.redo.pop()?;
        entry.after.apply_replacing(&entry.before, store);
        let label = entry.label.clone();
        self.undo.push(entry);
        Some(label)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Priority, Store};

    #[test]
    fn undo_redo_restores_text_create_delete_and_reorders() {
        let mut store = Store::empty();
        let a = store.add_note(1, "A", "one");
        let b = store.add_note(2, "B", "two");
        let mut stack = UndoStack::new();

        let before = store.clone();
        store.note_mut(a).unwrap().body = "changed".into();
        assert!(stack.record("edit", &before, &store));
        let after_edit = store.clone();

        let before = store.clone();
        store.delete_note(b);
        assert!(stack.record("delete", &before, &store));

        let before = store.clone();
        let c = store.add_note(0, "C", "three");
        assert!(stack.record("add", &before, &store));

        let before = store.clone();
        store.reorder_note_relative(c, a, false);
        assert!(stack.record("move", &before, &store));
        assert_eq!(store.notes_in_sidebar_order()[0].id, c);

        assert_eq!(stack.undo(&mut store).as_deref(), Some("move"));
        assert_eq!(
            store
                .notes_in_sidebar_order()
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            vec![a, c]
        );
        assert_eq!(stack.undo(&mut store).as_deref(), Some("add"));
        assert!(store.note(c).is_none());
        assert_eq!(stack.undo(&mut store).as_deref(), Some("delete"));
        assert!(store.note(b).is_some());
        assert_eq!(stack.undo(&mut store).as_deref(), Some("edit"));
        assert_eq!(store.note(a).unwrap().body, "one");
        assert!(!stack.can_undo());

        assert_eq!(stack.redo(&mut store).as_deref(), Some("edit"));
        assert_eq!(store.note(a).unwrap().body, "changed");
        assert_eq!(store.notes, after_edit.notes);
        assert_eq!(store.todos, after_edit.todos);
        assert_eq!(stack.redo(&mut store).as_deref(), Some("delete"));
        assert!(store.note(b).is_none());
        assert_eq!(stack.redo(&mut store).as_deref(), Some("add"));
        assert!(store.note(c).is_some());
        assert_eq!(stack.redo(&mut store).as_deref(), Some("move"));
        assert_eq!(store.notes_in_sidebar_order()[0].id, c);

        let before = store.clone();
        let todo = store.add_todo("task", 5);
        store.cycle_todo_priority(todo);
        assert!(stack.record("todo", &before, &store));
        assert!(!stack.can_redo());
        let same = store.clone();
        assert!(!stack.record("noop", &same, &store));
    }

    #[test]
    fn store_slice_handles_todo_spawn_and_trash_restore() {
        let mut store = Store::empty();
        let id = store.add_todo_with_priority("repeat", Priority::High, 100);
        {
            let todo = store.todo_mut(id).unwrap();
            todo.due_ms = Some(1_000_000);
            todo.repeat = Some(crate::model::TodoRepeat::Daily);
            todo.reminder_offset_min = Some(10);
            todo.remind_ms = Some(1_000_000 - 600_000);
        }
        let mut stack = UndoStack::new();
        let before = store.clone();
        let spawned = store.set_todo_done(id, true, 2_000_000).unwrap();
        assert!(stack.record("complete", &before, &store));
        assert_eq!(store.todos.len(), 2);
        stack.undo(&mut store);
        assert_eq!(store.todos.len(), 1);
        assert!(!store.todo(id).unwrap().done);
        assert_eq!(store.todo(id).unwrap().due_ms, Some(1_000_000));
        stack.redo(&mut store);
        assert!(store.todo(spawned).is_some());
        assert!(store.todo(id).unwrap().done);
        assert!(store.todo(spawned).unwrap().due_ms.unwrap() > 1_000_000);

        let note_id = store.add_note(2, "Page", "body");
        let before = store.clone();
        store.trash_note(note_id, 3_000_000, Some("Jane"));
        assert!(stack.record("trash", &before, &store));
        assert!(store.note(note_id).unwrap().is_trashed());
        stack.undo(&mut store);
        assert!(!store.note(note_id).unwrap().is_trashed());
        stack.redo(&mut store);
        assert!(store.note(note_id).unwrap().is_trashed());
    }
}
