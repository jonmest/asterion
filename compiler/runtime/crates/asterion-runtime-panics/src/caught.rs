//! `catch_panic` (MOD-30): runs a function and gives back the message of a panic in it.
//!
//! While a call of `catch_panic` is active for the code that runs (`now`), a panic does not end
//! the process. The function of the runtime library that panics gives back the message instead,
//! and the compiled code leaves every function on the way with the stop signal `PANICKED` and the
//! message, letting go of what each one owns and running no deferred code and no clause (MODE-26,
//! decision 0029). `catch` gets the signal from the function that it called and gives back the
//! message. A panic further out that stops code waiting on a fiber has no message: `catch` passes
//! that one on.
//!
//! The function runs on a stack of its own, a fiber of the crate `corosensei`, for the panics that
//! cannot give back their message: running out of stack, which a signal handler finds, and panics
//! deep inside the runtime library (`failure::panic`). Those call `leave`, which switches back to
//! the code that started the fiber, out of any depth of calls on it. The stack is then thrown away
//! without running anything on it (`force_reset`), so what the abandoned code owned is never let
//! go of. `thrown_away` counts these, and the check for objects at the end says so.

use std::cell::RefCell;
use std::mem;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};

use asterion_abi::PANICKED;
use asterion_runtime_fibers::fiber_stack::{self, FiberStack};
use asterion_runtime_fibers::fibers::Caught;
use asterion_runtime_fibers::{fibers, stack};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{entries, memory, objects};
use asterion_runtime_values::text;
use corosensei::stack::Stack;
use corosensei::{Coroutine, CoroutineResult, Yielder};

use crate::failure;

/// The size of the stack of the caught code. Only the pages that it uses take memory.
const STACK_SIZE: usize = 64 << 20;

