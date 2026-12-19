//! Adds reference counts to MIR (ARC-14): `Dup` where a value gets another owner, and `Drop` where
//! an owner lets go of it.
//!
//! The rules are simple, and the balance check proves them for every function:
//! - A local owns its value, unless it is a parameter: a function borrows its arguments.
//! - A value that a local gets from another place (a copy of a local, a field, an element, or a
//!   value outside of functions) is borrowed, so the local adds a reference with `Dup`.
//! - Where a value is taken over (by a new object, a closure, `Set`, `SetField`, `SetGlobal`,
//!   `Return`, or `Unwind`), the local adds a reference for the new owner first.
//! - The value that `Stopped` gives is in a local without counts: the code passes it on as it is.
//! - At the end of a block, and before every way out of it, each local of the block lets go of its
//!   value.

use std::collections::BTreeSet;
use std::mem;

use crate::tree::{Block, Function, LabelId, LocalId, Program, Statement, Value};

/// Adds reference counts to every function of a program.
#[must_use]
pub fn add_counts(mut program: Program) -> Program {
    for function in &mut program.functions {
        add_to_function(function);
    }
    program
}

fn add_to_function(function: &mut Function) {
    let counted: BTreeSet<LocalId> = (0..function.locals.len())
        .filter_map(|position| {
            let local = function.locals.get(position)?;
            let id = LocalId(u32::try_from(position).ok()?);
            local.class.is_counted().then_some(id)
        })
        .collect();
    let mut adder = Adder {
        counted,
        scopes: Vec::new(),
        labels: Vec::new(),
        declared: BTreeSet::new(),
    };
    let body = mem::take(&mut function.body);
    function.body = adder.block(body, None);
}

/// The state of the pass in one function.
struct Adder {
    /// The locals that can hold objects.
    counted: BTreeSet<LocalId>,
    /// For each block around the current statement, the locals that it owns, in their order.
    scopes: Vec<Vec<LocalId>>,
    /// The labels of the loops and blocks around the current statement, with the number of
    /// scopes outside of each.
    labels: Vec<(LabelId, usize)>,
    /// The locals that `Declare` made, which get their value from `Set` once on each path.
    declared: BTreeSet<LocalId>,
}

impl Adder {
    /// Adds counts to a block, which is a scope of its own, labeled if a `Break` can leave it.
    fn block(&mut self, Block(statements): Block, label: Option<LabelId>) -> Block {
        if let Some(label) = label {
            self.labels.push((label, self.scopes.len()));
        }
        self.scopes.push(Vec::new());
        let mut output = Vec::new();
        let mut ended = false;
        for statement in statements {
            ended = ends_block(&statement);
            self.statement(statement, &mut output);
        }
        let owned = self.scopes.pop().unwrap_or_default();
        if !ended {
            for local in owned.iter().rev() {
                output.push(Statement::Drop(*local));
            }
        }
        if label.is_some() {
            self.labels.pop();
        }
        Block(output)
    }

