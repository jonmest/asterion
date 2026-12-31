//! The turn of a `handle` whose clauses tasks may run at the same time (EFF-33): while a clause
//! has it, no other clause of the same `handle` runs. A clause takes it when it begins, and gives it
//! back when it calls `resume`, and when it ends however it ends. While its task waits, the runtime
//! library lets others have the turn. The types of a call cannot say when that is: a row variable may
//! or may not stand for `Async`, and a function that waits also changes variables before and after.
//!
//! A `handle` gets a turn when a clause uses a variable from outside that can change, directly or
//! through a function value or a value whose type is not known here, which may share one, the `handle` does not handle `Async` itself, and
//! the code that it handles can run tasks: a call in it has `Async` or a row variable, which can
//! stand for `Async`. Other code runs its clauses one at a time anyway.
//! The runtime library decides at each take whether tasks run at the same time: in a simulation and
//! outside of tasks, the turn costs a call and changes nothing.

use asterion_abi::RuntimeFunction;
use asterion_core::{Body, Expr, ExprId, Handler, Ty};

use crate::code::children;
use crate::code::function::Lowering;
use crate::problem::Lowered;
use crate::types;
use asterion_mir::Value;
use asterion_mir::{Class, LocalId};
use asterion_span::ItemId;

impl Lowering<'_, '_> {
    /// A new turn for a `handle` of the code `value` with these handlers, if its clauses need one.
    pub(crate) fn turn_for(
        &mut self,
        handlers: &[Handler],
        value: ExprId,
    ) -> Lowered<Option<LocalId>> {
        let async_effect = self.context.core.async_effect;
        let handles_async = handlers.iter().any(|handler| {
            let ty = &self.body.variables[handler.variable].ty;
            is_effect(ty, async_effect)
        });
        if handles_async || !can_run_tasks(self.body, value, async_effect)? {
            return Ok(None);
        }
        let mut needs = false;
        let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
        for clause in clauses {
            let free = self.free_variables(&clause.parameters, clause.value)?;
            needs |= free.iter().any(|variable| {
                let ty = &self.body.variables[*variable].ty;
                self.is_cell(*variable) || ty.can_be_function()
            });
        }
        if !needs {
            return Ok(None);
        }
        let made = Value::Runtime(RuntimeFunction::TurnNew, Vec::new());
        Ok(Some(self.local_value("turn", Class::Object, made)?))
    }

    /// Takes the turn of the clause that is lowered, if it has one.
    pub(crate) fn take_turn(&mut self) -> Lowered<()> {
        self.turn_call(RuntimeFunction::TurnTake, self.turn)
    }

    /// Gives back the turn of the clause that is lowered, if it has one.
    pub(crate) fn give_turn(&mut self) -> Lowered<()> {
        self.turn_call(RuntimeFunction::TurnGive, self.turn)
    }

    fn turn_call(&mut self, function: RuntimeFunction, turn: Option<LocalId>) -> Lowered<()> {
        if let Some(turn) = turn {
            self.local_value(
                "turned",
                Class::Number,
                Value::Runtime(function, vec![turn]),
            )?;
        }
        Ok(())
    }
}

/// Whether a type is this effect. A program can have another one with the same name.
fn is_effect(ty: &Ty, effect: Option<ItemId>) -> bool {
    matches!(ty, Ty::Effect { id, .. } if Some(*id) == effect)
}

/// Whether code can run tasks, which may run clauses of a `handle` around it at the same time: a
/// call or an operation in it has `Async`, or a row variable.
fn can_run_tasks(body: &Body, id: ExprId, async_effect: Option<ItemId>) -> Lowered<bool> {
    let mut left = vec![id];
    while let Some(id) = left.pop() {
        let expression = &body.expressions[id];
        if let Expr::Call { effects, .. }
        | Expr::Apply { effects, .. }
        | Expr::BuiltIn { effects, .. }
        | Expr::Perform { effects, .. } = expression
        {
            let row = types::effects_of(&effects.row)?;
            if row
                .iter()
                .any(|effect| is_effect(effect, async_effect) || matches!(effect, Ty::Parameter(_)))
            {
                return Ok(true);
            }
        }
        left.extend(children::children(expression));
    }
    Ok(false)
}
