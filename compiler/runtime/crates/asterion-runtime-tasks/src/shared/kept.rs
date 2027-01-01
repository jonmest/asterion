//! What the runtime library keeps with a task, for it and the tasks that it starts: the request
//! that the task of a web server answers (PRG-19).
//!
//! Each task has a place for it, under its own lock, and points at the nearest task above it that
//! kept something when it was made, so finding it takes no lock of the whole program. A value that
//! a task keeps is marked shared only once that task starts another task, which may run on another
//! thread: until then its counts change without atomic operations.

use std::mem;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_objects::objects;

use super::super::cells::{Cell, KEEPS, STARTED_OTHERS};
use super::super::running::{look, running_cell};

/// What a task of a server answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answers {
    /// A request of HTTP. The object is its `Asked`.
    Request,
    /// A call of gRPC with its number. The object is the text with its method.
    Call(u64),
}

/// What a task keeps: an object, which the caller holds a reference to, with the handlers around it,
/// and a mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kept {
    /// What the task does, which says what the object is.
    pub answers: Answers,
    /// The object.
    pub value: u64,
    /// The handlers that the code gets which the value is kept for: those from outside of it.
    pub handlers: u64,
    /// A mark that the caller sets and reads, such as whether a request was answered in parts.
    pub flag: bool,
}

/// What a task keeps, and whether it started a task that may run on another thread and look at it.
/// The place is a box, so that a task that keeps nothing has a small `Keeping`.
#[derive(Debug, Default)]
pub(crate) struct Keeping {
    place: Option<Box<Place>>,
    started_others: bool,
}

/// What a task keeps, and whether its value is shared.
#[derive(Debug, Clone, Copy)]
struct Place {
    kept: Kept,
    shared: bool,
}

/// What code outside of tasks keeps.
static OUTSIDE: Mutex<Option<Kept>> = Mutex::new(None);

/// Gives the task that runs `kept`, or takes what it keeps away with `None`, and gives back what
/// it kept before. Outside of tasks, the program keeps one.
pub fn keep(kept: Option<Kept>) -> Option<Kept> {
    let Some(cell) = running_cell() else {
        let mut outside = OUTSIDE.lock().unwrap_or_else(PoisonError::into_inner);
        return mem::replace(&mut *outside, kept);
    };
    if kept.is_some() {
        let _ = cell.keeps.fetch_or(KEEPS, Ordering::Relaxed);
    } else {
        let _ = cell.keeps.fetch_and(!KEEPS, Ordering::Relaxed);
    }
    let keeping = &mut cell.hot().kept;
    // A task that started others may have tasks that look here from other threads.
    let shared = keeping.started_others;
    if let (true, Some(kept)) = (shared, kept) {
        objects::share(kept.value);
    }
    let place = kept.map(|kept| Box::new(Place { kept, shared }));
    mem::replace(&mut keeping.place, place).map(|before| before.kept)
}

/// The value that the task that runs keeps, or else the nearest task above it, if `take` agrees
/// to give it; `take` may change the mark.
pub fn find_kept(take: impl FnOnce(&mut Kept) -> bool) -> Option<u64> {
    let Some(mut cell) = running_cell() else {
        let mut outside = OUTSIDE.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = outside.as_mut()?;
        return take(kept).then_some(kept.value);
    };
    loop {
        {
            let mut hot = cell.hot();
            if let Some(place) = &mut hot.kept.place {
                return take(&mut place.kept).then_some(place.kept.value);
            }
        }
        cell = Arc::clone(cell.kept_by.as_ref()?);
    }
}

/// The task that a new task made now on this thread looks at for what is kept: the task that
/// runs, if it keeps something, or else the one that it looks at.
pub(crate) fn kept_by_new() -> Option<Arc<Cell>> {
    look(|running| {
        let cell = &running?.cell;
        if cell.keeps.load(Ordering::Relaxed) & KEEPS != 0 {
            return Some(Arc::clone(cell));
        }
        cell.kept_by.clone()
    })
}

/// A task that may run on another thread starts below `task`: what the tasks above it keep is
/// shared from now on. Only the task that keeps a value, or the body of a scope on its fiber,
/// starts tasks below it, so nothing changes its counts meanwhile.
pub(crate) fn spread(task: &Cell) {
    let mut above = task.kept_by.clone();
    while let Some(cell) = above.take() {
        // Once a task below it started, this task and all above it are shared already.
        if cell.keeps.load(Ordering::Acquire) & STARTED_OTHERS != 0 {
            break;
        }
        {
            let mut hot = cell.hot();
            let keeping = &mut hot.kept;
            if !keeping.started_others {
                keeping.started_others = true;
                if let Some(place) = &mut keeping.place
                    && !place.shared
                {
                    objects::share(place.kept.value);
                    place.shared = true;
                }
                let _ = cell
                    .keeps
                    .fetch_or(STARTED_OTHERS, Ordering::Release);
            }
        }
        above.clone_from(&cell.kept_by);
    }
}

