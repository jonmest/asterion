//! Adds reference counts to MIR (ARC-14): `Dup` where a value gets another owner, and `Drop` where
//! an owner lets go of it. The check of MIR (ARC-19, `verify.rs`) proves the result for every
//! function, on every way through it.
//!
//! # The rule
//!
//! A reference is owned by exactly one local at a time, or by an object, a value outside of
//! functions, or the caller. Each statement does this with the references:
//!
//! - A parameter is borrowed: the caller keeps its reference, and the function never lets go of it.
//!   It can still hand over a reference that a `Dup` added, and is borrowed again afterwards.
//! - `Let` of a new value (a call, a new object, text from the runtime library, a number, a static
//!   object) makes the local the owner of the one reference that the value comes with. A local
//!   that holds objects never gets a number: a `Drop` would take it for an object. One that gets
//!   its value later is declared.
//! - `Let` of a value that is read from somewhere else (`Copy` of a local, `Field`, `Element`, or
//!   `Global`) only borrows it, so the count goes up: a `Dup` right after it makes the local an
//!   owner.
//! - Calls borrow their arguments, of compiled code and of the runtime library alike: no count
//!   changes for them. A function that keeps an argument, in an object or as its result, adds the
//!   reference itself.
//! - Where a value is handed over (to a new object, array, or closure, to `Set`, `SetField`, or
//!   `SetGlobal`, or to the caller with `Return` or `Unwind`), the local keeps its own reference: a
//!   `Dup` right before the statement makes the reference that is handed over. `SetField` lets go
//!   of the old value of the field itself.
//! - `Set` lets go of the old value of the local with a `Drop` first, unless the local was declared
//!   and surely has no value yet on the way to the `Set`.
//! - At the end of a block, each local that the block defined lets go of its value, in the reverse
//!   order of their definitions. `Break` and `Continue` do the same for every block that they
//!   leave, and `Return` for every block of the function. A declared local that surely has no value
//!   yet on that way is left out: there is nothing to let go of.
//! - A call that was stopped gives back zero, so in the block of the `Stopped` after it, its local
//!   has no value. A `Stopped` is about the last call before it that gives a stop signal: a call
//!   of compiled code, or a function of the runtime library that gives back a pair. Only `Let`s of
//!   other values, `Dup`, and `Drop` can come between them. The value that `Stopped` gives is in a local without counts: it holds the one
//!   reference of the result of a `handle`, which the code passes on as it is, to `Unwind` or to
//!   the `Set` of the result of the `handle`.
//! - A variable that can change and that a closure or a clause uses from outside lives in a cell,
//!   an object with one field that its local owns like any other. Reads are `Field`, and changes
//!   are `SetField`, which takes over the new value and lets go of the old one.
//! - A call that never comes back (of a function that never returns, or one whose result is of
//!   type `Never`, which the lowering follows with a `Panic`) ends the way: nothing after it runs,
//!   so nothing after it lets go of anything.
//! - `Panic` ends the program, so it lets go of nothing. `TailCall` lets go of nothing either: the
//!   called function borrows its arguments, so no local may own a reference when it runs, which
//!   the check makes sure of.
//!
//! So a count goes up exactly where a second owner appears (a borrowed value becomes owned, or a
//! value is handed over while the local still needs its own), and goes down exactly where an owner
//! ends (its block ends, or a way out leaves it, or `Set` replaces its value).

use std::collections::BTreeSet;
use std::mem;

use asterion_abi::Returns;

use crate::ends::Ends;
use crate::tree::{Block, Function, LabelId, LocalId, Program, Statement, Value};

/// Adds reference counts to every function of a program.
#[must_use]
pub fn add_counts(mut program: Program) -> Program {
    let ends = Ends::of(&program);
    for function in &mut program.functions {
        add_to_function(function, &ends);
    }
    program
}

fn add_to_function(function: &mut Function, ends: &Ends) {
    let counted: BTreeSet<LocalId> = (0..function.locals.len())
        .filter_map(|position| {
            let local = function.locals.get(position)?;
            let id = LocalId(u32::try_from(position).ok()?);
            local.class.is_counted().then_some(id)
        })
        .collect();
    let mut adder = Adder {
        ends,
        counted,
        scopes: Vec::new(),
        labels: Vec::new(),
        flow: Some(BTreeSet::new()),
        last_call: None,
    };
    let body = mem::take(&mut function.body);
    function.body = adder.block(body, None);
}

