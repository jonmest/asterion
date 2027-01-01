//! The code of a `handle` whose clauses go on after `resume` runs on a stack of its own, a *fiber*
//! (EFF-12). An operation of such a `handle` puts the fiber aside and gives the call of its clause
//! to the code that runs the fiber, on the stack of the `handle`. `resume` in the clause goes on
//! with the fiber until the code of the `handle` ends or another operation puts it aside again, so
//! the clause gets the result of the rest of the code.
//!
//! An operation of a `handle` further out, while an inner fiber runs, is passed out from fiber to
//! fiber until it reaches its own. A clause that ends without `resume` stops the code of the fiber:
//! the operation that waits gets the fiber itself as its stop signal, which no `handle` catches, so
//! the code ends the way a stop signal ends it, and deferred code runs (ARC-26).
//!
//! A panic inside `catch_panic` leaves the code of a fiber as a stop signal does, but runs no
//! deferred code (MODE-26): a clause that panics stops the code that waits with a panic that has no
//! message, which `catch_panic` passes on (decision 0029). In a request, deferred code runs (PRG-100).
//!
//! A task runs on a fiber too (EFF-21). When it waits, its fiber is put aside, and so is every
//! fiber of a `handle` inside of it, until the scheduler of the task goes on with it. A panic that
//! ends the program puts them aside for good (`leave_task`), so that other tasks can run deferred
//! code on this thread before the program ends (EFF-35).

use std::cell::RefCell;
use std::mem;
use std::ops::Range;
use std::ptr;

use asterion_abi::{FIBER_MARK, PANICKED};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{entries, memory, objects, upward};
use corosensei::stack::Stack;
use corosensei::{Coroutine, CoroutineResult, Yielder};

use crate::asleep::Asleep;
use crate::fiber_stack::{self, FiberStack};
use crate::frames::{self, Frame};
use crate::{calls, stack};

/// The size of the stack of a fiber. Only the pages that it uses take memory.
const STACK_SIZE: usize = 8 << 20;

/// Why a fiber was put aside.
enum Aside {
    /// An operation of its own `handle`, with the call of its clause: a closure that takes no
    /// arguments.
    Own(u64),
    /// An operation of the `handle` of another fiber further out, and the call of its clause.
    Passed {
        /// The fiber of that `handle`.
        target: u64,
        /// The call of the clause.
        request: u64,
    },
    /// A task waits, for the scheduler with this number.
    Wait(u64),
    /// The task panicked, and nothing goes on with it.
    Panicked,
}

/// How far a task got when it stopped running.
pub enum Step {
    /// Its code ended, with this result.
    Ended(Pair),
    /// It waits, for the scheduler with this number.
    Waits(u64),
    /// It panicked, which ends the program, and was left where it was. Its fiber is never freed.
    Panicked,
}

/// The code of a fiber, which gets the answer of an operation when it goes on.
type Code = Coroutine<Pair, Aside, Pair, FiberStack>;

/// A fiber. Its first word is the mark of fibers, which tells its address from a token.
#[repr(C)]
pub(crate) struct Fiber {
    mark: u64,
    /// Its code, from the start of its `handle` on.
    code: Option<Code>,
    /// What puts its code aside, while the code is started.
    yielder: *const Yielder<Pair, Aside>,
    /// While a clause stops its code: the result that the clause gave.
    stopping: Option<Pair>,
    /// Its stack: from the lowest usable address, below which its guard area is, to the highest.
    stack: Range<usize>,
    /// Where it waits, for a list of what every task does.
    pub(crate) asleep: Asleep,
    /// What the results of its `handle` are.
    results: Results,
    /// Whose code it runs.
    runs: Runs,
    /// For a task: what a panic of it ends. If not the program, it unwinds to the scope of the task.
    caught: Caught,
}

/// Whose code a fiber runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Runs {
    Handle,
    Task,
}

impl Fiber {
    /// The addresses of its stack.
    pub(crate) fn stack(&self) -> Range<usize> {
        self.stack.clone()
    }
}

