//! Whether a local that is read is changed on a way to a read of another local (ARC-14).
//!
//! The scan follows the blocks, `if`, `switch`, loops, and labels of a function, and keeps whether
//! a local has a value and whether the value it was copied from or read from has changed since.
//! Reads of a local after a change on some way are reported, so that a pass that wants to remove a
//! count knows when it may not.

use std::collections::BTreeMap;

use asterion_mir::blocks;
use asterion_mir::{Block, LabelId, LocalId, Statement};

/// Whether a way through the block changes `written` before it reads `read`.
#[must_use]
pub(crate) fn changes_before_read(block: &Block, read: LocalId, written: LocalId) -> bool {
    let mut flow = Flow {
        jumps: BTreeMap::new(),
        bad: false,
        read,
        written,
    };
    flow.block(block, State::Idle);
    flow.bad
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
                let _ = self.block(then, state);
                Some(state)
            }
            Statement::Break(label) => {
                if let Some(jump) = self.jumps.get_mut(label) {
                    jump.breaking = join(jump.breaking, Some(state));
                }
                None
            }
            Statement::Continue(label) => {
                if let Some(jump) = self.jumps.get_mut(label) {
                    jump.continuing = join(jump.continuing, Some(state));
                }
                None
            }
            Statement::TailCall(_, arguments) => {
                for argument in arguments {
                    self.check(*argument, state);
                }
                None
            }
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Unwind { .. }
            | Statement::Return(_)
            | Statement::Drop(_)
            | Statement::Dup(_)
            | Statement::Panic(_) => Some(self.plain(statement, state)),
        }
    }

    fn plain(&mut self, statement: &Statement, mut state: State) -> State {
        match statement {
            Statement::Let(local, value) => {
                for found in blocks::locals_read(value) {
                    self.check(found, state);
                }
                if *local == self.read {
                    state = State::Live;
                } else if *local == self.written {
                    state = state.write();
                }
            }
            Statement::Set(target, value) => {
                self.check(*value, state);
                if *target == self.written {
                    state = state.write();
                }
            }
            Statement::SetGlobal(_, value)
            | Statement::Unwind { value, .. }
            | Statement::Return(value)
            | Statement::Panic(value) => self.check(*value, state),
            Statement::SetField { object, value, .. } => {
                self.check(*value, state);
                self.check(*object, state);
                if *object == self.written {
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
            | Statement::TailCall(..) => {}
        }
        state
    }

    fn loop_statement(&mut self, label: LabelId, body: &Block, state: State) -> Option<State> {
        let mut entry = state;
        let mut breaking = None;
        for _ in 0..4 {
            self.jumps.insert(label, Jump::default());
            let fallthrough = self.block(body, entry);
            let jump = self.jumps.remove(&label).unwrap_or_default();
            breaking = join(breaking, jump.breaking);
            let next = join(join(fallthrough, jump.continuing), Some(state));
            let settled = next == Some(entry);
            if let Some(next) = next {
                entry = next;
            }
            if settled {
                break;
            }
        }
        breaking
    }

    fn check(&mut self, found: LocalId, state: State) {
        if found == self.read && state.changed() {
            self.bad = true;
        }
    }
}
