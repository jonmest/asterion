//! `defer` (EXP-33): deferred code runs however its block ends, except by a panic (MODE-26). It is
//! lowered again at each way out: at the end of the block, before `break`, `continue`, and
//! `return`, and where a stop signal leaves the block. A handler further out cannot stop it: a stop
//! signal that would leave it is a panic (EXP-36), as on JavaScript. Deferred code that has effects
//! tells the runtime library when it runs, so that a task is not cancelled in it (EFF-36).

use asterion_abi::RuntimeFunction;
use asterion_core::{Body, Expr, ExprId};

use crate::lower::code::children;
use crate::lower::code::function::Lowering;
use crate::lower::effects::exits::Exit;
use crate::lower::types;
use crate::problem::{Lowered, Problem};
use crate::tree::{Class, LabelId, LocalId, Statement};
use crate::values::Value;

/// A stop that leaves a block with deferred code: its value and signal (ARC-26).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stopping {
    pub(crate) value: LocalId,
    pub(crate) signal: LocalId,
}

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
        self.run_deferred(position, None)?;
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
                (Exit::Deferred(_), _) => self.run_deferred(position, None)?,
                (Exit::Loop(_) | Exit::Handle(_) | Exit::Leave(_), _) => {}
            }
        }
        Ok(())
    }

    /// Lowers the deferred code of the block at `position` among the exits, the last first, as if
    /// the exits from there on were not around it. `stopping` is the stop that leaves the block, if
    /// one does: if the task is cancelled while the code runs, the runtime library lets go of its
    /// value, since the stop of the task goes on in its place.
    pub(crate) fn run_deferred(
        &mut self,
        position: usize,
        stopping: Option<Stopping>,
    ) -> Lowered<()> {
        let Some(Exit::Deferred(deferred)) = self.exits.get(position).cloned() else {
            return Err(Problem::Broken("no deferred code at this place"));
        };
        let kept = self.exits.split_off(position);
        self.exits.push(Exit::Barrier);
        let marked = deferred.iter().any(|code| has_effects(self.body, *code));
        if marked {
            self.local_value(
                "entered",
                Class::Number,
                Value::Runtime(RuntimeFunction::DeferEnter, vec![]),
            )?;
        }
        let mut result = Ok(());
        for code in deferred.iter().rev() {
            result = self.expression(*code).map(|_| ());
            if result.is_err() {
                break;
            }
        }
        self.exits.truncate(position);
        if marked && result.is_ok() {
            // A task that was cancelled while the code ran stops now, as if its block had ended
            // with the signal.
            result = self.leave_deferred_code(stopping);
        }
        self.exits.extend(kept);
        result
    }

    /// Tells the runtime library that deferred code with effects ended, with the stop that leaves
    /// the block, if any, and stops the task if it was cancelled meanwhile.
    fn leave_deferred_code(&mut self, stopping: Option<Stopping>) -> Lowered<()> {
        let arguments = if let Some(Stopping { value, signal }) = stopping {
            vec![value, signal]
        } else {
            let none = self.local_value("none", Class::Number, Value::Number(0))?;
            vec![none, none]
        };
        let leave = Value::Runtime(RuntimeFunction::DeferLeave, arguments);
        self.local_value("left", Class::Number, leave)?;
        self.check_stop()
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

/// Whether code calls something with effects, which can wait, outside of its closures.
fn has_effects(body: &Body, code: ExprId) -> bool {
    let mut left = vec![code];
    while let Some(id) = left.pop() {
        let expression = &body.expressions[id];
        if let Expr::Closure { .. } = expression {
            continue;
        }
        if let Expr::Call { effects, .. }
        | Expr::Apply { effects, .. }
        | Expr::BuiltIn { effects, .. }
        | Expr::Perform { effects, .. } = expression
            && types::effects_of(&effects.row).is_ok_and(|row| !row.is_empty())
        {
            return true;
        }
        left.extend(children::children(expression));
    }
    false
}
