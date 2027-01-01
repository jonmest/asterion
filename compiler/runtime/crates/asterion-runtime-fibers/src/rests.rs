//! What clauses have left to do after `resume` (EFF-12).
//!
//! A clause of a `handle` that goes on after `resume` has two parts. The first one runs where the operation
//! happens, as every other clause does, puts the second one into the list of its `handle`, and gives the
//! operation its answer. Once the code of the `handle` ended, the rests run, the last one first, and each gets
//! what the one before it gave: its value, or the stop signal that leaves the `handle`, for which it runs its
//! deferred code. JavaScript keeps its clauses in such a list as well, so both do the same in the same order.
//!
//! No stack of its own is needed for this, because `resume` is called at most once and is no value: nothing can go
//! on with the code twice, or later (EFF-14). Only a `resume` inside of another `handle` runs on a fiber (`fibers`).

use asterion_abi::{RESTS_MARK, STATIC};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{entries, memory, objects};

use crate::calls;
use crate::fibers::{self, Results};

/// How many clauses of one `handle` can wait. The main stack had room for about as many when each of them was a call
/// on it, and a task for a hundredth of that. JavaScript has the same limit (`runtime.js`).
const MOST: usize = 5_000_000;

/// Why a clause cannot wait, which is a panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CannotWait {
    /// As many wait as can.
    TooMany,
    /// A task uses a `handle` around its scope (EFF-58), which the compiler should have refused.
    OutsideTheTask,
}

/// The message of the panic for a task that uses a `handle` around its scope.
pub const OUTSIDE_THE_TASK: &str = "a task used an operation of a `handle` around its scope whose clauses go on after \
    `resume`. Put that `handle` inside the function of the task, or answer with the values of its clauses";

/// The message of the panic for one call too many of an operation such as `Ask.ask`. JavaScript has the same.
#[must_use]
pub fn too_many(operation: &str) -> String {
    format!(
        "`{operation}` was called too often: its clause has code after `resume`, which only runs when the code in the \
        `handle` has ended, and a `handle` allows {MOST} such calls. End the clause with its answer in place of `resume`, and collect \
        the result in a `mut` variable before it: `total += x; x`"
    )
}

/// What a clause has left to do.
struct Rest {
    /// The code, with the objects that it needs.
    closure: u64,
    /// Numbers that it needs.
    numbers: [u64; 2],
}

/// The list of a `handle`. Its first word is its mark, by which its address is told from a token.
#[repr(C)]
struct Rests {
    mark: u64,
    waiting: Vec<Rest>,
    /// Where the code of the `handle` runs.
    owner: Owner,
}

/// Where the code of a `handle` runs: on a fiber, on whichever thread that is, or on a thread itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Fiber(u64),
    Thread(u64),
}

impl Owner {
    fn here() -> Self {
        match fibers::current() {
            0 => Owner::Thread(entries::place()),
            fiber => Owner::Fiber(fiber),
        }
    }

    fn is_here(self) -> bool {
        match self {
            Owner::Fiber(fiber) => fibers::is_running(fiber),
            Owner::Thread(thread) => entries::place() == thread,
        }
    }
}

/// A new list.
#[must_use]
pub fn new() -> u64 {
    let rests = Box::new(Rests {
        mark: RESTS_MARK,
        waiting: Vec::new(),
        owner: Owner::here(),
    });
    memory::address(Box::into_raw(rests))
}

/// Runs the code of a `handle` and then what its clauses have left to do, and gives back the result of the `handle`.
#[must_use]
pub fn run(rests: u64, body: u64, handlers: u64, results: Results) -> Pair {
    let list = memory::pointer::<Rests>(rests);
    let objects = u64::from(results == Results::Objects);
    // SAFETY: `rests` came from `new`, and is not freed before its `handle` ends. Nobody else uses it now.
    unsafe { (*list).mark = RESTS_MARK | objects };
    let mut ended = ended(rests, calls::call(body, handlers, &[]));
    while let Some(rest) = last(rests) {
        let [one, two] = rest.numbers;
        let given = [ended.value, ended.status, one, two];
        ended = calls::call(rest.closure, 0, &given);
        // One that needs no object is a part of the program, and has no count.
        if objects::count(rest.closure) != STATIC {
            objects::release(rest.closure);
        }
    }
    ended
}

/// Takes the rest out of the list that runs next.
fn last(rests: u64) -> Option<Rest> {
    let list = memory::pointer::<Rests>(rests);
    // SAFETY: the list is there until its `handle` ends, and only the code that runs now uses it. The borrow ends
    // before the rest runs, which can put others into the list of another `handle` only.
    let waiting = unsafe { &mut (*list).waiting };
    waiting.pop()
}

/// What the code of a `handle` gave, where a stop with the signal of the `handle` is its result.
fn ended(rests: u64, ended: Pair) -> Pair {
    if ended.status == rests {
        Pair {
            value: ended.value,
            status: 0,
        }
    } else {
        ended
    }
}

/// Puts what a clause has left to do into the list, which keeps the closure.
///
/// # Errors
/// If there is no room for more, or if the code of the `handle` does not run here.
pub fn add(rests: u64, closure: u64, numbers: [u64; 2]) -> Result<(), CannotWait> {
    let list = memory::pointer::<Rests>(rests);
    // SAFETY: the handlers of a `handle`, which know the list, are gone when it is freed. This field never changes.
    if !unsafe { (*list).owner }.is_here() {
        return Err(CannotWait::OutsideTheTask);
    }
    // SAFETY: as above. The code of the `handle` runs here, and it is the only one that uses the list meanwhile.
    let waiting = unsafe { &mut (*list).waiting };
    if waiting.len() >= MOST {
        return Err(CannotWait::TooMany);
    }
    if objects::count(closure) != STATIC {
        objects::retain(closure);
    }
    waiting.push(Rest { closure, numbers });
    Ok(())
}

/// Frees a list after its `handle` ended.
pub fn free(rests: u64) {
    // SAFETY: `rests` came from `Box::into_raw` in `new`, and nothing uses it after this.
    drop(unsafe { Box::from_raw(memory::pointer::<Rests>(rests)) });
}
