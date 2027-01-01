//! What the check after a call does with a stop.
//!
//! Most checks only pass it on to the caller of the function. Then the code of the call needs no way to the check: what stops
//! in it can leave the function by itself. A check for a `handle` asks whether the stop is meant for that. A panic never
//! is (MODE-26), so it goes on all the same. Only deferred code has to know of everything.

use std::collections::BTreeSet;

use asterion_mir::{Block, Compared, Comparison, LocalId, Statement, Value, ownership};

/// What a check passes on without doing anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PassedOn {
    Nothing,
    /// Every panic. Another stop can end there.
    Panics,
    Everything,
}

/// What a check passes on. `is_token` says of a local whether it has the address that stands for a `handle`.
pub(super) fn passed_on(check: &Statement, is_token: &impl Fn(LocalId) -> bool) -> PassedOn {
    let Statement::Stopped {
        value,
        signal,
        then: Block(then),
    } = check
    else {
        return PassedOn::Nothing;
    };
    let mut panic = Panic {
        passed: Statement::Unwind {
            value: *value,
            signal: *signal,
        },
        signal: *signal,
        is_token,
        fails: BTreeSet::new(),
    };
    if then.as_slice() == [panic.passed.clone()] {
        PassedOn::Everything
    } else if panic.runs(then) == Some(End::PassedOn) {
        PassedOn::Panics
    } else {
        PassedOn::Nothing
    }
}

/// How the code of a check ends for a panic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    PassedOn,
    /// Something else happens.
    Other,
}

/// Follows a panic through a check.
struct Panic<'check, F> {
    /// The statement that passes it on.
    passed: Statement,
    signal: LocalId,
    is_token: &'check F,
    /// The answers that are no for a panic: whether its signal is that of a `handle`.
    fails: BTreeSet<LocalId>,
}

impl<F: Fn(LocalId) -> bool> Panic<'_, F> {
    /// `None` if the code goes on after the statements.
    fn runs(&mut self, statements: &[Statement]) -> Option<End> {
        for statement in statements {
            if *statement == self.passed {
                return Some(End::PassedOn);
            }
            if let Statement::Let(local, value) = statement
                && ownership::is_pure(value)
            {
                if self.asks_for_a_handle(value) {
                    self.fails.insert(*local);
                }
            } else if let Statement::If {
                condition,
                otherwise: Block(otherwise),
                ..
            } = statement
                && self.fails.contains(condition)
            {
                if let Some(end) = self.runs(otherwise) {
                    return Some(end);
                }
            } else {
                return Some(End::Other);
            }
        }
        None
    }

    fn asks_for_a_handle(&self, value: &Value) -> bool {
        let Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Word,
            left,
            right,
        } = value
        else {
            return false;
        };
        let is_token = self.is_token;
        *left == self.signal && is_token(*right) || *right == self.signal && is_token(*left)
    }
}
