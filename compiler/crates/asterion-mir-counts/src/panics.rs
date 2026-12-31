//! The ways out of a panic inside `catch_panic` (MOD-30, decision 0029).
//!
//! Inside `catch_panic`, a panic does not end the program: the function of the runtime library
//! that panics gives back the message, and the code leaves every function on the way with the stop
//! signal `PANICKED`, letting go of what each one owns, but running no deferred code and no clause
//! (MODE-26). So every value that can panic gives a stop signal, as a call that can be stopped
//! does: calls of compiled code, functions of the runtime library that give back a pair or panic,
//! and the arithmetic that panics when a result does not fit (`ownership::gives_signal`).
//!
//! The lowering checks the signal after the calls that can be stopped by a `handle`. This pass adds
//! a check after every other one, which passes the signal on to the caller. A check of the lowering
//! that does more than pass the signal on, because deferred code, a `handle`, or a fiber is around
//! the call, first passes a panic on at once. The counts add the
//! `Drop`s before its `Unwind`, as before every way out, and the check of MIR makes sure that each
//! such value has its check.
//!
//! A clause of a `handle` that tasks share takes a turn when it begins (EFF-33). After the take,
//! each check gives the turn back before it leaves, as every other way out of the clause does.
//! Giving back a turn that the task does not have changes nothing, so a check after a call that
//! gave the turn back already for its wait needs nothing else.
//!
//! Only the code of tests can call `catch_panic` (MOD-30). A program that answers requests has the
//! same checks, so that a panic ends only its request (PRG-100). There, deferred code runs on the
//! way: where some is, the lowering made the check, which stays as it is. In every other program,
//! no panic comes back, so the pass adds nothing there, and its calls cost no check at all.

use asterion_mir::Holds;
use std::mem;

use asterion_abi::{PANICKED, RuntimeFunction};

use asterion_mir::ownership;
use asterion_mir::{Block, Class, Function, Local, LocalId, Statement};
use asterion_mir::{Compared, Comparison, Value};

/// Whether deferred code runs on the way out of a panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Deferred {
    /// It is left out, as in a program that ends.
    LeftOut,
    /// It runs. The lowering made the ways out that have some.
    Runs,
}

/// Adds a check of the stop signal after each value of a function that gives one and has none.
pub(crate) fn add_exits(function: &mut Function, deferred: Deferred) {
    let mut exits = Exits {
        deferred,
        locals: &mut function.locals,
        turn: None,
    };
    let body = mem::take(&mut function.body);
    function.body = exits.block(body);
}

/// The state of the pass in one function.
struct Exits<'function> {
    deferred: Deferred,
    /// The locals of the function, which get two for each check.
    locals: &'function mut Vec<Local>,
    /// The turn of the clause, once it took it.
    turn: Option<LocalId>,
}

impl Exits<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let unchecked: Vec<bool> = (0..statements.len())
            .map(|position| is_unchecked(&statements, position))
            .collect();
        let mut output = Vec::new();
        for (statement, unchecked) in statements.into_iter().zip(unchecked) {
            if let Statement::Let(_, Value::Runtime(RuntimeFunction::TurnTake, turn)) = &statement {
                self.turn = self.turn.or_else(|| turn.first().copied());
            }
            let is_quiet = matches!(&statement, Statement::Stopped { .. })
                && matches!(output.last(), Some(Statement::Let(_, value)) if ownership::stops_quietly(value));
            output.push(if is_quiet {
                // It is no panic, and has no message to pass on.
                statement
            } else {
                self.inside(statement)
            });
            if unchecked && let Some(check) = self.check() {
                output.push(check);
            }
        }
        Block(output)
    }

    /// The statement, with checks added to the blocks inside of it.
    fn inside(&mut self, statement: Statement) -> Statement {
        match statement {
            Statement::If {
                condition,
                then,
                otherwise,
            } => Statement::If {
                condition,
                then: self.block(then),
                otherwise: self.block(otherwise),
            },
            Statement::Switch { value, cases } => Statement::Switch {
                value,
                cases: cases.into_iter().map(|case| self.block(case)).collect(),
            },
            Statement::Loop(label, body) => Statement::Loop(label, self.block(body)),
            Statement::Labeled(label, body) => Statement::Labeled(label, self.block(body)),
            Statement::Stopped {
                value,
                signal,
                then,
            } => {
                let Block(mut then) = self.block(then);
                if self.deferred == Deferred::LeftOut
                    && !passes_on(&then)
                    && let Some(panicked) = self.pass_panic(value, signal)
                {
                    then.splice(0..0, panicked);
                }
                Statement::Stopped {
                    value,
                    signal,
                    then: Block(then),
                }
            }
            other @ (Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::SetField { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_)) => other,
        }
    }

    /// A check that passes the stop signal of the value before it on to the caller, or `None` if
    /// the function has too many locals for one.
    fn check(&mut self) -> Option<Statement> {
        let value = self.local("panicked")?;
        let signal = self.local("signal")?;
        Some(Statement::Stopped {
            value,
            signal,
            then: Block(self.leave(value, signal)?),
        })
    }

    /// The statements that leave the function with a stop: they give back the turn of the clause
    /// first, if it has one.
    fn leave(&mut self, value: LocalId, signal: LocalId) -> Option<Vec<Statement>> {
        let mut statements = Vec::new();
        if let Some(turn) = self.turn {
            let given = Value::Runtime(RuntimeFunction::TurnGive, vec![turn]);
            statements.push(Statement::Let(self.local("turned")?, given));
        }
        statements.push(Statement::Unwind { value, signal });
        Some(statements)
    }

    /// Statements that pass a panic on to the caller at once, without the deferred code, the
    /// `handle`s, and the ways out of fibers that the other signals take (MODE-26).
    fn pass_panic(&mut self, value: LocalId, signal: LocalId) -> Option<Vec<Statement>> {
        let panicked = self.local("panicked")?;
        let panic = self.local("panic")?;
        let compared = Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Word,
            left: signal,
            right: panicked,
        };
        Some(vec![
            Statement::Let(panicked, Value::Number(PANICKED)),
            Statement::Let(panic, compared),
            Statement::If {
                condition: panic,
                then: Block(self.leave(value, signal)?),
                otherwise: Block::default(),
            },
        ])
    }

    fn local(&mut self, name: &str) -> Option<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).ok()?);
        self.locals.push(Local {
            name: name.to_owned(),
            class: Class::Number,
            site: None,
            holds: Holds::Value,
        });
        Some(id)
    }
}

/// Whether a block only passes a stop signal on to the caller: then a panic goes there anyway.
fn passes_on(statements: &[Statement]) -> bool {
    statements.iter().all(|statement| {
        matches!(
            statement,
            Statement::Unwind { .. }
                | Statement::Let(_, Value::Runtime(RuntimeFunction::TurnGive, _))
        )
    })
}

/// Whether the statement at `position` is the `Let` of a value that gives a stop signal, and no
/// `Stopped` after it checks the signal. Only `Let`s of other values, `Dup`, and `Drop` may come
/// between the two.
fn is_unchecked(statements: &[Statement], position: usize) -> bool {
    let Some(Statement::Let(_, value)) = statements.get(position) else {
        return false;
    };
    if !ownership::gives_signal(value) {
        return false;
    }
    for statement in statements.iter().skip(position + 1) {
        match statement {
            Statement::Stopped { .. } => return false,
            Statement::Let(_, value) if !ownership::gives_signal(value) => {}
            Statement::Dup(_) | Statement::Drop(_) => {}
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::SetField { .. }
            | Statement::Panic(..) => return true,
        }
    }
    true
}
