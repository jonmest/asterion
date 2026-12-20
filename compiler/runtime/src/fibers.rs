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
//! message, which `catch_panic` passes on (decision 0029).
//!
//! A task runs on a fiber too (EFF-21). When it waits, its fiber is put aside, and so is every
//! fiber of a `handle` inside of it, until the scheduler of the task goes on with it.

use std::cell::RefCell;
use std::mem;
use std::ptr;

use asterion_abi::{FIBER_MARK, PANICKED};
use corosensei::stack::Stack;
use corosensei::{Coroutine, CoroutineResult, Yielder};

use crate::system::fiber_stack::FiberStack;
use crate::table::Pair;
use crate::{failure, memory, objects, stack};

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
}

/// How far a task got when it stopped running.
pub(crate) enum Step {
    /// Its code ended, with this result.
    Ended(Pair),
    /// It waits, for the scheduler with this number.
    Waits(u64),
}

/// The code of a fiber, which gets the answer of an operation when it goes on.
type Code = Coroutine<Pair, Aside, Pair, FiberStack>;

/// A fiber. Its first word is the mark of fibers, which tells its address from a token.
#[repr(C)]
struct Fiber {
    mark: u64,
    /// Its code, from the start of its `handle` on.
    code: Option<Code>,
    /// What puts its code aside, while the code is started.
    yielder: *const Yielder<Pair, Aside>,
    /// While a clause stops its code: the result that the clause gave.
    stopping: Option<Pair>,
    /// The lowest usable address of its stack, below which its guard area is.
    low: usize,
    /// What the results of its `handle` are.
    results: Results,
    /// For a task: whether its scope was opened inside of `catch_panic`, so that a panic of the
    /// task unwinds to the scope (MOD-30).
    caught: Caught,
}

/// Whether the code of a task is inside of `catch_panic`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Caught {
    /// Its scope was opened outside of `catch_panic`.
    No,
    /// Its scope was opened inside of `catch_panic`.
    Yes,
}

/// What the results of a `handle` are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Results {
    /// Numbers, or nothing that counts references.
    Numbers,
    /// Objects.
    Objects,
}

