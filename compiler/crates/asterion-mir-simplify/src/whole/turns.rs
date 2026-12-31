//! Takes the turns of handlers out of a program without tasks (EFF-33).
//!
//! A clause takes the turn of its handler, so that no other task runs a clause of it meanwhile. The types often cannot
//! say whether there are other tasks, but the whole program can: a task only gets handlers from a function of the
//! runtime library that takes them. Without one, no clause needs a turn, and its code can come to the operation like
//! that of any other small function.

use asterion_abi::RuntimeFunction;
use asterion_mir::change;
use asterion_mir::{Block, Program, Statement, StaticId, Value, blocks};

/// Leaves all turns out if no two tasks can use one handler. `blank` is an object without fields.
pub(crate) fn leave_out(program: &mut Program, blank: StaticId) {
    let has_tasks = program.functions.iter().any(|function| {
        let mut values = blocks::values_given(&function.body).into_iter();
        values.any(|(_, value)| {
            matches!(value, Value::Runtime(function, _) if function.hands_on_handlers())
        })
    });
    if has_tasks {
        return;
    }
    for function in &mut program.functions {
        leave_out_of(&mut function.body, blank);
    }
}

fn leave_out_of(Block(statements): &mut Block, blank: StaticId) {
    use RuntimeFunction::{TurnGive, TurnNew, TurnTake};
    for statement in statements {
        if let Statement::Let(_, value) = statement
            && let Value::Runtime(function, _) = value
        {
            if *function == TurnNew {
                // Nobody reads it any more.
                *value = Value::Static(blank);
            } else if matches!(function, TurnTake | TurnGive) {
                *value = Value::Number(0);
            }
        }
        for inner in change::inner_blocks(statement) {
            leave_out_of(inner, blank);
        }
    }
}
