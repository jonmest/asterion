//! The turn of a `handle` whose clauses tasks may run at the same time (EFF-33): while a clause
//! has it, no other clause of the same `handle` runs. A clause takes it when it begins, and gives it
//! back when it calls `resume`, when it ends however it ends, and around a call that can wait,
//! which is one whose effects have `Async`. So a clause never holds the turn while it waits.
//!
//! A `handle` gets a turn when a clause uses a variable from outside that can change, directly or
//! through a function value, which may share one, and the `handle` does not handle `Async` itself.
//! The runtime library decides at each take whether tasks run at the same time: in a simulation and
//! outside of tasks, the turn costs a call and changes nothing.

use asterion_abi::RuntimeFunction;
use asterion_core::{Effects, Handler, Ty};

use crate::lower::function::Lowering;
use crate::lower::types;
use crate::problem::Lowered;
use crate::tree::{Class, LocalId, Value};

impl Lowering<'_, '_> {
    /// A new turn for a `handle` with these handlers, if its clauses need one.
    pub(crate) fn turn_for(&mut self, handlers: &[Handler]) -> Lowered<Option<LocalId>> {
        let handles_async = handlers.iter().any(|handler| {
            let ty = &self.body.variables[handler.variable].ty;
            is_async(ty)
        });
        if handles_async {
            return Ok(None);
        }
        let mut needs = false;
        let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
        for clause in clauses {
            let free = self.free_variables(&clause.parameters, clause.value)?;
            needs |= free.iter().any(|variable| {
                let ty = &self.body.variables[*variable].ty;
                self.is_cell(*variable) || matches!(ty, Ty::Function { .. })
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

    /// Before a call with these effects: gives back the turn of the clause if the call can wait.
    /// Gives back the turn to take again after the call.
    pub(crate) fn give_turn_for(&mut self, effects: &Effects) -> Lowered<Option<LocalId>> {
        let can_wait = types::effects_of(&effects.row)?.iter().any(is_async);
        let given = self.turn.filter(|_| can_wait);
        self.turn_call(RuntimeFunction::TurnGive, given)?;
        Ok(given)
    }

    /// After a call: takes the turn again that `give_turn_for` gave back.
    pub(crate) fn take_turn_after(&mut self, given: Option<LocalId>) -> Lowered<()> {
        self.turn_call(RuntimeFunction::TurnTake, given)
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

fn is_async(ty: &Ty) -> bool {
    matches!(ty, Ty::Effect { name, .. } if name == "Async")
}
