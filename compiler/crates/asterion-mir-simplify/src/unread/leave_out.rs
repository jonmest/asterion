//! Goes over the whole program: first finds what is read, and then changes the functions.

use asterion_mir::{Function, FunctionId, Program};
use asterion_span::Cores;

use crate::unread::forget;
use crate::unread::read::Read;

/// A place of the program that is taken for one that nobody reads, though somebody does. A test shows so that the check
/// of MIR finds the mistake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forgotten(pub usize);

/// Leaves out what nobody reads, and notes which functions changed.
pub(crate) fn leave_out(
    program: &mut Program,
    changed: &mut [bool],
    forgotten: Option<Forgotten>,
    cores: Cores,
) {
    let read = Read::of(program, forgotten, cores);
    let functions = (0..)
        .map(FunctionId)
        .zip(&mut program.functions)
        .zip(changed);
    let mut functions: Vec<Asked<'_>> = functions
        .map(|((id, function), has_changed)| Asked {
            id,
            function,
            has_changed,
        })
        .collect();
    cores.each(&mut functions, |asked| {
        *asked.has_changed |= forget::forget(asked.id, asked.function, &read);
    });
}

/// A function in which something may be left out.
struct Asked<'program> {
    id: FunctionId,
    function: &'program mut Function,
    has_changed: &'program mut bool,
}
