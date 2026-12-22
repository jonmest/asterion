//! Calls of compiled code from the runtime library: the code of a closure, with its handlers and
//! up to eight arguments, in the C calling convention.

use std::mem;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{entries, memory, objects, upward};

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

/// Calls a closure with handlers and arguments.
#[must_use]
pub fn call(closure: u64, handlers: u64, arguments: &[u64]) -> Pair {
    entries::keeping(|| call_code(closure, handlers, arguments))
}

fn call_code(closure: u64, handlers: u64, arguments: &[u64]) -> Pair {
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
        _ => upward::panic("an operation with more than eight parameters"),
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