/// The declared locals that surely have no value yet on every way that reaches a statement, or
/// `None` if no way reaches it.
type Flow = Option<BTreeSet<LocalId>>;

/// A loop or block that `Break` can leave.
struct Label {
    /// Its label.
    id: LabelId,
    /// How many scopes are outside of it.
    outside: usize,
    /// What holds after it, from the `Break`s that leave it so far.
    after: Flow,
    /// What holds at the start of its next round, from the `Continue`s so far.
    again: Flow,
}

/// The state of the pass in one function.
struct Adder<'ends> {
    /// The calls that never come back.
    ends: &'ends Ends,
    /// The locals that can hold objects.
    counted: BTreeSet<LocalId>,
    /// For each block around the current statement, the locals that it owns, in their order.
    scopes: Vec<Vec<LocalId>>,
    /// The loops and blocks around the current statement, the innermost last.
    labels: Vec<Label>,
    /// What holds before the current statement.
    flow: Flow,
    /// The local of the last call that gives a stop signal, which a `Stopped` after it is about.
    last_call: Option<LocalId>,
}

impl Adder<'_> {
    /// Adds counts to a block, which is a scope of its own. With a label, the label's `Break`s
    /// are collected in `labels` while the block is added to.
    fn block(&mut self, Block(statements): Block, label: Option<LabelId>) -> Block {
        if let Some(id) = label {
            let outside = self.scopes.len();
            self.labels.push(Label {
                id,
                outside,
                after: None,
                again: None,
            });
        }
        self.scopes.push(Vec::new());
        let mut output = Vec::new();
        for statement in statements {
            self.statement(statement, &mut output);
        }
        let owned = self.scopes.pop().unwrap_or_default();
        self.drop_all(&owned, &mut output);
        Block(output)
    }

    fn statement(&mut self, statement: Statement, output: &mut Vec<Statement>) {
        match statement {
            Statement::Let(local, value) => self.define(local, value, output),
            Statement::Declare(local) => {
                if let Some(unset) = &mut self.flow {
                    unset.insert(local);
                }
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
            } => {
                let mut done = self.branches(vec![then, otherwise]).into_iter();
                let (then, otherwise) = (done.next(), done.next());
                output.push(Statement::If {
                    condition,
                    then: then.unwrap_or_default(),
                    otherwise: otherwise.unwrap_or_default(),
                });
            }
            Statement::Switch { value, cases } => {
                let cases = self.branches(cases);
                output.push(Statement::Switch { value, cases });
            }
            Statement::Loop(label, body) => output.push(self.loop_statement(label, body)),
            Statement::Labeled(label, body) => {
                let body = self.block(body, Some(label));
                let after = self.labels.pop().and_then(|label| label.after);
                self.flow = meet(self.flow.take(), after);
                output.push(Statement::Labeled(label, body));
            }
            Statement::Break(label) | Statement::Continue(label) => {
                self.leave(label, &statement, output);
                output.push(statement);
            }
            Statement::Return(value) | Statement::Unwind { value, .. } => {
                self.give(value, output);
                self.drop_scopes(0, output);
                output.push(statement);
                self.flow = None;
            }
            Statement::Stopped {
                value,
                signal,
                then,
            } => output.push(self.stopped(value, signal, then)),
            Statement::TailCall(..) | Statement::Panic(_) => {
                output.push(statement);
                self.flow = None;
            }
            Statement::Dup(_) | Statement::Drop(_) => output.push(statement),
        }
    }

    /// `Set`: the new value gets a reference for the local, which lets go of its old value first,
    /// unless it surely has none.
    fn set(&mut self, local: LocalId, value: LocalId, output: &mut Vec<Statement>) {
        self.give(value, output);
        if self.counted.contains(&local) && !self.is_unset(local) {
            output.push(Statement::Drop(local));
        }
        if let Some(unset) = &mut self.flow {
            unset.remove(&local);
        }
        output.push(Statement::Set(local, value));
    }

    /// `Stopped`, in whose block the call just before has no value.
    fn stopped(&mut self, value: LocalId, signal: LocalId, then: Block) -> Statement {
        let before = self.flow.clone();
        if let (Some(unset), Some(call)) = (&mut self.flow, self.last_call) {
            unset.insert(call);
        }
        let then = self.block(then, None);
        self.flow = meet(before, self.flow.take());
        Statement::Stopped {
            value,
            signal,
            then,
        }
    }

    /// The blocks of an `if` or a `switch`, each from the state before it. Afterwards, the state
    /// is what holds after all of them.
    fn branches(&mut self, blocks: Vec<Block>) -> Vec<Block> {
        let before = self.flow.clone();
        let mut after = None;
        let mut done = Vec::new();
        for block in blocks {
            self.flow.clone_from(&before);
            done.push(self.block(block, None));
            after = meet(after, self.flow.take());
        }
        self.flow = after;
        done
    }

    /// A loop. A declared local may get a value in one round and have it at the start of the next,
    /// so the body is walked from what holds at its start until that settles: each walk only
    /// takes locals out of those that surely have no value, so it settles after at most one walk
    /// more than there are of them. Then the counts are added from what holds at the start of
    /// every round.
    fn loop_statement(&mut self, label: LabelId, body: Block) -> Statement {
        let entry = self.flow.clone();
        let walks = entry.as_ref().map_or(0, BTreeSet::len) + 1;
        for _ in 0..walks {
            let head = self.flow.clone();
            self.block(body.clone(), Some(label));
            let again = self.labels.pop().and_then(|label| label.again);
            let round = meet(self.flow.take(), again);
            self.flow = meet(entry.clone(), round);
            if self.flow == head {
                break;
            }
        }
        let body = self.block(body, Some(label));
        self.flow = self.labels.pop().and_then(|label| label.after);
        Statement::Loop(label, body)
    }

    /// `Let`: the operands that the value takes over get a reference first, and a borrowed value
    /// gets its own reference afterwards.
    fn define(&mut self, local: LocalId, value: Value, output: &mut Vec<Statement>) {
        for taken in taken_over(&value) {
            self.give(taken, output);
        }
        let borrowed = is_borrowed(&value);
        let comes_back = !self.ends.never_returns(&value);
        if gives_signal(&value) {
            self.last_call = Some(local);
        }
        output.push(Statement::Let(local, value));
        if !comes_back {
            self.flow = None;
            return;
        }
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

    /// Whether a local surely has no value yet, or no way reaches the current statement.
    fn is_unset(&self, local: LocalId) -> bool {
        self.flow
            .as_ref()
            .is_none_or(|unset| unset.contains(&local))
    }

    /// Lets go of the values of the blocks that a `Break` or `Continue` leaves, and remembers what
    /// holds after the label that a `Break` leaves.
    fn leave(&mut self, label: LabelId, statement: &Statement, output: &mut Vec<Statement>) {
        let found = self.labels.iter().rposition(|other| other.id == label);
        let outside = found
            .and_then(|position| self.labels.get(position))
            .map_or(0, |label| label.outside);
        self.drop_scopes(outside, output);
        let flow = self.flow.take();
        let Some(label) = found.and_then(|position| self.labels.get_mut(position)) else {
            return;
        };
        if matches!(statement, Statement::Break(_)) {
            label.after = meet(label.after.take(), flow);
        } else {
            label.again = meet(label.again.take(), flow);
        }
    }

    /// Lets go of the values of all blocks inside of the first `outside` ones.
    fn drop_scopes(&self, outside: usize, output: &mut Vec<Statement>) {
        let inside = self.scopes.iter().skip(outside).rev();
        for scope in inside {
            self.drop_all(scope, output);
        }
    }

    /// Lets go of the values of the locals of a scope that have one, the last one first.
    fn drop_all(&self, scope: &[LocalId], output: &mut Vec<Statement>) {
        if self.flow.is_none() {
            return;
        }
        for local in scope.iter().rev() {
            if !self.is_unset(*local) {
                output.push(Statement::Drop(*local));
            }
        }
    }
}

/// What holds after two ways meet: a local surely has no value only if it has none on both.
fn meet(left: Flow, right: Flow) -> Flow {
    match (left, right) {
        (None, other) | (other, None) => other,
        (Some(left), Some(right)) => Some(left.intersection(&right).copied().collect()),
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
        | Value::Token(_) => Vec::new(),
    }
}

/// Whether computing a value gives a stop signal besides it, which a `Stopped` after it checks: a
/// call of compiled code, or of a function of the runtime library that gives back a pair.
pub(crate) fn gives_signal(value: &Value) -> bool {
    match value {
        Value::Call(..) | Value::CallClosure(..) => true,
        Value::Runtime(function, _) => function.returns() == Returns::Pair,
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
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::Field(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::Types(_)
        | Value::Token(_) => false,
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
        | Value::Token(_) => false,
    }
}
