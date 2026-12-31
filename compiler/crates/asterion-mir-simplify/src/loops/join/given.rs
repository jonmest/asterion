//! Which variables have a value at some place, so that somebody can keep it.

use std::collections::BTreeMap;

use asterion_mir::blocks;
use asterion_mir::{Function, LocalId, Statement};

use crate::fresh;

/// What is known of the locals at some place in a function.
#[derive(Debug, Clone, Default)]
pub(super) struct Given(BTreeMap<LocalId, Has>);

/// Whether a local has a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Has {
    Value,
    /// It was declared, and nothing gave it a value.
    Nothing,
}

impl Given {
    /// What is known at the start of a function.
    pub(super) fn at_start(function: &Function) -> Self {
        let parameters = function.parameters.iter();
        Self(parameters.map(|local| (*local, Has::Value)).collect())
    }

    /// Whether a local has a value. `None` if only some ways gave it one.
    pub(super) fn of(&self, local: LocalId) -> Option<Has> {
        self.0.get(&local).copied()
    }

    /// Goes on over some statements.
    pub(super) fn follow(&mut self, statements: &[Statement]) {
        for statement in statements {
            self.follow_one(statement);
        }
    }

    /// Goes on over a statement. Also what holds inside of a loop, whose earlier rounds ran already.
    pub(super) fn follow_one(&mut self, statement: &Statement) {
        if let Statement::Let(local, _) | Statement::Set(local, _) = statement {
            self.0.insert(*local, Has::Value);
        } else if let Statement::Declare(local) = statement {
            self.0.insert(*local, Has::Nothing);
        }
        for inner in blocks::inner_blocks(statement) {
            for local in fresh::set_in(inner) {
                if self.of(local) == Some(Has::Nothing) {
                    self.0.remove(&local);
                }
            }
        }
    }
}
