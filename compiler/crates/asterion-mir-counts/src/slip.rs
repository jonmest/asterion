//! Mistakes in the counts, made on purpose, so that a test can show that the check of MIR and the
//! checks of the runtime library find them. Only tests use this.

use std::collections::BTreeSet;

use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::{Block, FunctionId, LocalId, Program, Statement};

/// A mistake in the counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slip {
    /// The first `Drop` is left out: an object is left alive.
    LeaveOutRelease,
    /// The first `Drop` is there twice: an object is freed while it is still used.
    AddRelease,
    /// The first `Drop` on the way out of a panic that a call passes on, in the first function
    /// that panics: inside `catch_panic`, an object is left alive (MOD-30).
    LeaveOutReleaseOnPanic,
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
    let mut fixed = Vec::new();
    statics_in(&function.body, &mut fixed);
    let found = match slip {
        Slip::LeaveOutRelease | Slip::AddRelease => slip_in(&mut function.body, slip, &fixed),
        Slip::LeaveOutReleaseOnPanic => {
            panics(&function.body) && slip_on_panic(&mut function.body, &fixed)
        }
    };
    if found {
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
            Statement::Let(_, Value::Call(function, _, _) | Value::Closure(function, _)) => {
                called.push(*function);
            }
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Stopped { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
        for inner in blocks::inner_blocks(statement) {
            calls_in(inner, called);
        }
    }
}

/// Whether a block or a block inside of it has a `Panic`.
fn panics(Block(statements): &Block) -> bool {
    statements.iter().any(|statement| {
        matches!(statement, Statement::Panic(..))
            || blocks::inner_blocks(statement).into_iter().any(panics)
    })
}

/// Adds the locals that get a static object, whose count never changes.
fn statics_in(Block(statements): &Block, fixed: &mut Vec<LocalId>) {
    for statement in statements {
        if let Statement::Let(local, Value::Static(_)) = statement {
            fixed.push(*local);
        }
        for inner in blocks::inner_blocks(statement) {
            statics_in(inner, fixed);
        }
    }
}

/// Leaves out the first `Drop` of an object that is not static in the block of a `Stopped` right
/// after a call, and says whether it found one.
fn slip_on_panic(Block(statements): &mut Block, fixed: &[LocalId]) -> bool {
    let mut after_call = false;
    for statement in statements.iter_mut() {
        if let (true, Statement::Stopped { then, .. }) = (after_call, &mut *statement) {
            let Block(inner) = then;
            let dropped = |inner: &Statement| matches!(inner, Statement::Drop(local) if !fixed.contains(local));
            if let Some(position) = inner.iter().position(dropped) {
                inner.remove(position);
                return true;
            }
        }
        after_call = matches!(
            statement,
            Statement::Let(_, Value::Call(..) | Value::CallClosure(..))
        );
        let inner = match statement {
            Statement::If {
                then, otherwise, ..
            } => vec![then, otherwise],
            Statement::Switch { cases, .. } => cases.iter_mut().collect(),
            Statement::Loop(_, body) | Statement::Labeled(_, body) => vec![body],
            Statement::Stopped { .. }
            | Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Unwind { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => Vec::new(),
        };
        for block in inner {
            if slip_on_panic(block, fixed) {
                return true;
            }
        }
    }
    false
}

/// Makes the mistake at the first `Drop` in a block of an object that is not static, and says whether it found one.
fn slip_in(Block(statements): &mut Block, slip: Slip, fixed: &[LocalId]) -> bool {
    let mut found = None;
    for (position, statement) in statements.iter_mut().enumerate() {
        if let Statement::Drop(local) = statement
            && !fixed.contains(local)
        {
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
            | Statement::Further(_)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Unwind { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => Vec::new(),
        };
        for block in inner {
            if slip_in(block, slip, fixed) {
                return true;
            }
        }
    }
    let Some((position, local)) = found else {
        return false;
    };
    match slip {
        Slip::LeaveOutRelease | Slip::LeaveOutReleaseOnPanic => {
            statements.remove(position);
        }
        Slip::AddRelease => statements.insert(position, Statement::Drop(local)),
    }
    true
}
