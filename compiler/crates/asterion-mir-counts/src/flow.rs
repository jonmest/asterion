//! Whether a local that is read is changed on a way to a read of another local (ARC-14).
//!
//! The scan follows the blocks, `if`, `switch`, loops, and labels of a function, and keeps whether
//! a local has a value and whether the value it was copied from or read from has changed since.
//! Reads of a local after a change on some way are reported, so that a pass that wants to remove a
//! count knows when it may not.

use std::collections::{BTreeMap, BTreeSet};

use asterion_abi::RuntimeFunction;
use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, LabelId, LocalId, Statement, Value};

/// Whether a way through the block changes `written` before it reads `read`.
#[must_use]
pub(crate) fn changes_before_read(
    block: &Block,
    parameters: &[LocalId],
    read: LocalId,
    written: LocalId,
) -> bool {
    let aliases = aliases_of(block, parameters, written);
    let mut flow = Flow {
        jumps: BTreeMap::new(),
        bad: false,
        read,
        written,
        aliases,
    };
    flow.block(block, State::Idle);
    flow.bad
}

/// Whether a function of the runtime library changes its first argument in place, or what is inside.
fn changes_argument(function: RuntimeFunction) -> bool {
    matches!(
        function,
        RuntimeFunction::ArrayPushOwned
            | RuntimeFunction::ArrayConcatOwned
            | RuntimeFunction::ArrayWithOwned
            | RuntimeFunction::ArrayTakeOwned
            | RuntimeFunction::ArrayInsertOwned
            | RuntimeFunction::ArrayRemoveOwned
            | RuntimeFunction::MapPutOwned
            | RuntimeFunction::MapWithoutOwned
            | RuntimeFunction::TextAppendOwned
            | RuntimeFunction::EmptyPlace
    )
}

/// The locals that can hold the same object as `written`: copies both ways, `Set` both ways,
/// and all parameters together because a caller can pass one object for two parameters.
fn aliases_of(block: &Block, parameters: &[LocalId], written: LocalId) -> BTreeSet<LocalId> {
    let mut aliases = BTreeSet::new();
    aliases.insert(written);
    if parameters.contains(&written) {
        aliases.extend(parameters.iter().copied());
    }
    let mut changed = true;
    while changed {
        changed = false;
        if aliases.iter().any(|local| parameters.contains(local))
            && parameters.iter().any(|local| aliases.insert(*local))
        {
            changed = true;
        }
        for statement in statements_in(block) {
            let edge = match statement {
                Statement::Let(local, Value::Copy(source)) => Some((*local, *source)),
                Statement::Set(target, source) => Some((*target, *source)),
                Statement::Let(..)
                | Statement::Declare(_)
                | Statement::SetGlobal(..)
                | Statement::If { .. }
                | Statement::Switch { .. }
                | Statement::Loop(..)
                | Statement::Labeled(..)
                | Statement::Break(_)
                | Statement::Continue(_)
                | Statement::Return(_)
                | Statement::Stopped { .. }
                | Statement::Unwind { .. }
                | Statement::SetField { .. }
                | Statement::Panic(_)
                | Statement::Dup(_)
                | Statement::Drop(_) => None,
            };
            let Some((one, other)) = edge else {
                continue;
            };
            if aliases.contains(&one) && aliases.insert(other) {
                changed = true;
            }
            if aliases.contains(&other) && aliases.insert(one) {
                changed = true;
            }
        }
    }
    aliases
}

fn statements_in(block: &Block) -> Vec<&Statement> {
    let mut all = Vec::new();
    collect(block, &mut all);
    all
}

fn collect<'code>(block: &'code Block, all: &mut Vec<&'code Statement>) {
    for statement in &block.0 {
        all.push(statement);
        for inner in blocks::inner_blocks(statement) {
            collect(inner, all);
        }
    }
}

/// How a local that is tracked stands: without a value, with its first value, or after its source
/// changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum State {
    /// It has no value yet.
    #[default]
    Idle,
    /// It has a value that its source can still be read for.
    Live,
    /// Its source changed since it got its value.
    Changed,
}

impl State {
    fn changed(self) -> bool {
        self == State::Changed
    }

    fn write(self) -> State {
        match self {
            State::Idle => State::Idle,
            State::Live | State::Changed => State::Changed,
        }
    }
}

fn join(left: Option<State>, right: Option<State>) -> Option<State> {
    match (left, right) {
        (None, state) | (state, None) => state,
        (Some(left), Some(right)) => Some(join_state(left, right)),
    }
}

fn join_state(left: State, right: State) -> State {
    match (left, right) {
        (State::Idle, other) | (other, State::Idle) => other,
        (State::Changed, _) | (_, State::Changed) => State::Changed,
        (State::Live, State::Live) => State::Live,
    }
}

/// Where `Break` and `Continue` go for a label.
#[derive(Default)]
struct Jump {
    breaking: Option<State>,
    continuing: Option<State>,
}

