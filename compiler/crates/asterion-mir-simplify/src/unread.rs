//! Leaves out what the program makes and hands on, but never reads: arguments, and what closures capture.
//!
//! A function has to pass on what it gets, because it does not know whether the function that it calls reads it. The
//! whole program knows. A value is read if something else is done with it than to hand it to a parameter, or into a
//! closure, that nobody reads; and a value that only goes into another one is read if that one is (`read.rs`).
//!
//! Who calls a closure, or a function through a trait, does not know which one it is. So functions keep all of their
//! parameters, and a call passes zero for one that is not read (`forget.rs`). Then nobody needs the value any more, and
//! the other passes take it out with all that only it needed. They take out only what is pure
//! (`ownership::is_pure`), so no effect and no panic is lost.
//!
//! # What reads without looking like it
//!
//! - **Counts.** The bits of a type parameter are read wherever the code can let go of a value of that type. That is
//!   also so for the result of a call that nobody reads.
//! - **The value of a stop**, which has a reference that somebody has to let go of.
//! - **Cells, handlers, and the functions of traits.** The check of MIR follows them from local to local, so their
//!   places never get a zero.
//! - **Objects.** The fields of an object are read if the object is. A task that gets a handler gets what the handler
//!   keeps, which no code reads.
//! - **A debugger**, which shows each variable. A program that is built for one does not come here.

mod forget;
mod read;

use asterion_mir::{Function, Program};
use asterion_span::Cores;

use crate::unread::read::Read;

/// A place of the program that is taken for one that nobody reads, though somebody does. A test shows so that the check
/// of MIR finds the mistake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forgotten(pub usize);

/// Leaves out what nobody reads. Says of each function whether it changed.
pub(crate) fn leave_out(
    program: &mut Program,
    forgotten: Option<Forgotten>,
    cores: Cores,
) -> Vec<bool> {
    let read = Read::of(program, forgotten, cores);
    let mut functions: Vec<(usize, bool, &mut Function)> = (program.functions.iter_mut())
        .enumerate()
        .map(|(id, function)| (id, false, function))
        .collect();
    cores.each(&mut functions, |(id, has_changed, function)| {
        *has_changed = forget::forget(*id, function, &read);
    });
    functions
        .iter()
        .map(|(_, has_changed, _)| *has_changed)
        .collect()
}