/// What a panic of the code of a task ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Caught {
    /// The program.
    No,
    /// The request that the task answers, or that its scope was opened in (PRG-100).
    Request,
    /// The call of `catch_panic` that its scope was opened in (MOD-30).
    Test,
}

/// What the results of a `handle` are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Results {
    /// Numbers, or nothing that counts references.
    Numbers,
    /// Objects.
    Objects,
}

thread_local! {
    /// The fibers whose code runs, the innermost last.
    static RUNNING: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// A new fiber, whose code has not started.
#[must_use]
pub fn new() -> u64 {
    let fiber = Box::new(Fiber {
        mark: FIBER_MARK,
        code: None,
        yielder: ptr::null(),
        stopping: None,
        stack: 0..0,
        asleep: Asleep::default(),
        results: Results::Numbers,
        runs: Runs::Handle,
        caught: Caught::No,
    });
    memory::address(Box::into_raw(fiber))
}

/// Starts the code of a fiber: the closure `body`, with `handlers`, which the fiber keeps until
/// its code ends. Gives back the result of the `handle`.
#[must_use]
pub fn start(fiber: u64, body: u64, handlers: u64, results: Results) -> Pair {
    objects::retain(body);
    objects::retain(handlers);
    let stack = FiberStack::new(STACK_SIZE)
        .unwrap_or_else(|error| upward::panic(&fiber_stack::why_there_is_none(&error)));
    let range = stack.limit().get()..stack.base().get();
    let code = Coroutine::with_stack(stack, move |yielder: &Yielder<Pair, Aside>, _: Pair| {
        // SAFETY: the fiber lives until `free`, which comes after its code ended; the yielder
        // lives as long as the code runs, which is as long as it is used.
        unsafe { (*memory::pointer::<Fiber>(fiber)).yielder = ptr::from_ref(yielder) };
        let ended = calls::call(body, handlers, &[]);
        objects::release(body);
        objects::release(handlers);
        ended
    });
    // SAFETY: `fiber` came from `new`, and is not freed before its `handle` ends.
    unsafe { (*memory::pointer::<Fiber>(fiber)).code = Some(code) };
    // SAFETY: as above.
    unsafe { (*memory::pointer::<Fiber>(fiber)).stack = range };
    // SAFETY: as above.
    unsafe { (*memory::pointer::<Fiber>(fiber)).results = results };
    drive(
        fiber,
        Pair {
            value: 0,
            status: 0,
        },
    )
}

/// A new fiber for a task, which runs `code`. For a panic, its calls lead on to `opener`, the code
/// that waits until the task ends.
#[must_use]
pub fn task(code: Box<dyn FnOnce() -> Pair>, caught: Caught, opener: Frame) -> u64 {
    let fiber = new();
    // SAFETY: `fiber` was just made, and its code has not started.
    unsafe { (*memory::pointer::<Fiber>(fiber)).caught = caught };
    // SAFETY: as above.
    unsafe { (*memory::pointer::<Fiber>(fiber)).runs = Runs::Task };
    let stack = FiberStack::new(STACK_SIZE)
        .unwrap_or_else(|error| upward::panic(&fiber_stack::why_there_is_none(&error)));
    let range = stack.limit().get()..stack.base().get();
    let code = Coroutine::with_stack(stack, move |yielder: &Yielder<Pair, Aside>, _: Pair| {
        // SAFETY: as in `start`.
        unsafe { (*memory::pointer::<Fiber>(fiber)).yielder = ptr::from_ref(yielder) };
        // Until the code of the program runs, a signal finds the call that waits for the task.
        entries::note(opener.noted());
        frames::linked(opener, code)
    });
    // SAFETY: `fiber` was just made, and its code has not started.
    unsafe { (*memory::pointer::<Fiber>(fiber)).code = Some(code) };
    // SAFETY: as above.
    unsafe { (*memory::pointer::<Fiber>(fiber)).stack = range };
    fiber
}

/// Why a task of `main` cannot use an operation of a `handle` around its scope whose clauses go on
/// after `resume`: the code of that `handle` waits on another thread.
const OUTSIDE_THE_TASK: &str = "a task used an effect whose `handle` has code after `resume`, \
                                which a task cannot do. Put that `handle` inside the function of \
                                the task, or answer with the values of its clauses";

/// Goes on with the code of a task with an answer, until it ends or waits. An operation of a
/// `handle` around the scheduler goes out to its fiber on the way.
#[must_use]
pub fn step(fiber: u64, answer: Pair) -> Step {
    let mut answer = answer;
    loop {
        match resume(fiber, answer) {
            CoroutineResult::Return(ended) => return Step::Ended(ended),
            CoroutineResult::Yield(Aside::Wait(scheduler)) => return Step::Waits(scheduler),
            CoroutineResult::Yield(Aside::Panicked) => return Step::Panicked,
            CoroutineResult::Yield(Aside::Passed { target, request }) => {
                if innermost().is_none() {
                    upward::panic(OUTSIDE_THE_TASK);
                }
                answer = put_aside(target, request);
            }
            CoroutineResult::Yield(Aside::Own(_)) => {
                upward::panic("an operation of a `handle` that has ended")
            }
        }
    }
}

/// In the code of a task: puts the fibers of the task aside until the scheduler with the number
/// goes on with it, and gives back the answer. `inner` is the fiber that the code runs and that
/// waits, or 0 if the code waits itself. `None` if no fiber runs.
#[must_use]
pub fn wait(scheduler: u64, inner: u64) -> Option<Pair> {
    let current = memory::pointer::<Fiber>(innermost()?);
    // SAFETY: a running fiber is alive, and its yielder was set when its code started.
    let yielder = unsafe { (*current).yielder };
    // SAFETY: as above; the field only changes with atomic operations.
    let asleep = unsafe { &(*current).asleep };
    asleep.begin(Frame::here(), inner);
    // SAFETY: the yielder belongs to the code that runs now, the innermost fiber.
    let answer = entries::keeping(|| unsafe { (*yielder).suspend(Aside::Wait(scheduler)) });
    asleep.end();
    Some(answer)
}

/// Whether a task runs on this thread.
#[must_use]
#[inline(never)]
pub fn runs_task() -> bool {
    RUNNING.with_borrow(|running| {
        running.iter().any(|fiber| {
            // SAFETY: a running fiber is alive.
            unsafe { (*memory::pointer::<Fiber>(*fiber)).runs == Runs::Task }
        })
    })
}

/// After a panic outside of `catch_panic`: leaves the innermost task that runs on this thread, out
/// of any depth of calls, also from a signal handler. Its scheduler gets `Step::Panicked`. Nothing
/// on its stacks is dropped or freed, because the program ends soon. Comes back only if no task
/// runs.
pub fn leave_task() {
    let Some(current) = innermost().filter(|_| runs_task()) else {
        return;
    };
    // SAFETY: a running fiber is alive, and its yielder was set when its code started.
    let yielder = unsafe { (*memory::pointer::<Fiber>(current)).yielder };
    // SAFETY: the yielder belongs to the innermost fiber. `Yielder::suspend` finds the place to
    // switch to in the stack of its fiber, so it works from the stack of a signal handler too. The
    // fiber is never resumed.
    unsafe { (*yielder).suspend(Aside::Panicked) };
}

/// Goes on with the code of a fiber with an answer, until it ends or is put aside.
#[inline(never)]
fn resume(fiber: u64, answer: Pair) -> CoroutineResult<Aside, Pair> {
    // SAFETY: `fiber` came from `new` and is alive; only the field of the code is borrowed while
    // the code runs, and the code itself reaches only the field of the yielder.
    let code = unsafe { &mut (*memory::pointer::<Fiber>(fiber)).code };
    let Some(code) = code.as_mut().filter(|code| !code.done()) else {
        upward::panic("`resume` after the code of its `handle` ended")
    };
    // SAFETY: as above; the field is not part of the code.
    let low = unsafe { (*memory::pointer::<Fiber>(fiber)).stack.start };
    enter(fiber);
    let outer = stack::enter_fiber(low);
    let result = entries::keeping(|| code.resume(answer));
    stack::leave_fiber(outer);
    leave();
    result
}

// The code of a task can go on on another thread after it waited, so no function that reads a
// value of the thread may run across a wait: these functions each find it anew.

/// The innermost fiber whose code runs on this thread.
#[inline(never)]
fn innermost() -> Option<u64> {
    RUNNING.with_borrow(|running| running.last().copied())
}

/// Notes that the code of a fiber runs on this thread.
#[inline(never)]
fn enter(fiber: u64) {
    RUNNING.with_borrow_mut(|running| running.push(fiber));
}

/// Notes that the code of the innermost fiber on this thread stopped running.
#[inline(never)]
fn leave() {
    RUNNING.with_borrow_mut(Vec::pop);
}

/// Goes on with the code of a fiber with an answer, until its `handle` has a result: the value of
/// its code, or of a clause that did not resume.
#[must_use]
pub fn drive(fiber: u64, answer: Pair) -> Pair {
    let mut answer = answer;
    loop {
        match resume(fiber, answer) {
            CoroutineResult::Return(ended) if ended.status == fiber => {
                // SAFETY: `fiber` is alive, and its code ended.
                let stopping = unsafe { (*memory::pointer::<Fiber>(fiber)).stopping.take() };
                return stopping.unwrap_or(ended);
            }
            CoroutineResult::Return(ended) => return ended,
            CoroutineResult::Yield(Aside::Own(request)) => {
                let result = call_request(request);
                if is_done(fiber) {
                    return result;
                }
                return stop(fiber, result);
            }
            CoroutineResult::Yield(Aside::Passed { target, request }) => {
                answer = put_aside(target, request);
            }
            CoroutineResult::Yield(Aside::Wait(scheduler)) => {
                answer = wait(scheduler, fiber)
                    .unwrap_or_else(|| upward::panic("a task waited outside of its fiber"));
            }
            CoroutineResult::Yield(Aside::Panicked) => {
                leave_task();
                upward::panic("a task that panicked went on")
            }
        }
    }
}

/// In the code of a fiber: an operation of the `handle` of `target`. Puts the code aside until
/// the clause resumes. The request lives until then.
#[must_use]
pub fn put_aside(target: u64, request: u64) -> Pair {
    let Some(current) = innermost() else {
        upward::panic("an operation of a `handle` that has ended")
    };
    // SAFETY: a running fiber is alive, and its yielder was set when its code started.
    let yielder = unsafe { (*memory::pointer::<Fiber>(current)).yielder };
    let aside = if current == target {
        Aside::Own(request)
    } else {
        Aside::Passed { target, request }
    };
    // SAFETY: the yielder belongs to the code that runs now, the innermost fiber.
    entries::keeping(|| unsafe { (*yielder).suspend(aside) })
}

/// Whether the value that a stop with the address of a fiber carries is an object.
#[must_use]
pub fn results_of(fiber: u64) -> Results {
    // SAFETY: a fiber is alive while its stop signal leaves code.
    unsafe { (*memory::pointer::<Fiber>(fiber)).results }
}

/// Frees a fiber after its `handle` or task ended.
pub fn free(fiber: u64) {
    if !is_done(fiber) {
        upward::panic("a `handle` ended while its code still waits")
    }
    // SAFETY: `fiber` came from `Box::into_raw` in `new`, and nothing uses it after this.
    drop(unsafe { Box::from_raw(memory::pointer::<Fiber>(fiber)) });
}

/// Whether the code of a fiber ended.
fn is_done(fiber: u64) -> bool {
    // SAFETY: `fiber` came from `new` and is alive, and its code does not run now.
    let code = unsafe { &(*memory::pointer::<Fiber>(fiber)).code };
    code.as_ref().is_none_or(Coroutine::done)
}

/// Stops the code of a fiber whose clause gave `result` without resuming. The operation that
/// waits gets the fiber as its stop signal. Deferred code on the way can still call clauses of the
/// `handle`; their `resume` gives back the result so far, and the last clause gives the result of
/// the `handle`, as on JavaScript.
fn stop(fiber: u64, result: Pair) -> Pair {
    // SAFETY: `fiber` is alive, and its code does not run now.
    unsafe { (*memory::pointer::<Fiber>(fiber)).stopping = Some(result) };
    // A clause that panicked stops the code with a panic without a message, which runs no deferred
    // code and which no `catch_panic` in the code catches (MOD-30).
    let signal = if result.status == PANICKED {
        PANICKED
    } else {
        fiber
    };
    let ended = drive(
        fiber,
        Pair {
            value: 0,
            status: signal,
        },
    );
    if result.status == 0 {
        return ended;
    }
    // The clause itself stopped, and its signal goes further out. A `resume` in deferred code on
    // the way stopped the same way, so a clause there gave the same signal, or a value of its own
    // without one, which nobody gets.
    // SAFETY: as above.
    let results = unsafe { (*memory::pointer::<Fiber>(fiber)).results };
    if ended.status == 0 && results == Results::Objects {
        objects::release(ended.value);
    }
    result
}

/// Calls the clause of an operation. The clause borrows the arguments from the request, which
/// lives on after `resume` lets the operation that made it end.
fn call_request(request: u64) -> Pair {
    objects::retain(request);
    let clause = objects::field(request, 0);
    let count = objects::field_count(request);
    let mut arguments = [0_u64; 8];
    let mut fitted = 0_usize;
    for (position, field) in (1..count).enumerate() {
        let value = objects::field(request, field);
        if let Some(slot) = arguments.get_mut(position) {
            *slot = value;
            fitted += 1;
        } else {
            let arguments: Vec<u64> = (1..count)
                .map(|field| objects::field(request, field))
                .collect();
            let result = calls::call(clause, 0, &arguments);
            objects::release(request);
            return result;
        }
    }
    let result = calls::call(clause, 0, arguments.get(..fitted).unwrap_or(&[]));
    objects::release(request);
    result
}

/// How many fibers of `handle` run now.
#[inline(never)]
pub fn depth() -> usize {
    RUNNING.with_borrow(Vec::len)
}

/// Forgets the fibers that run above `depth`, whose code `catch_panic` left.
#[inline(never)]
pub fn truncate(depth: usize) {
    RUNNING.with_borrow_mut(|running| running.truncate(depth));
}

/// The fiber that runs now, or 0 outside of fibers.
#[must_use]
#[inline(never)]
pub fn current() -> u64 {
    RUNNING.with_borrow(|running| running.last().copied().unwrap_or(0))
}

/// What a panic of the code that runs now ends, as far as its tasks know.
#[must_use]
#[inline(never)]
pub fn caught() -> Caught {
    // SAFETY: a running fiber is alive.
    let of = |fiber: &u64| unsafe { (*memory::pointer::<Fiber>(*fiber)).caught };
    // A `catch_panic` goes before a request.
    RUNNING.with_borrow(|running| running.iter().map(of).max().unwrap_or(Caught::No))
}

/// Sets what a panic ends of the task whose code runs on `fiber`, and gives back what it was.
#[must_use]
pub fn set_caught(fiber: u64, caught: Caught) -> Caught {
    // SAFETY: a running fiber is alive, and only its own thread uses this field while it runs.
    let place = unsafe { &mut (*memory::pointer::<Fiber>(fiber)).caught };
    mem::replace(place, caught)
}

/// Whether `fiber` is the innermost fiber whose code runs on this thread: for a task, whether its
/// code runs inside no `handle` whose clauses go on after `resume`.
#[must_use]
#[inline(never)]
pub fn is_innermost(fiber: u64) -> bool {
    innermost() == Some(fiber)
}

/// Whether the fiber runs now, or waits under one that runs now. A fiber that is put aside does
/// not.
#[must_use]
#[inline(never)]
pub fn is_running(fiber: u64) -> bool {
    fiber == 0 || RUNNING.with_borrow(|running| running.contains(&fiber))
}
