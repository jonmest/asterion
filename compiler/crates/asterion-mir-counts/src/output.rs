//! What the walk of `counts.rs` writes, and what it asks of single statements.

use asterion_mir::blocks;
use asterion_mir::{Block, LocalId, Statement};

use crate::about;

/// The changes of counts right before a statement and right after it.
pub(crate) struct Counts {
    pub(crate) before: Vec<Statement>,
    pub(crate) after: Vec<Statement>,
}

/// The statements of a block, the last one first.
#[derive(Default)]
pub(crate) struct Backwards(Vec<Statement>);

impl Backwards {
    pub(crate) fn push(&mut self, statement: Statement) {
        self.0.push(statement);
    }

    pub(crate) fn around(&mut self, statement: Statement, counts: Counts) {
        self.0.extend(counts.after.into_iter().rev());
        self.0.push(statement);
        self.0.extend(counts.before.into_iter().rev());
    }

    pub(crate) fn finish(self) -> Block {
        Block(self.0.into_iter().rev().collect())
    }
}

/// Whether nothing in the block runs after a statement.
pub(crate) fn leaves(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(..)
    )
}

/// The locals that a statement without blocks only reads, once for each time.
pub(crate) fn lent_by(statement: &Statement) -> Vec<LocalId> {
    let mut lent = read_by(statement);
    for local in about::taken_by(statement) {
        if let Some(position) = lent.iter().position(|other| *other == local) {
            lent.remove(position);
        }
    }
    lent
}

/// The locals that a statement without blocks reads or takes over, once for each time.
fn read_by(statement: &Statement) -> Vec<LocalId> {
    match statement {
        Statement::Let(_, value) => blocks::locals_read(value),
        Statement::SetField { object, value, .. } => vec![*object, *value],
        Statement::TrySet {
            array,
            position,
            first,
            second,
            ..
        } => {
            let mut locals = vec![*array, *position, *first];
            locals.extend(second.iter().copied());
            locals
        }
        Statement::TryPush {
            array,
            first,
            second,
            objects,
            ..
        } => {
            let mut locals = vec![*array, *first];
            locals.extend(second.iter().copied());
            locals.extend(objects.iter().copied());
            locals
        }
        Statement::Declare(_)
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
        | Statement::Stopped { .. }
        | Statement::Unwind { .. }
        | Statement::Panic(..)
        | Statement::Dup(_)
        | Statement::Drop(_) => about::taken_by(statement),
    }
}