    fn statement(&mut self, statement: Statement, output: &mut Vec<Statement>) {
        match statement {
            Statement::Let(local, value) => self.define(local, value, output),
            Statement::Declare(local) => {
                self.declared.insert(local);
                self.own(local);
                output.push(Statement::Declare(local));
            }
            Statement::Set(local, value) => self.set(local, value, output),
            Statement::SetGlobal(_, value) | Statement::SetField { value, .. } => {
                self.give(value, output);
                output.push(statement);
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => output.push(Statement::If {
                condition,
                then: self.block(then, None),
                otherwise: self.block(otherwise, None),
            }),
            Statement::Switch { value, cases } => {
                let cases = cases.into_iter().map(|case| self.block(case, None));
                output.push(Statement::Switch {
                    value,
                    cases: cases.collect(),
                });
            }
            Statement::Loop(label, body) => {
                output.push(Statement::Loop(label, self.block(body, Some(label))));
            }
            Statement::Labeled(label, body) => {
                output.push(Statement::Labeled(label, self.block(body, Some(label))));
            }
            Statement::Break(label) | Statement::Continue(label) => {
                self.leave(label, output);
                output.push(statement);
            }
            Statement::Return(value) | Statement::Unwind { value, .. } => {
                self.give(value, output);
                self.drop_scopes(0, output);
                output.push(statement);
            }
            Statement::Stopped {
                value,
                signal,
                then,
            } => {
                let then = self.block(then, None);
                output.push(Statement::Stopped {
                    value,
                    signal,
                    then,
                });
            }
            Statement::TailCall(..)
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => output.push(statement),
        }
    }

    /// `Set`: the new value gets a reference for the local.
    fn set(&mut self, local: LocalId, value: LocalId, output: &mut Vec<Statement>) {
        self.give(value, output);
        // A declared local has no value before its `Set`; another one lets go of its old value.
        if self.counted.contains(&local) && !self.declared.contains(&local) {
            output.push(Statement::Drop(local));
        }
        output.push(Statement::Set(local, value));
    }

    /// `Let`: the operands that the value takes over get a reference first, and a borrowed value
    /// gets its own reference afterwards.
    fn define(&mut self, local: LocalId, value: Value, output: &mut Vec<Statement>) {
        for taken in taken_over(&value) {
            self.give(taken, output);
        }
        let borrowed = is_borrowed(&value);
        output.push(Statement::Let(local, value));
        if self.counted.contains(&local) {
            if borrowed {
                output.push(Statement::Dup(local));
            }
            self.own(local);
        }
    }

    /// Adds a reference for a new owner of the value of a local.
    fn give(&self, local: LocalId, output: &mut Vec<Statement>) {
        if self.counted.contains(&local) {
            output.push(Statement::Dup(local));
        }
    }

    /// Remembers that the innermost block owns a local.
    fn own(&mut self, local: LocalId) {
        if self.counted.contains(&local)
            && let Some(scope) = self.scopes.last_mut()
        {
            scope.push(local);
        }
    }

    /// Lets go of the values of the blocks that a `Break` or `Continue` leaves.
    fn leave(&self, label: LabelId, output: &mut Vec<Statement>) {
        let found = self.labels.iter().rev().find(|(other, _)| *other == label);
        let outside = found.map_or(0, |(_, outside)| *outside);
        self.drop_scopes(outside, output);
    }

    /// Lets go of the values of all blocks inside of the first `outside` ones.
    fn drop_scopes(&self, outside: usize, output: &mut Vec<Statement>) {
        let inside = self.scopes.iter().skip(outside).rev();
        for scope in inside {
            for local in scope.iter().rev() {
                output.push(Statement::Drop(*local));
            }
        }
    }
}

/// Whether a statement leaves its block, so that nothing after it runs.
fn ends_block(statement: &Statement) -> bool {
    match statement {
        Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::TailCall(..)
        | Statement::Unwind { .. }
        | Statement::Panic(_) => true,
        Statement::Let(..)
        | Statement::Declare(_)
        | Statement::Set(..)
        | Statement::SetGlobal(..)
        | Statement::If { .. }
        | Statement::Switch { .. }
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Stopped { .. }
        | Statement::SetField { .. }
        | Statement::Dup(_)
        | Statement::Drop(_) => false,
    }
}

/// The operands that a value takes over.
pub(crate) fn taken_over(value: &Value) -> Vec<LocalId> {
    match value {
        Value::New { fields, .. } => fields.clone(),
        Value::Closure(_, captured) => captured.clone(),
        Value::Array(elements) => elements.clone(),
        Value::Copy(_)
        | Value::Number(_)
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
        | Value::Call(..)
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::Field(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::Types(_)
        | Value::Token => Vec::new(),
    }
}

/// Whether a value is borrowed from somewhere else, rather than new.
pub(crate) fn is_borrowed(value: &Value) -> bool {
    match value {
        Value::Copy(_) | Value::Global(_) | Value::Field(..) | Value::Element(..) => true,
        Value::Number(_)
        | Value::Static(_)
        | Value::Arithmetic { .. }
        | Value::Negate { .. }
        | Value::Compare { .. }
        | Value::Not(_)
        | Value::Convert { .. }
        | Value::Wrapping { .. }
        | Value::Bits { .. }
        | Value::Float { .. }
        | Value::Call(..)
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Types(_)
        | Value::Token => false,
    }
}
