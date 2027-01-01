//! Which locals of a function get their value once. The code uses that value itself, everywhere: it is
//! computed on each way to a use, because every local has a value where it is used (ARC-19). Only the
//! others become variables of Cranelift, which looks for the value of a variable in the blocks before
//! each use. A function that makes a long array has thousands of locals and blocks, so that took most of
//! the time of its compilation.

use asterion_mir::{Block, Function, LocalId, Statement, Value, blocks};

/// How often a local gets a value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Times {
    Never,
    Once,
    /// Once, and it is an object of the program that nobody counts.
    Static,
    Again,
}

/// How often each local of a function gets a value, by its position.
pub(super) fn locals(function: &Function) -> Vec<Times> {
    let mut scan = Scan {
        given: vec![Times::Never; function.locals.len()],
    };
    for parameter in &function.parameters {
        scan.gives(*parameter);
    }
    scan.block(&function.body);
    scan.given
}

struct Scan {
    given: Vec<Times>,
}

impl Scan {
    fn change(&mut self, LocalId(local): LocalId, next: impl Fn(Times) -> Times) {
        let position = usize::try_from(local).ok();
        if let Some(given) = position.and_then(|position| self.given.get_mut(position)) {
            *given = next(*given);
        }
    }

    fn gives(&mut self, local: LocalId) {
        self.change(local, |given| match given {
            Times::Never => Times::Once,
            Times::Once | Times::Static | Times::Again => Times::Again,
        });
    }

    fn gives_static(&mut self, local: LocalId) {
        self.change(local, |given| match given {
            Times::Never => Times::Static,
            Times::Once | Times::Static | Times::Again => Times::Again,
        });
    }

    fn gives_again(&mut self, local: LocalId) {
        self.change(local, |_| Times::Again);
    }

    fn block(&mut self, Block(statements): &Block) {
        let mut before = None;
        for statement in statements {
            match statement {
                Statement::Let(local, Value::Static(_)) => self.gives_static(*local),
                Statement::Let(local, _) => self.gives(*local),
                Statement::Declare(local) | Statement::Set(local, _) => self.gives_again(*local),
                Statement::TrySet {
                    changed, result, ..
                }
                | Statement::TryPush {
                    changed, result, ..
                } => {
                    self.gives(*changed);
                    self.gives(*result);
                }
                Statement::Stopped {
                    value,
                    signal,
                    then,
                } => {
                    self.gives(*value);
                    self.gives(*signal);
                    // The local of the call that was stopped is zero in this block.
                    if let Some(call) = before
                        && names(then, call)
                    {
                        self.gives_again(call);
                    }
                }
                Statement::SetGlobal(..)
                | Statement::If { .. }
                | Statement::Switch { .. }
                | Statement::Loop(..)
                | Statement::Labeled(..)
                | Statement::Break(_)
                | Statement::Continue(_)
                | Statement::Return(_)
                | Statement::Further(_)
                | Statement::Unwind { .. }
                | Statement::SetField { .. }
                | Statement::Panic(..)
                | Statement::Dup(_)
                | Statement::Drop(_) => {}
            }
            before = if let Statement::Let(local, _) = statement {
                Some(*local)
            } else {
                None
            };
            for inner in blocks::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }
}

/// Whether a block names a local.
fn names(Block(statements): &Block, local: LocalId) -> bool {
    statements.iter().any(|statement| {
        blocks::locals_of(statement).contains(&local)
            || blocks::inner_blocks(statement)
                .into_iter()
                .any(|inner| names(inner, local))
    })
}