thread_local! {
    /// The fibers whose code runs, the innermost last.
    static RUNNING: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// The type of the code of a closure with this many arguments after the closure and its
/// handlers, which gives back a value and a stop signal.
type Call0 = extern "C" fn(u64, u64) -> Pair;
type Call1 = extern "C" fn(u64, u64, u64) -> Pair;
type Call2 = extern "C" fn(u64, u64, u64, u64) -> Pair;
type Call3 = extern "C" fn(u64, u64, u64, u64, u64) -> Pair;
type Call4 = extern "C" fn(u64, u64, u64, u64, u64, u64) -> Pair;
type Call5 = extern "C" fn(u64, u64, u64, u64, u64, u64, u64) -> Pair;
type Call6 = extern "C" fn(u64, u64, u64, u64, u64, u64, u64, u64) -> Pair;
type Call7 = extern "C" fn(u64, u64, u64, u64, u64, u64, u64, u64, u64) -> Pair;
type Call8 = extern "C" fn(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64) -> Pair;

/// A new fiber, whose code has not started.
pub(crate) fn new() -> u64 {
    let fiber = Box::new(Fiber {
        mark: FIBER_MARK,
        code: None,
        yielder: ptr::null(),
        stopping: None,
        low: 0,
        results: Results::Numbers,
        caught: Caught::No,
    });
    memory::address(Box::into_raw(fiber))
}

/// Starts the code of a fiber: the closure `body`, with `handlers`, which the fiber keeps until
/// its code ends. Gives back the result of the `handle`.
pub(crate) fn start(fiber: u64, body: u64, handlers: u64, results: Results) -> Pair {
    objects::retain(body);
    objects::retain(handlers);
    let stack = FiberStack::new(STACK_SIZE)
        .unwrap_or_else(|_| failure::panic("the program ran out of memory"));
    let low = stack.limit().get();
    let code = Coroutine::with_stack(stack, move |yielder: &Yielder<Pair, Aside>, _: Pair| {
        // SAFETY: the fiber lives until `free`, which comes after its code ended; the yielder
        // lives as long as the code runs, which is as long as it is used.
        unsafe { (*memory::pointer::<Fiber>(fiber)).yielder = ptr::from_ref(yielder) };
        let ended = call(body, handlers, &[]);
        objects::release(body);
        objects::release(handlers);
        ended
    });
    // SAFETY: `fiber` came from `new`, and is not freed before its `handle` ends.
    unsafe { (*memory::pointer::<Fiber>(fiber)).code = Some(code) };
    // SAFETY: as above.
    unsafe { (*memory::pointer::<Fiber>(fiber)).low = low };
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

/// A new fiber for a task, which runs `code`.
pub(crate) fn task(code: Box<dyn FnOnce() -> Pair>, caught: Caught) -> u64 {
    let fiber = new();
    // SAFETY: `fiber` was just made, and its code has not started.
    unsafe { (*memory::pointer::<Fiber>(fiber)).caught = caught };
    let stack = FiberStack::new(STACK_SIZE)
        .unwrap_or_else(|_| failure::panic("the program ran out of memory"));
    let low = stack.limit().get();
    let code = Coroutine::with_stack(stack, move |yielder: &Yielder<Pair, Aside>, _: Pair| {
        // SAFETY: as in `start`.
        unsafe { (*memory::pointer::<Fiber>(fiber)).yielder = ptr::from_ref(yielder) };
        code()
    });
    // SAFETY: `fiber` was just made, and its code has not started.
    unsafe { (*memory::pointer::<Fiber>(fiber)).code = Some(code) };
    // SAFETY: as above.
    unsafe { (*memory::pointer::<Fiber>(fiber)).low = low };
    fiber
}

/// Why a task of `main` cannot use an operation of a `handle` around its scope whose clauses go on
/// after `resume`: the code of that `handle` waits on another thread.
const OUTSIDE_THE_TASK: &str = "a task used an operation of a `handle` around its scope whose \
    clauses go on after `resume`. Tasks run on threads of their own on the native target, so they \
    cannot reach it. Put that `handle` inside the function of the task, or end its clauses with \
    `resume`";

/// Goes on with the code of a task with an answer, until it ends or waits. An operation of a
/// `handle` around the scheduler goes out to its fiber on the way.
pub(crate) fn step(fiber: u64, answer: Pair) -> Step {
    let mut answer = answer;
    loop {
        match resume(fiber, answer) {
            CoroutineResult::Return(ended) => return Step::Ended(ended),
            CoroutineResult::Yield(Aside::Wait(scheduler)) => return Step::Waits(scheduler),
            CoroutineResult::Yield(Aside::Passed { target, request }) => {
                if innermost().is_none() {
                    failure::panic(OUTSIDE_THE_TASK);
                }
                answer = put_aside(target, request);
            }
            CoroutineResult::Yield(Aside::Own(_)) => {
                failure::panic("an operation of a `handle` that has ended")
            }
        }
    }
}

/// In the code of a task: puts the fibers of the task aside until the scheduler with the number
/// goes on with it, and gives back the answer. `None` if no fiber runs.
pub(crate) fn wait(scheduler: u64) -> Option<Pair> {
    let current = innermost()?;
    // SAFETY: a running fiber is alive, and its yielder was set when its code started.
    let yielder = unsafe { (*memory::pointer::<Fiber>(current)).yielder };
    // SAFETY: the yielder belongs to the code that runs now, the innermost fiber.
    Some(unsafe { (*yielder).suspend(Aside::Wait(scheduler)) })
}

/// Goes on with the code of a fiber with an answer, until it ends or is put aside.
#[inline(never)]
fn resume(fiber: u64, answer: Pair) -> CoroutineResult<Aside, Pair> {
    // SAFETY: `fiber` came from `new` and is alive; only the field of the code is borrowed while
    // the code runs, and the code itself reaches only the field of the yielder.
    let code = unsafe { &mut (*memory::pointer::<Fiber>(fiber)).code };
    let Some(code) = code.as_mut().filter(|code| !code.done()) else {
        failure::panic("`resume` after the code of its `handle` ended")
    };
    // SAFETY: as above; the field is not part of the code.
    let low = unsafe { (*memory::pointer::<Fiber>(fiber)).low };
    enter(fiber);
    let outer = stack::enter_fiber(low);
    let result = code.resume(answer);
    stack::enter_fiber(outer);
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
pub(crate) fn drive(fiber: u64, answer: Pair) -> Pair {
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
                answer = wait(scheduler)
                    .unwrap_or_else(|| failure::panic("a task waited outside of its fiber"));
            }
        }
    }
}

