//! Mistakes in the counts, made on purpose, so that a test can show that the check of MIR and the
//! checks of the runtime library find them. Only tests use this.

use std::collections::BTreeSet;

use crate::print;
use crate::tree::{Block, FunctionId, Program, Statement, Value};

/// A mistake in the counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slip {
    /// The first `Drop` is left out: an object is left alive.
    LeaveOutRelease,
    /// The first `Drop` is there twice: an object is freed while it is still used.
    AddRelease,
}

/// Makes the mistake at the first `Drop` on the way that the program takes: in the function of
/// `main`, or else of the first test, or else in the functions that it calls, in their order. Gives
/// back the function where it made the mistake.
pub fn make_slip(program: &mut Program, slip: Slip) -> Option<FunctionId> {
    let first_test = program.tests.first().map(|test| test.function);
    let start = program.main.or(first_test)?;
    let mut seen = BTreeSet::new();
    slip_from(program, start, slip, &mut seen)
}

fn slip_from(
    program: &mut Program,
    id: FunctionId,
    slip: Slip,
    seen: &mut BTreeSet<FunctionId>,
) -> Option<FunctionId> {
    if !seen.insert(id) {
        return None;
    }
    let function = program.functions.get_mut(usize::try_from(id.0).ok()?)?;
    if slip_in(&mut function.body, slip) {
        return Some(id);
    }
    let mut called = Vec::new();
    calls_in(&function.body, &mut called);
    for callee in called {
        if let Some(found) = slip_from(program, callee, slip, seen) {
            return Some(found);
        }
    }
    None
}

/// Adds the functions that a block calls, in their order.
fn calls_in(Block(statements): &Block, called: &mut Vec<FunctionId>) {
    for statement in statements {
        match statement {
            Statement::Let(_, Value::Call(function, _) | Value::Closure(function, _))
            | Statement::TailCall(function, _) => called.push(*function),
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Stopped { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
        for inner in print::inner_blocks(statement) {
            calls_in(inner, called);
        }
    }
}

/// Makes the mistake at the first `Drop` of a block, and says whether it found one.
fn slip_in(Block(statements): &mut Block, slip: Slip) -> bool {
    let mut found = None;
    for (position, statement) in statements.iter_mut().enumerate() {
        if let Statement::Drop(local) = statement {
            found = Some((position, *local));
            break;
        }
        let inner = match statement {
            Statement::If {
                then, otherwise, ..
            } => vec![then, otherwise],
            Statement::Switch { cases, .. } => cases.iter_mut().collect(),
            Statement::Loop(_, body) | Statement::Labeled(_, body) => vec![body],
            // Its block runs only if the call was stopped, which a test program is not.
            Statement::Stopped { .. }
            | Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Unwind { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::TailCall(..)
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => Vec::new(),
        };
        for block in inner {
            if slip_in(block, slip) {
                return true;
            }
        }
    }
    let Some((position, local)) = found else {
        return false;
    };
    match slip {
        Slip::LeaveOutRelease => {
            statements.remove(position);
        }
        Slip::AddRelease => statements.insert(position, Statement::Drop(local)),
    }
    true
}