struct Flow {
    jumps: BTreeMap<LabelId, Jump>,
    bad: bool,
    read: LocalId,
    written: LocalId,
    aliases: BTreeSet<LocalId>,
}

impl Flow {
    fn block(&mut self, Block(statements): &Block, mut state: State) -> Option<State> {
        for statement in statements {
            state = self.statement(statement, state)?;
        }
        Some(state)
    }

    fn statement(&mut self, statement: &Statement, state: State) -> Option<State> {
        match statement {
            Statement::If {
                condition,
                then,
                otherwise,
            } => {
                self.check(*condition, state);
                let left = self.block(then, state);
                let right = self.block(otherwise, state);
                join(left, right)
            }
            Statement::Switch { value, cases } => {
                self.check(*value, state);
                let mut result = None;
                for case in cases {
                    result = join(result, self.block(case, state));
                }
                result
            }
            Statement::Labeled(label, body) => {
                self.jumps.insert(*label, Jump::default());
                let normal = self.block(body, state);
                let jump = self.jumps.remove(label).unwrap_or_default();
                join(normal, jump.breaking)
            }
            Statement::Loop(label, body) => self.loop_statement(*label, body, state),
            Statement::Stopped { then, .. } => {
                let stopped = self.block(then, state);
                join(Some(state), stopped)
            }
            Statement::Break(label) | Statement::Continue(label) => {
                self.leave(statement, *label, state)
            }
            Statement::Unwind { value, .. }
            | Statement::Return(value)
            | Statement::Panic(value) => {
                self.check(*value, state);
                None
            }
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Drop(_)
            | Statement::Dup(_) => Some(self.plain(statement, state)),
        }
    }

    fn leave(&mut self, statement: &Statement, label: LabelId, state: State) -> Option<State> {
        let jump = self.jumps.get_mut(&label)?;
        if matches!(statement, Statement::Continue(_)) {
            jump.continuing = join(jump.continuing, Some(state));
        } else {
            jump.breaking = join(jump.breaking, Some(state));
        }
        None
    }

    fn plain(&mut self, statement: &Statement, mut state: State) -> State {
        match statement {
            Statement::Let(local, value) => {
                for found in blocks::locals_read(value) {
                    self.check(found, state);
                }
                // The new object can be changed, and the local that is read from then on counts as one
                // that may be gone (`asterion-mir-verify`), so it needs a reference of its own.
                let taken = ownership::taken_over(value);
                let is_taken = taken.iter().any(|local| self.aliases.contains(local));
                if is_taken || self.changes_value(value) {
                    state = state.write();
                }
                if *local == self.read {
                    state = State::Live;
                } else if *local == self.written {
                    state = state.write();
                }
            }
            Statement::Set(target, value) => {
                self.check(*value, state);
                if self.aliases.contains(target) {
                    state = state.write();
                }
            }
            Statement::SetGlobal(_, value) => {
                self.check(*value, state);
                if self.aliases.contains(value) {
                    state = state.write();
                }
            }
            Statement::SetField { object, value, .. } => {
                self.check(*value, state);
                self.check(*object, state);
                if self.aliases.contains(object) || self.aliases.contains(value) {
                    state = state.write();
                }
            }
            Statement::Drop(local) => {
                if *local == self.written {
                    state = state.write();
                }
                if *local == self.read {
                    state = State::Idle;
                }
            }
            Statement::Dup(local) => self.check(*local, state),
            Statement::Declare(_)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Labeled(..)
            | Statement::Loop(..)
            | Statement::Stopped { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(_) => {}
        }
        state
    }

    /// Whether computing a value changes the local that is written.
    fn changes_value(&self, value: &Value) -> bool {
        match value {
            Value::Runtime(function, arguments) if changes_argument(*function) => arguments
                .first()
                .is_some_and(|first| self.aliases.contains(first)),
            Value::Call(_, arguments) | Value::CallClosure(_, arguments) => arguments
                .iter()
                .any(|argument| self.aliases.contains(argument)),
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
            | Value::Runtime(..)
            | Value::New { .. }
            | Value::Reusable { .. }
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

    fn loop_statement(&mut self, label: LabelId, body: &Block, state: State) -> Option<State> {
        let mut entry = state;
        let mut breaking = None;
        let mut settled = false;
        for _ in 0..64 {
            self.jumps.insert(label, Jump::default());
            let fallthrough = self.block(body, entry);
            let jump = self.jumps.remove(&label).unwrap_or_default();
            breaking = join(breaking, jump.breaking);
            let next = join(join(fallthrough, jump.continuing), Some(state));
            settled = next == Some(entry);
            if let Some(next) = next {
                entry = next;
            }
            if settled {
                break;
            }
        }
        if !settled {
            self.bad = true;
        }
        breaking
    }

    fn check(&mut self, found: LocalId, state: State) {
        if found == self.read && state.changed() {
            self.bad = true;
        }
    }
}