/// The message of a panic.
enum Message {
    /// A message that was made for the panic.
    Text(String),
    /// A message that is part of the program, which a signal handler can pass without allocating.
    Fixed(&'static [u8]),
}

/// The number that tells a call of `catch_panic` apart from the others.
#[derive(Clone, Copy, PartialEq, Eq)]
struct CatchId(u64);

/// A call of `catch_panic` that has not ended.
struct Catch {
    /// What switches back out of its fiber. Null until the fiber has started.
    yielder: *const Yielder<(), ()>,
    /// The message of the panic that ended the code.
    message: Option<Message>,
    /// The fiber that started it, or 0. A call whose fiber is put aside (a task that waits, a
    /// `handle` whose clause runs) is not the one that a panic of other code belongs to.
    owner: u64,
    /// Tells the call apart from the others.
    id: CatchId,
}

thread_local! {
    /// The calls of `catch_panic` that have not ended, the innermost last.
    static CATCHES: RefCell<Vec<Catch>> = const { RefCell::new(Vec::new()) };
}

/// The next number for a call.
static NEXT: AtomicU64 = AtomicU64::new(1);

/// How many caught panics threw their code away.
static THROWN_AWAY: AtomicU64 = AtomicU64::new(0);

/// How many caught panics threw their code away, with what it owned: then objects that it held are
/// still alive, and the check for objects at the end cannot count exactly.
pub fn thrown_away() -> u64 {
    THROWN_AWAY.load(Ordering::Relaxed)
}

/// What a panic of the code that runs now ends: a call of `catch_panic` around it, also when it is
/// a task of a scope that was opened inside of one (MOD-30, EFF-35), or the request of a web server
/// that it answers (PRG-100). Then a panic gives back its message and the code unwinds; otherwise it
/// ends the process at once.
#[must_use]
pub fn now() -> Caught {
    let in_test =
        CATCHES.with_borrow(|catches| catches.iter().any(|catch| fibers::is_running(catch.owner)));
    if in_test {
        return Caught::Test;
    }
    fibers::caught()
}

/// The type of the code of a closure that takes no arguments, with its handlers.
type Call0 = extern "C" fn(u64, u64) -> Pair;

/// Called for a panic that cannot give back its message: if code that `catch_panic` runs panics,
/// does not come back but throws that code away. Otherwise comes back, and the panic ends the
/// process.
pub fn leave(message: &str) {
    leave_with(Message::Text(message.to_owned()));
}

/// `leave` for a signal handler: it does not allocate.
pub fn leave_from_signal(message: &'static [u8]) {
    allow_faults();
    leave_with(Message::Fixed(message));
}

/// In the handler of `SIGSEGV`: allows that signal again on this thread, and the one that the handler
/// keeps away (`stack`), because the code then goes on elsewhere without returning from the handler.
pub(crate) fn allow_faults() {
    // SAFETY: an all-zero `sigset_t` is a valid value.
    let mut set: libc::sigset_t = unsafe { mem::zeroed() };
    // SAFETY: `set` is valid for writing.
    unsafe { libc::sigemptyset(&raw mut set) };
    // SAFETY: `set` was set up above, and `SIGSEGV` is a valid signal.
    unsafe { libc::sigaddset(&raw mut set, libc::SIGSEGV) };
    // SAFETY: as above.
    unsafe { libc::sigaddset(&raw mut set, libc::SIGPROF) };
    // The signal of the handler is blocked while it runs. `set` is only read.
    // SAFETY: `pthread_sigmask` changes the mask of the calling thread only.
    unsafe { libc::pthread_sigmask(libc::SIG_UNBLOCK, &raw const set, ptr::null_mut()) };
}

fn leave_with(message: Message) {
    let target = CATCHES.with_borrow_mut(|catches| {
        // The innermost call whose fiber runs: the code of the panic is inside of it.
        let catch = catches
            .iter_mut()
            .rev()
            .find(|catch| fibers::is_running(catch.owner))?;
        catch.message = Some(message);
        Some(catch.yielder)
    });
    let Some(yielder) = target.filter(|yielder| !yielder.is_null()) else {
        return;
    };
    THROWN_AWAY.fetch_add(1, Ordering::Relaxed);
    // SAFETY: the yielder belongs to the fiber of a call of `catch` that has not ended, because
    // its entry is still in the list, and the fiber runs now or is under the frames that run now.
    // `Yielder::suspend` finds the place to switch to in the stack of its fiber, so it works from
    // a stack of another fiber too. The fiber is never resumed.
    unsafe { (*yielder).suspend(()) };
}

/// How a call of `catch_panic` ended.
pub enum Ended {
    /// A panic ended the code, with `Some(message)` as the result. The panic may have left
    /// deferred code whose end the task never saw: the caller puts back how much deferred code the
    /// task ran when the call began (`ast_catch_panic`).
    Panicked(Pair),
    /// The code came to its end, with `None` as the result, or stopped, with its stop signal.
    Other(Pair),
}

/// `catch_panic(body)`: calls the closure `body` with `handlers`. Gives back `Some(message)` if a
/// panic ended it, `None` if it came to its end, or its stop signal as it is, also a panic further
/// out that stopped it. `objects` is nonzero if the result of the closure is an object, which is
/// let go of. It knows nothing of tasks: see `Ended::Panicked`.
pub fn catch(body: u64, handlers: u64, objects: u64) -> Ended {
    let stack = FiberStack::new(STACK_SIZE)
        .unwrap_or_else(|error| failure::panic(&fiber_stack::why_there_is_none(&error)));
    let id = CatchId(NEXT.fetch_add(1, Ordering::Relaxed));
    let low = stack.limit().get();
    let mut code = Coroutine::with_stack(stack, move |yielder: &Yielder<(), ()>, ()| {
        CATCHES.with_borrow_mut(|catches| {
            if let Some(catch) = catches.iter_mut().find(|catch| catch.id == id) {
                catch.yielder = ptr::from_ref(yielder);
            }
        });
        let code = memory::pointer::<u8>(objects::field(body, 0)).cast_const();
        // SAFETY: compiled code put the address of a function into the closure, which takes the
        // closure and its handlers, and gives back a value and a stop signal, in the C calling
        // convention: the code of a closure that takes no arguments.
        let call = unsafe { mem::transmute_copy::<*const u8, Call0>(&code) };
        call(body, handlers)
    });
    let depth = fibers::depth();
    CATCHES.with_borrow_mut(|catches| {
        catches.push(Catch {
            yielder: ptr::null(),
            message: None,
            owner: fibers::current(),
            id,
        });
    });
    let outer = stack::enter_fiber(low);
    let result = entries::keeping(|| code.resume(()));
    stack::leave_fiber(outer);
    let ended = CATCHES.with_borrow_mut(|catches| {
        let position = catches.iter().rposition(|catch| catch.id == id)?;
        Some(catches.remove(position))
    });
    match result {
        CoroutineResult::Return(panicked) if panicked.status == PANICKED && panicked.value != 0 => {
            Ended::Panicked(done(text::some_object(panicked.value)))
        }
        CoroutineResult::Return(ended) if ended.status != 0 => Ended::Other(ended),
        CoroutineResult::Return(ended) => {
            if objects != 0 {
                objects::release(ended.value);
            }
            Ended::Other(done(text::none()))
        }
        CoroutineResult::Yield(()) => {
            // SAFETY: the code was left in the middle of its calls and is never resumed. Nothing
            // on its stack is dropped, so what it owned leaks; that is safe, and it is what a
            // panic that cannot unwind means (`thrown_away`). The closure of the fiber holds
            // numbers only, so nothing is lost there.
            unsafe { code.force_reset() };
            fibers::truncate(depth);
            let message = match ended.and_then(|catch| catch.message) {
                Some(Message::Text(message)) => message,
                Some(Message::Fixed(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
                None => String::new(),
            };
            Ended::Panicked(done(text::some_object(text::new(&message))))
        }
    }
}

/// The result of a call of `catch_panic` that was not stopped.
fn done(value: u64) -> Pair {
    Pair { value, status: 0 }
}

#[cfg(test)]
mod tests {
    use std::mem;
    use std::ptr::NonNull;

    use asterion_abi::PANICKED;
    use asterion_runtime_objects::pair::Pair;
    use asterion_runtime_objects::{memory, objects};
    use asterion_runtime_values::text;

    use super::{Ended, thrown_away};
    use crate::failure;

    /// `catch_panic`, with the result that its export gives compiled code.
    fn catch(body: u64, handlers: u64, objects: u64) -> Pair {
        match super::catch(body, handlers, objects) {
            Ended::Panicked(result) | Ended::Other(result) => result,
        }
    }

    extern "C" fn panics(_closure: u64, _handlers: u64) -> Pair {
        failure::panic("it broke")
    }

    extern "C" fn nests(_closure: u64, _handlers: u64) -> Pair {
        let inner = closure(panics);
        let caught = catch(inner, 0, 0);
        let message = text::string(memory::read(caught.value, objects::field_offset(0)));
        assert_eq!(message, "it broke");
        failure::panic("outer")
    }

    extern "C" fn unwinds(_closure: u64, _handlers: u64) -> Pair {
        Pair {
            value: text::new("gave back"),
            status: PANICKED,
        }
    }

    extern "C" fn stopped_further_out(_closure: u64, _handlers: u64) -> Pair {
        Pair {
            value: 0,
            status: PANICKED,
        }
    }

    extern "C" fn ends(_closure: u64, _handlers: u64) -> Pair {
        Pair {
            value: text::new("kept"),
            status: 0,
        }
    }

    extern "C" fn stops(_closure: u64, _handlers: u64) -> Pair {
        Pair {
            value: 5,
            status: 9,
        }
    }

    /// A closure with no captured values, whose code is `code`.
    fn closure(code: extern "C" fn(u64, u64) -> Pair) -> u64 {
        let object = objects::allocate(32);
        // SAFETY: a function pointer is never null and has the size of a `NonNull`.
        let address =
            unsafe { mem::transmute::<extern "C" fn(u64, u64) -> Pair, NonNull<()>>(code) };
        let address = u64::try_from(address.addr().get()).unwrap_or(0);
        memory::write(object, objects::field_offset(0), address);
        object
    }

    fn message_of(result: Pair) -> Option<String> {
        assert_eq!(result.status, 0);
        let shape = memory::read(result.value, asterion_abi::SHAPE);
        let tag = asterion_abi::Shape::from_word(shape).map(|shape| shape.tag);
        (tag == Some(0)).then(|| text::string(memory::read(result.value, objects::field_offset(0))))
    }

    // [MOD-30]
    #[test]
    fn a_panic_that_cannot_unwind_throws_its_code_away_and_is_counted() {
        let result = catch(closure(panics), 0, 0);
        assert_eq!(message_of(result), Some("it broke".to_owned()));
        assert!(thrown_away() > 0);
    }

    // [MOD-30]
    #[test]
    fn a_panic_that_unwinds_gives_its_message_and_one_from_further_out_goes_on() {
        let result = catch(closure(unwinds), 0, 0);
        assert_eq!(message_of(result), Some("gave back".to_owned()));
        let stopped = catch(closure(stopped_further_out), 0, 0);
        assert_eq!((stopped.value, stopped.status), (0, PANICKED));
    }

    // [MOD-30]
    #[test]
    fn a_nested_catch_ends_the_inner_code_only() {
        let result = catch(closure(nests), 0, 0);
        assert_eq!(message_of(result), Some("outer".to_owned()));
    }

    // [MOD-30]
    #[test]
    fn code_that_ends_gives_none_and_a_stop_signal_goes_on() {
        let result = catch(closure(ends), 0, 1);
        assert_eq!(message_of(result), None);
        let stopped = catch(closure(stops), 0, 0);
        assert_eq!((stopped.value, stopped.status), (5, 9));
    }
}
