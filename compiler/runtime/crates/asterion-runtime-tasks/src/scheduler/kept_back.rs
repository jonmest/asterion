//! The task that a busy thread runs next. A thread keeps it back only while no other one is free. If a
//! thread becomes free meanwhile and the task still waits after a moment, because the one before it
//! calculates, it goes to the free one. Most wait for much less, and stay where what they need is in the
//! cache.

use std::mem;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::super::cells::Cell;
use super::threads::tokio;

/// The place for the task of one thread, on a line of the cache of its own.
#[repr(align(128))]
#[derive(Default)]
pub(super) struct Place {
    /// Which task of this place is there, counted from 1, or 0 if none is. A thread that looks into all
    /// places reads only this.
    number: AtomicU64,
    task: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    cell: Option<Arc<Cell>>,
    /// How many tasks were kept here.
    count: u64,
}

/// A place for each thread of Tokio that runs tasks.
static PLACES: OnceLock<Box<[Place]>> = OnceLock::new();

/// How many threads have asked for their place.
static THREADS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// The place of this thread, which is one of those that run tasks. `None` if all are given away.
    static OWN: Option<&'static Place> = next_place();
}

fn next_place() -> Option<&'static Place> {
    let places = PLACES.get_or_init(|| {
        let count = tokio().metrics().num_workers();
        (0..count).map(|_| Place::default()).collect()
    });
    places.get(THREADS.fetch_add(1, Ordering::Relaxed))
}

/// The place of this thread, if it runs tasks.
pub(super) fn of_this_thread() -> Option<&'static Place> {
    OWN.with(|place| *place)
}

/// The task that is in each place now, by its number, or 0.
pub(super) fn numbers() -> Vec<u64> {
    let places = PLACES.get().into_iter().flatten();
    places.map(Place::number).collect()
}

/// Whether some thread keeps a task back.
pub(super) fn is_any() -> bool {
    let mut places = PLACES.get().into_iter().flatten();
    places.any(|place| place.number() != 0)
}

/// Takes the tasks that are still in their places since `numbers` was called.
pub(super) fn take_old(before: &[u64]) -> Vec<Arc<Cell>> {
    let places = PLACES.get().into_iter().flatten().zip(before);
    let old = places.filter(|(place, number)| **number != 0 && place.number() == **number);
    old.filter_map(|(place, _)| place.take()).collect()
}

impl Place {
    fn number(&self) -> u64 {
        self.number.load(Ordering::SeqCst)
    }

    /// Keeps a task back, or gives it back if there is one already.
    pub(super) fn put(&self, cell: Arc<Cell>) -> Result<(), Arc<Cell>> {
        let mut kept = self.task.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.cell.is_some() {
            return Err(cell);
        }
        kept.cell = Some(cell);
        kept.count += 1;
        // All threads see this and the count of idle threads change in the same order: either the one that
        // keeps the task sees that another is free, or that one sees the task.
        self.number.store(kept.count, Ordering::SeqCst);
        Ok(())
    }

    /// Takes the task, if there is one.
    pub(super) fn take(&self) -> Option<Arc<Cell>> {
        if self.number.load(Ordering::Relaxed) == 0 {
            return None;
        }
        let mut kept = self.task.lock().unwrap_or_else(PoisonError::into_inner);
        self.number.store(0, Ordering::SeqCst);
        mem::take(&mut kept.cell)
    }
}
