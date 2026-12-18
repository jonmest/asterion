//! Finds which expressions in a body emit `yield*` under each [`Mode`].

use asterion_core::{Body, Effects, Expr, ExprId, Handler, Return, VariableId};
use asterion_span::{ItemId, UnorderedSet};

use crate::effects::handlers;
use crate::effects::waiting::{self, Mode, Waiting, WaitingPlan};

/// Which expressions in a body emit `yield*` under each [`Mode`].
#[derive(Debug, Default)]
pub(crate) struct Yields {
    plain: UnorderedSet<ExprId>,
    waiting: UnorderedSet<ExprId>,
    try_handlers: UnorderedSet<VariableId>,
    async_handlers: UnorderedSet<VariableId>,
}

impl Yields {
    /// Computes which expressions yield in `Mode::Plain` and in `Mode::Waiting`.
    pub(crate) fn new(body: &Body, names: &[&str], plan: &WaitingPlan) -> Self {
        let mut yields = Self::default();
        if plan.async_effect().is_none() {
            return yields;
        }
        yields.collect_handlers(body, plan);
        // The parts of an expression come before it in the arena.
        for (id, expr) in body.expressions.iter() {
            if yields.expr_yields(expr, Mode::Plain, names, plan) {
                yields.plain.insert(id);
            }
            if yields.expr_yields(expr, Mode::Waiting, names, plan) {
                yields.waiting.insert(id);
            }
        }
        yields
    }

    fn collect_handlers(&mut self, body: &Body, plan: &WaitingPlan) {
        for (_, expr) in body.expressions.iter() {
            if let Expr::Try { handler, .. } = expr {
                self.try_handlers.insert(*handler);
            }
            if let Expr::Handle { handlers, .. } = expr {
                let async_ones = handlers
                    .iter()
                    .map(|handler| handler.variable)
                    .filter(|variable| plan.is_async_effect(&body.variables[*variable].ty));
                for variable in async_ones {
                    self.async_handlers.insert(variable);
                }
            }
        }
    }

    /// Whether `id` emits `yield*` in `mode`.
    pub(crate) fn contains(&self, id: ExprId, mode: Mode) -> bool {
        match mode {
            Mode::Plain => self.plain.contains(&id),
            Mode::Waiting => self.waiting.contains(&id),
        }
    }

    /// `Mode::Waiting` if `id` emits `yield*` in `mode`, otherwise `Mode::Plain`.
    pub(crate) fn mode_of(&self, id: ExprId, mode: Mode) -> Mode {
        if self.contains(id, mode) {
            Mode::Waiting
        } else {
            Mode::Plain
        }
    }

    /// Whether `variable` is the handler variable of a `handle` for `Async`.
    pub(crate) fn is_async_handler(&self, variable: VariableId) -> bool {
        self.async_handlers.contains(&variable)
    }

    /// Whether performing an operation with `effects` needs `yield* $.call(...)` in `mode`.
    pub(crate) fn perform_yields(
        &self,
        effects: &Effects,
        mode: Mode,
        names: &[&str],
        async_effect: Option<ItemId>,
    ) -> bool {
        if waiting::row_waits(&effects.row, names, async_effect) {
            return true;
        }
        if mode == Mode::Plain {
            return false;
        }
        effects.handlers.is_empty()
            || effects
                .handlers
                .iter()
                .any(|handler| !self.try_handlers.contains(handler))
    }

    /// Whether a `handle` expression needs `$.handleWaiting`.
    pub(crate) fn handle_yields(
        &self,
        handlers: &[Handler],
        value: ExprId,
        on_return: Option<&Return>,
        outer: Mode,
    ) -> bool {
        let handles_async = handlers
            .iter()
            .any(|handler| self.async_handlers.contains(&handler.variable));
        let body_mode = if handles_async { Mode::Waiting } else { outer };
        let body = self.contains(value, body_mode);
        let mut clauses = handlers.iter().flat_map(|handler| &handler.clauses);
        let any_clause = clauses.any(|clause| self.contains(clause.value, outer));
        let finish = on_return.is_some_and(|ret| self.contains(ret.value, outer));
        body || any_clause || finish
    }

    fn expr_yields(&self, expr: &Expr, mode: Mode, names: &[&str], plan: &WaitingPlan) -> bool {
        let async_effect = plan.async_effect();
        if matches!(expr, Expr::Closure { .. }) {
            return false;
        }
        if let Expr::Try { value, .. } = expr {
            return self.contains(*value, mode);
        }
        if let Expr::Handle {
            handlers,
            value,
            on_return,
        } = expr
        {
            return mode.is_waiting()
                && self.handle_yields(handlers, *value, on_return.as_ref(), mode);
        }
        if let Expr::Call {
            used,
            arguments,
            effects,
        } = expr
        {
            let callee = Waiting::from_types(&used.types, names, async_effect);
            return plan.call_yields(used, &callee, effects, names)
                || arguments.iter().any(|part| self.contains(*part, mode));
        }
        if let Expr::Apply {
            function,
            arguments,
            effects,
        } = expr
        {
            return waiting::row_waits(&effects.row, names, async_effect)
                || self.contains(*function, mode)
                || arguments.iter().any(|part| self.contains(*part, mode));
        }
        if let Expr::Perform {
            arguments, effects, ..
        } = expr
        {
            return self.perform_yields(effects, mode, names, async_effect)
                || arguments.iter().any(|part| self.contains(*part, mode));
        }
        handlers::parts(expr)
            .iter()
            .any(|part| self.contains(*part, mode))
    }
}
