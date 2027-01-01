//! Which calls never come back as usual: those of functions of the runtime library that panic, and
//! those of functions of the program on whose every way the program panics or the function is
//! stopped, such as a function that only panics. After such a call no way goes on, except into
//! the `Stopped` right after it, through which a panic inside `catch_panic` leaves (`panics.rs` of `asterion-mir-counts`),
//! even though MIR goes on with the next statement: a `match` arm that calls one gives the result
//! of the `match` no value.
//!
//! The counts and their check both use this, so that they agree on which ways exist. A closure
//! that never returns is not known: its call counts as one that comes back.

use std::collections::BTreeSet;

use asterion_abi::{Returns, RuntimeFunction};

use crate::blocks;
use crate::tree::{Block, FunctionId, LabelId, Program, Statement, Static, StaticId};
use crate::values::Value;

/// What a `match` panics with after its last arm. No program comes there, because Core has an arm for every value.
pub const NO_ARM_FITS: &str = "no arm of a `match` matches the value";

/// Whether a value is the text of a panic that no program comes to.
#[must_use]
pub fn is_never_shown(value: &Value, statics: &[Static]) -> bool {
    let Value::Static(StaticId(id)) = value else {
        return false;
    };
    let object = usize::try_from(*id).ok().and_then(|at| statics.get(at));
    matches!(object, Some(Static::Text(text)) if text == NO_ARM_FITS)
}

/// The functions of a program that never return.
#[derive(Debug, Clone, Default)]
pub struct Ends {
    never: BTreeSet<FunctionId>,
}

impl Ends {
    /// Finds the functions of a program that never return as usual. A function never does if each
    /// way through it ends in `Panic`, `Unwind`, or a call that never comes back; this is repeated
    /// until no more are found.
    #[must_use]
    pub fn of(program: &Program) -> Ends {
        let mut ends = Ends::default();
        loop {
            let mut found = false;
            for (position, function) in program.functions.iter().enumerate() {
                let Ok(id) = u32::try_from(position) else {
                    break;
                };
                let id = FunctionId(id);
                if ends.never.contains(&id) {
                    continue;
                }
                let mut reach = Reach {
                    ends: &ends,
                    broken: BTreeSet::new(),
                    returns: false,
                };
                let falls_off = reach.block(&function.body);
                if !reach.returns && !falls_off {
                    ends.never.insert(id);
                    found = true;
                }
            }
            if !found {
                return ends;
            }
        }
    }

    /// Whether computing a value never comes back.
    #[must_use]
    pub fn never_returns(&self, value: &Value) -> bool {
        match value {
            Value::Call(function, _, _) => self.never.contains(function),
            Value::Runtime(function, _) => function.returns() == Returns::Panic,
            Value::Copy(_)
            | Value::Number(_)
            | Value::Absent
            | Value::Static(_)
            | Value::Global(_)
            | Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::Count { .. }
            | Value::CallClosure(..)
            | Value::New { .. }
            | Value::Closure(..)
            | Value::Array(_)
            | Value::ArrayWide { .. }
            | Value::Field(..)
            | Value::Further(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::ElementWide { .. }
            | Value::Types(_)
            | Value::Token(_) => false,
        }
    }
}

/// Which ends of a function a walk through it reaches.
struct Reach<'ends> {
    ends: &'ends Ends,
    /// The labels that a reached `Break` leaves.
    broken: BTreeSet<LabelId>,
    /// Whether a `Return` is reached: an `Unwind` does not come back as usual.
    returns: bool,
}

impl Reach<'_> {
    /// Whether the end of a block is reached.
    fn block(&mut self, Block(statements): &Block) -> bool {
        let mut statements = statements.iter();
        while let Some(statement) = statements.next() {
            if self.statement(statement) {
                continue;
            }
            // A call that never comes back can still be stopped, and a `handle` goes on from there.
            if let (Statement::Let(..), Some(Statement::Stopped { then, .. })) =
                (statement, statements.next())
            {
                self.block(then);
            }
            return false;
        }
        true
    }

    /// Whether the statement after a statement is reached.
    fn statement(&mut self, statement: &Statement) -> bool {
        match statement {
            Statement::Let(_, value) => !self.ends.never_returns(value),
            Statement::If {
                then, otherwise, ..
            } => {
                let then = self.block(then);
                let otherwise = self.block(otherwise);
                then || otherwise
            }
            Statement::Switch { cases, .. } => {
                let mut after = false;
                for case in cases {
                    after |= self.block(case);
                }
                after
            }
            Statement::Loop(label, body) => {
                self.block(body);
                self.broken.contains(label)
            }
            Statement::Labeled(label, body) => {
                let after = self.block(body);
                after || self.broken.contains(label)
            }
            Statement::Break(label) => {
                self.broken.insert(*label);
                false
            }
            Statement::Return(_) => {
                self.returns = true;
                false
            }
            Statement::Stopped { then, .. } => {
                self.block(then);
                true
            }
            Statement::Continue(_) | Statement::Panic(..) | Statement::Unwind { .. } => false,
            Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Further(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => true,
        }
    }
}

/// What a panic can end besides the program, so that it can come back from a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panics {
    /// Nothing: every panic ends the program.
    EndProgram,
    /// A call of `catch_panic`, which runs no deferred code (MOD-30).
    EndCatch,
    /// A request or a call of gRPC that the program answers, whose deferred code runs (PRG-100). The lowering made the
    /// ways out where there is some.
    EndRequest,
}

/// What a panic can end in a program.
#[must_use]
pub fn panics(program: &Program) -> Panics {
    let calls = |wanted| {
        let mut functions = program.functions.iter();
        functions.any(|function| calls(&function.body, wanted))
    };
    if calls(RuntimeFunction::CatchPanic) {
        Panics::EndCatch
    } else if program.tests.is_empty()
        && (calls(RuntimeFunction::HttpCallHandler) || calls(RuntimeFunction::GrpcCallHandler))
    {
        Panics::EndRequest
    } else {
        Panics::EndProgram
    }
}

fn calls(Block(statements): &Block, wanted: RuntimeFunction) -> bool {
    statements.iter().any(|statement| {
        matches!(
            statement,
            Statement::Let(_, Value::Runtime(function, _)) if *function == wanted
        ) || blocks::inner_blocks(statement)
            .into_iter()
            .any(|inner| calls(inner, wanted))
    })
}
