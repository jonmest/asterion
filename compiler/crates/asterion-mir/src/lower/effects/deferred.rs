//! `defer` (EXP-33): deferred code runs however its block ends, except by a panic (MODE-26). It is
//! lowered again at each way out: at the end of the block, before `break`, `continue`, and
//! `return`, and where a stop signal leaves the block. A handler further out cannot stop it: a stop
//! signal that would leave it is a panic (EXP-36), as on JavaScript.

use asterion_core::ExprId;

use crate::lower::effects::exits::Exit;
use crate::lower::function::Lowering;
use crate::problem::{Lowered, Problem};
use crate::tree::{Class, LabelId, Statement, Value};

/// How far a way out leaves.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Target {
    /// To the end, or the next round, of the loop with the label.
    Loop(LabelId),
    /// Out of the function.
    Function,
}

impl Lowering<'_, '_> {
    /// `defer code`: remembers the code for the ways out of the innermost block.
    pub(crate) fn defer(&mut self, code: ExprId) {
        if let Some(Exit::Deferred(deferred)) = self.exits.last_mut() {
            deferred.push(code);
        }
    }

    /// Runs the deferred code of the innermost block at its end, and forgets it.
    pub(crate) fn end_deferred(&mut self) -> Lowered<()> {
        let position = self.exits.len().checked_sub(1);
        let position = position.ok_or(Problem::Broken("a block without deferred code"))?;
        self.run_deferred(position)?;
        self.exits.truncate(position);
        Ok(())
    }

    /// Runs the deferred code of the blocks that a way out leaves.
    pub(crate) fn leave_deferred(&mut self, target: Target) -> Lowered<()> {
        let exits = self.exits.clone();
        for (position, exit) in exits.iter().enumerate().rev() {
            match (exit, target) {
                (Exit::Loop(label), Target::Loop(target)) if *label == target => return Ok(()),
                (Exit::Barrier, _) => return Ok(()),
                (Exit::Deferred(_), _) => self.run_deferred(position)?,
                (Exit::Loop(_) | Exit::Handle(_) | Exit::Leave(_), _) => {}
            }
        }
        Ok(())
    }

    /// Lowers the deferred code of the block at `position` among the exits, the last first, as if
    /// the exits from there on were not around it.
    pub(crate) fn run_deferred(&mut self, position: usize) -> Lowered<()> {
        let Some(Exit::Deferred(deferred)) = self.exits.get(position).cloned() else {
            return Err(Problem::Broken("no deferred code at this place"));
        };
        let kept = self.exits.split_off(position);
        self.exits.push(Exit::Barrier);
        let mut result = Ok(());
        for code in deferred.iter().rev() {
            result = self.expression(*code).map(|_| ());
            if result.is_err() {
                break;
            }
        }
        self.exits.truncate(position);
        self.exits.extend(kept);
        result
    }

    /// A handler further out stopped deferred code: a panic, as on JavaScript.
    pub(crate) fn stopped_deferred_code(&mut self) -> Lowered<()> {
        let message = self
            .context
            .text("a handler stopped the code of a `defer`")?;
        let message = self.local_value("message", Class::Object, Value::Static(message))?;
        self.emit(Statement::Panic(message));
        Ok(())
    }
}
