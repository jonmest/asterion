//! What some code does, to know whether other code can run between its rounds.

use std::collections::BTreeSet;
use std::slice;

use asterion_abi::{Returns, RuntimeFunction};
use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, LabelId, LocalId, Statement, Value};

/// Something that is true for some code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Mark {
    /// It does something that others can see, or calls code of which nobody knows what it does.
    Acts,
    /// It can panic.
    Fails,
    /// It can panic in a way that `quiet.rs` cannot turn into a jump.
    FailsAloud,
    /// Where it panics, code of the same function runs, such as deferred code.
    Checked,
    /// It has a loop, which may never end.
    Loops,
    /// It can leave the code around it: with `break`, `continue`, or `return`.
    Leaves,
}

/// What some code does.
#[derive(Debug, Default)]
pub(super) struct Scan {
    pub(super) marks: BTreeSet<Mark>,
    /// The locals that it reads.
    pub(super) reads: BTreeSet<LocalId>,
    /// The locals that it gives a value.
    pub(super) gives: BTreeSet<LocalId>,
    /// The labels of the blocks around the current statement that are a part of the code.
    around: Vec<LabelId>,
}

/// How computing a value can end.
enum Ends {
    /// With a value, and nobody sees that it was computed.
    Calmly,
    /// With a value or a panic.
    MaybeInPanic(Mark),
    Unknown,
}

impl Scan {
    pub(super) fn of(statements: &[Statement]) -> Self {
        let mut scan = Self::default();
        scan.block(statements);
        scan
    }

    pub(super) fn has(&self, mark: Mark) -> bool {
        self.marks.contains(&mark)
    }

    /// Whether neither of two codes gives a local a value that the other one names.
    pub(super) fn is_apart_from(&self, other: &Self) -> bool {
        let gives = |one: &Self, other: &Self| {
            let mut given = one.gives.iter();
            given.any(|local| other.reads.contains(local) || other.gives.contains(local))
        };
        !gives(self, other) && !gives(other, self)
    }

    fn mark(&mut self, mark: Mark) {
        self.marks.insert(mark);
    }

    fn block(&mut self, statements: &[Statement]) {
        if always_fails(statements) {
            // It runs once at most, and then the program is over or the loops run again (`quiet.rs`).
            self.mark(Mark::Fails);
            self.only_names(statements);
            return;
        }
        let mut left = statements.iter().peekable();
        while let Some(statement) = left.next() {
            if let Statement::Let(_, value) = statement {
                self.names(statement);
                let then = left.next_if(|next| matches!(next, Statement::Stopped { .. }));
                self.value(value, then);
                continue;
            }
            self.statement(statement);
        }
    }

    fn value(&mut self, value: &Value, then: Option<&Statement>) {
        match (ends(value), then) {
            (Ends::Calmly, None) => {}
            // A calculation that only jumps away if its result does not fit.
            (Ends::Calmly, Some(_)) if ownership::stops_quietly(value) => {}
            (Ends::MaybeInPanic(mark), then) => {
                self.mark(Mark::Fails);
                self.mark(mark);
                if let Some(then) = then {
                    self.mark(Mark::Checked);
                    self.only_names(slice::from_ref(then));
                }
            }
            (Ends::Calmly, Some(_)) | (Ends::Unknown, _) => self.mark(Mark::Acts),
        }
    }

