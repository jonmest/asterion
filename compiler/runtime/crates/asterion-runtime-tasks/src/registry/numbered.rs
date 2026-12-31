//! Tasks and scopes by their numbers, outside of the lock of the table.
//!
//! Each of the two is in parts with a lock of their own, by the number modulo the parts, so tasks
//! that start and end at the same time on different threads seldom wait for each other, and none
//! waits for the table. A part is locked only to find, add, or take away one entry, or to copy
//! them all: no code takes another lock while it holds a part, so a part can be locked under any
//! other lock.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_panics::failure;

use super::super::cells::Cell;
use super::super::scopes::Scope;
use super::super::{Clock, Id};
use super::table::Table;

/// How many parts each table has.
const PARTS: u64 = 64;

/// A part of a table.
type Part<T> = Mutex<Table<Arc<T>>>;

/// Values of a kind by their numbers, in parts.
struct Numbered<T>([Part<T>; 64]);

impl<T> Numbered<T> {
    const fn new() -> Numbered<T> {
        Numbered([const { Mutex::new(Table::new()) }; 64])
    }

    /// The part that has the number `id`, locked.
    fn part(&self, id: Id) -> MutexGuard<'_, Table<Arc<T>>> {
        let index = usize::try_from(id % PARTS).unwrap_or_default();
        match self.0.get(index) {
            Some(part) => part.lock().unwrap_or_else(PoisonError::into_inner),
            None => failure::panic("a number has no part of the table"),
        }
    }

    fn get(&self, id: Id) -> Option<Arc<T>> {
        self.part(id).get(id).cloned()
    }

    fn add(&self, id: Id, value: Arc<T>) {
        self.part(id).add(id, value);
    }

    fn remove(&self, id: Id) {
        let removed = self.part(id).remove(id);
        // The part is free again when the value goes.
        drop(removed);
    }

    /// Every value that meets the condition, in the order of their numbers.
    fn all(&self, wanted: impl Fn(&T) -> bool) -> Vec<(Id, Arc<T>)> {
        let mut found = Vec::new();
        for part in &self.0 {
            let part = part.lock().unwrap_or_else(PoisonError::into_inner);
            let matching = part.all().filter(|(_, value)| wanted(value));
            found.extend(matching.map(|(id, value)| (id, Arc::clone(value))));
        }
        found.sort_by_key(|(id, _)| *id);
        found
    }
}

static TASKS: Numbered<Cell> = Numbered::new();

static SCOPES: Numbered<Scope> = Numbered::new();

/// The last number given out.
static LAST: AtomicU64 = AtomicU64::new(0);

/// A new number for a scheduler, task, scope, lock, channel, publisher, or turn. Numbers grow, so
/// in a simulation, which runs on one thread, their order is the order in which things were made.
pub(crate) fn next() -> Id {
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// The task with the number, while it runs or an object of the program refers to it.
pub(crate) fn task(id: Id) -> Option<Arc<Cell>> {
    TASKS.get(id)
}

pub(crate) fn add_task(task: &Arc<Cell>) {
    TASKS.add(task.id, Arc::clone(task));
}

pub(crate) fn remove_task(id: Id) {
    TASKS.remove(id);
}

/// The tasks of a scheduler, in the order of their numbers.
pub(crate) fn tasks_of(scheduler: Id) -> Vec<(Id, Arc<Cell>)> {
    TASKS.all(|task| task.scheduler == scheduler)
}

/// The tasks of every scheduler with the clock, in the order of their numbers.
pub(crate) fn all_tasks(clock: Clock) -> Vec<(Id, Arc<Cell>)> {
    TASKS.all(|task| task.clock == clock)
}

/// The scope with the number, until it ended.
pub(crate) fn scope(id: Id) -> Option<Arc<Scope>> {
    SCOPES.get(id)
}

pub(crate) fn add_scope(scope: &Arc<Scope>) {
    SCOPES.add(scope.id, Arc::clone(scope));
}

pub(crate) fn remove_scope(id: Id) {
    SCOPES.remove(id);
}