#[cfg(test)]
mod tests {
    use std::mem;
    use std::sync::{Arc, Mutex, PoisonError};

    use asterion_abi::Kind;
    use asterion_runtime_fibers::fibers::{Caught, Results};
    use asterion_runtime_fibers::frames::Frame;
    use asterion_runtime_objects::objects;
    use asterion_runtime_objects::pair::Pair;

    use super::super::super::cells::{Cell, NewTask};
    use super::super::super::running::running_cell;
    use super::super::super::scheduler::run;
    use super::super::super::scopes::Code;
    use super::super::super::{Clock, registry};
    use super::{Answers, Kept, find_kept, keep, spread};

    /// Runs `body` as the first task of a scheduler of `main`, and gives back what it gave.
    fn in_main(body: impl FnOnce() -> Vec<String> + Send + 'static) -> Vec<String> {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let into = Arc::clone(&kept);
        let ended = run(
            Clock::Real,
            Frame::here(),
            Box::new(move || {
                *into.lock().unwrap_or_else(PoisonError::into_inner) = body();
                Pair {
                    value: 0,
                    status: 0,
                }
            }),
        );
        assert_eq!(ended.status, 0);
        kept.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// A task made below the task that runs, as `spawn` makes one, which does not start.
    fn made_below() -> Option<Arc<Cell>> {
        let running = running_cell()?;
        let new = NewTask {
            scope: None,
            number: 0,
            code: Code::Ended,
            results: Results::Numbers,
            caught: Caught::No,
            held: false,
        };
        Some(Cell::new(registry::next(), &running.origin(), new))
    }

    // [PRG-19]
    #[test]
    fn a_kept_value_is_found_and_shared_only_once_a_task_starts_below() {
        let shown = in_main(|| {
            let value = objects::new_array(0, Kind::Objects);
            let none = keep(Some(Kept {
                answers: Answers::Request,
                value,
                handlers: 0,
                flag: false,
            }));
            let found = find_kept(|_| true) == Some(value);
            let answering = |kept: &mut Kept| !mem::replace(&mut kept.flag, true);
            let first = find_kept(answering).is_some();
            let second = find_kept(answering).is_some();
            let alone = objects::count(value) > 0;
            let below = made_below();
            let points_here = below
                .as_ref()
                .and_then(|cell| cell.kept_by.as_ref())
                .zip(running_cell())
                .is_some_and(|(by, running)| Arc::ptr_eq(by, &running));
            if let Some(cell) = &below {
                spread(cell);
            }
            let shared = objects::count(value) < 0;
            let before = keep(None);
            objects::release(value);
            vec![format!(
                "{none:?} {found} {first} {second} {alone} {points_here} {shared} {}",
                before.is_some_and(|before| before.flag && before.value == value)
            )]
        });
        assert_eq!(shown, ["None true true false true true true true"]);
    }

    // [PRG-19]
    #[test]
    fn a_kept_value_is_shared_again_after_a_task_started_below() {
        let shown = in_main(|| {
            let first = objects::new_array(0, Kind::Objects);
            keep(Some(Kept {
                answers: Answers::Request,
                value: first,
                handlers: 0,
                flag: false,
            }));
            let below = made_below();
            if let Some(cell) = &below {
                spread(cell);
            }
            let first_shared = objects::count(first) < 0;
            let before = keep(None);
            objects::release(first);
            let second = objects::new_array(0, Kind::Objects);
            keep(Some(Kept {
                answers: Answers::Request,
                value: second,
                handlers: 0,
                flag: false,
            }));
            let second_shared = objects::count(second) < 0;
            let below = made_below();
            if let Some(cell) = &below {
                spread(cell);
            }
            let still_shared = objects::count(second) < 0;
            let after = keep(None);
            objects::release(second);
            vec![format!(
                "{first_shared} {second_shared} {still_shared} {} {}",
                before.is_some_and(|before| before.value == first),
                after.is_some_and(|after| after.value == second)
            )]
        });
        assert_eq!(shown, ["true true true true true"]);
    }

    // [PRG-19]
    #[test]
    fn outside_of_tasks_the_program_keeps_one_value() {
        let value = objects::new_array(0, Kind::Objects);
        assert_eq!(
            keep(Some(Kept {
                answers: Answers::Request,
                value,
                handlers: 0,
                flag: false
            })),
            None
        );
        assert_eq!(find_kept(|_| true), Some(value));
        assert_eq!(
            keep(None),
            Some(Kept {
                answers: Answers::Request,
                value,
                handlers: 0,
                flag: false
            })
        );
        assert_eq!(find_kept(|_| true), None);
        objects::release(value);
    }
}