    fn statement(&mut self, statement: &Statement) {
        self.names(statement);
        match statement {
            Statement::Loop(label, Block(body)) => {
                self.mark(Mark::Loops);
                self.inside(*label, body);
            }
            Statement::Labeled(label, Block(body)) => self.inside(*label, body),
            Statement::If { .. } | Statement::Switch { .. } => {
                for Block(inner) in blocks::inner_blocks(statement) {
                    self.block(inner);
                }
            }
            Statement::Break(label) | Statement::Continue(label) => {
                if !self.around.contains(label) {
                    self.mark(Mark::Leaves);
                }
            }
            Statement::Further(_) | Statement::Return(_) | Statement::Unwind { .. } => {
                self.mark(Mark::Leaves);
            }
            Statement::Panic(..) => self.mark(Mark::Fails),
            Statement::Declare(_) | Statement::Set(..) => {}
            Statement::Let(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Stopped { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => self.mark(Mark::Acts),
        }
    }

    fn inside(&mut self, label: LabelId, body: &[Statement]) {
        self.around.push(label);
        self.block(body);
        self.around.pop();
    }

    fn only_names(&mut self, statements: &[Statement]) {
        for statement in statements {
            self.names(statement);
            for Block(inner) in blocks::inner_blocks(statement) {
                self.only_names(inner);
            }
        }
    }

    /// Notes the locals of a statement, without those inside of its blocks.
    fn names(&mut self, statement: &Statement) {
        match statement {
            Statement::Let(local, value) => {
                self.gives.insert(*local);
                self.reads.extend(blocks::locals_read(value));
            }
            Statement::Set(local, value) => {
                self.gives.insert(*local);
                self.reads.insert(*value);
            }
            Statement::Declare(local) => {
                self.gives.insert(*local);
            }
            Statement::Stopped { value, signal, .. } => self.gives.extend([*value, *signal]),
            Statement::TrySet {
                changed, result, ..
            }
            | Statement::TryPush {
                changed, result, ..
            } => {
                self.gives.extend([*changed, *result]);
                let mut locals = blocks::locals_of(statement);
                locals.retain(|local| local != changed && local != result);
                self.reads.extend(locals);
            }
            Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Further(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => self.reads.extend(blocks::locals_of(statement)),
        }
    }
}

fn ends(value: &Value) -> Ends {
    // The address of a place on the stack says which `handle` it is.
    if matches!(value, Value::Token(_)) {
        return Ends::Unknown;
    }
    if ownership::is_pure(value)
        || ownership::stops_quietly(value)
        || is_push(value)
        || makes_array_only(value)
    {
        return Ends::Calmly;
    }
    if matches!(value, Value::Arithmetic { .. } | Value::Negate { .. }) {
        // Floats always fit.
        if ownership::gives_signal(value) {
            Ends::MaybeInPanic(Mark::Fails)
        } else {
            Ends::Calmly
        }
    } else if matches!(value, Value::Bits { .. }) {
        Ends::MaybeInPanic(Mark::FailsAloud)
    } else {
        Ends::Unknown
    }
}

/// Whether a value is an array with one element more. Arrays never change for who has the old one.
fn is_push(value: &Value) -> bool {
    matches!(
        value,
        Value::Runtime(
            RuntimeFunction::ArrayPushOwned | RuntimeFunction::ArrayPushOwnedWide,
            _
        )
    )
}

/// Whether a value only reads its arguments and makes an array, without a call, a panic, or a change
/// that another task can see.
fn makes_array_only(value: &Value) -> bool {
    matches!(
        value,
        Value::Runtime(function, _)
            if matches!(
                function,
                RuntimeFunction::ArrayNew
                    | RuntimeFunction::ArrayNewWide
                    | RuntimeFunction::ArrayWithRoom
                    | RuntimeFunction::ArraySliceOwned
                    | RuntimeFunction::ArraySliceOwnedWide
                    | RuntimeFunction::ArrayTakeOwned
                    | RuntimeFunction::ArrayTakeOwnedWide
                    | RuntimeFunction::ArrayReverse
                    | RuntimeFunction::ArrayReverseWide
                    | RuntimeFunction::ArrayConcatOwned
                    | RuntimeFunction::ArrayConcatOwnedWide
            )
    )
}

/// Whether each way through a block ends in a panic.
pub(super) fn always_fails(statements: &[Statement]) -> bool {
    let panics = |statement: &Statement| {
        matches!(statement, Statement::Panic(..))
            || matches!(statement, Statement::Let(_, Value::Runtime(function, _))
                if function.returns() == Returns::Panic)
    };
    let end = statements.iter().position(panics);
    end.is_some_and(|end| !statements.iter().take(end).any(leaves))
}

/// Whether a statement can go on somewhere else than at the next one.
fn leaves(statement: &Statement) -> bool {
    let inner = blocks::inner_blocks(statement).into_iter();
    matches!(
        statement,
        Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
    ) || inner
        .into_iter()
        .any(|Block(inner)| inner.iter().any(leaves))
}