/// In the code of a fiber: an operation of the `handle` of `target`. Puts the code aside until
/// the clause resumes. The request lives until then.
pub(crate) fn put_aside(target: u64, request: u64) -> Pair {
    let Some(current) = innermost() else {
        failure::panic("an operation of a `handle` that has ended")
    };
    // SAFETY: a running fiber is alive, and its yielder was set when its code started.
    let yielder = unsafe { (*memory::pointer::<Fiber>(current)).yielder };
    let aside = if current == target {
        Aside::Own(request)
    } else {
        Aside::Passed { target, request }
    };
    // SAFETY: the yielder belongs to the code that runs now, the innermost fiber.
    unsafe { (*yielder).suspend(aside) }
}

/// Whether the value that a stop with the address of a fiber carries is an object.
pub(crate) fn results_of(fiber: u64) -> Results {
    // SAFETY: a fiber is alive while its stop signal leaves code.
    unsafe { (*memory::pointer::<Fiber>(fiber)).results }
}

/// Frees a fiber after its `handle` or task ended.
pub(crate) fn free(fiber: u64) {
    if !is_done(fiber) {
        failure::panic("a `handle` ended while its code still waits")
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
    let arguments: Vec<u64> = (1..count)
        .map(|field| objects::field(request, field))
        .collect();
    let result = call(clause, 0, &arguments);
    objects::release(request);
    result
}

/// Calls a closure with handlers and arguments.
pub(crate) fn call(closure: u64, handlers: u64, arguments: &[u64]) -> Pair {
    let code = memory::pointer::<u8>(objects::field(closure, 0)).cast_const();
    match *arguments {
        [] => code_of::<Call0>(code)(closure, handlers),
        [one] => code_of::<Call1>(code)(closure, handlers, one),
        [one, two] => code_of::<Call2>(code)(closure, handlers, one, two),
        [one, two, three] => code_of::<Call3>(code)(closure, handlers, one, two, three),
        [one, two, three, four] => code_of::<Call4>(code)(closure, handlers, one, two, three, four),
        [one, two, three, four, five] => {
            code_of::<Call5>(code)(closure, handlers, one, two, three, four, five)
        }
        [one, two, three, four, five, six] => {
            code_of::<Call6>(code)(closure, handlers, one, two, three, four, five, six)
        }
        [one, two, three, four, five, six, seven] => {
            let call = code_of::<Call7>(code);
            call(closure, handlers, one, two, three, four, five, six, seven)
        }
        [one, two, three, four, five, six, seven, eight] => {
            let call = code_of::<Call8>(code);
            call(
                closure, handlers, one, two, three, four, five, six, seven, eight,
            )
        }
        _ => failure::panic("an operation with more than eight parameters"),
    }
}

/// The code of a closure as a function of the type `F`.
fn code_of<F: Copy>(code: *const u8) -> F {
    // SAFETY: compiled code put the address of a function into the closure, which takes the
    // closure, its handlers, and its arguments, and gives back a value and a stop signal, in the C
    // calling convention. The callers above pick `F` by the number of arguments that the function
    // takes: that of the parameters of the operation, or none for the code of a `handle`.
    unsafe { mem::transmute_copy::<*const u8, F>(&code) }
}

/// How many fibers of `handle` run now.
pub(crate) fn depth() -> usize {
    RUNNING.with_borrow(Vec::len)
}

/// Forgets the fibers that run above `depth`, whose code `catch_panic` left.
pub(crate) fn truncate(depth: usize) {
    RUNNING.with_borrow_mut(|running| running.truncate(depth));
}

/// The fiber that runs now, or 0 outside of fibers.
pub(crate) fn current() -> u64 {
    RUNNING.with_borrow(|running| running.last().copied().unwrap_or(0))
}

/// Whether the code that runs now is a task whose scope was opened inside of `catch_panic`.
pub(crate) fn inherits_catch() -> bool {
    RUNNING.with_borrow(|running| {
        running.iter().any(|fiber| {
            // SAFETY: a running fiber is alive.
            unsafe { (*memory::pointer::<Fiber>(*fiber)).caught == Caught::Yes }
        })
    })
}

/// Whether the fiber runs now, or waits under one that runs now. A fiber that is put aside does
/// not.
pub(crate) fn is_running(fiber: u64) -> bool {
    fiber == 0 || RUNNING.with_borrow(|running| running.contains(&fiber))
}
