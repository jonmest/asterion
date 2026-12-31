//! Clauses whose code something leaves before its end. The code is a closure that is called at once.

use std::mem;

use asterion_check::{Ty, TyId};
use asterion_core::{Arm, Expr, VariableId};
use asterion_diag::ErrorReported;
use asterion_resolve::{ExprId, Primitive};
use asterion_span::NodeId;

use crate::code::effects::answers::ends::Inside;
use crate::code::effects::answers::values::{Failing, Types};
use crate::code::effects::failures::Parts;
use crate::code::lowering::Lowering;

/// What the closure of a clause gives.
struct Given {
    /// The type of the answer.
    answer: asterion_core::Ty,
    /// The type of the value of a `stop`.
    whole: asterion_core::Ty,
    /// The failure of the operation, if a `stop` can fail with it, too: the value of a `stop` is a `Result` then.
    failing: Option<TyId>,
}

impl Lowering<'_, '_> {
    /// The code of a clause that something leaves before its end, as a closure that is called at once.
    pub(super) fn early_answer(
        &mut self,
        id: ExprId,
        types: Types,
        inside: &Inside,
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let (mut row, mut of_stops) = (Vec::new(), Vec::new());
        self.row_of(id, &mut row);
        for value in &inside.stopped {
            self.row_of(*value, &mut of_stops);
        }
        let own = types.failure.filter(|failure| row.contains(failure));
        let failing = own.filter(|failure| of_stops.contains(failure));
        of_stops.retain(|effect| !row.contains(effect));
        row.extend(of_stops);
        let answer = self.ty(Some(types.answer), node)?;
        let mut whole = self.ty(Some(types.whole), node)?;
        if let Some(failure) = failing {
            let error = self.error_ty(failure, node)?;
            whole = self.result_ty(whole, error, node)?;
            self.answering.failing = Some(Failing {
                ty: whole.clone(),
                failure,
            });
        }
        let given = Given {
            answer,
            whole,
            failing,
        };
        let returned = self.code.checked.types.get(types.answer);
        if *returned == Ty::Primitive(Primitive::Never) {
            let code = self.code_of_clause(id, None)?;
            let value = self.called_at_once(code, given.whole, &row, node)?;
            return Ok(self.expressions[value].clone());
        }
        if !inside.code.iter().any(|id| self.is_stop(*id)) {
            let code = self.code_of_clause(id, None)?;
            let call = |this: &mut Self| this.called_at_once(code, given.answer, &row, node);
            let value = if own.is_some() {
                self.caught(types, call)?
            } else {
                let value = call(self)?;
                self.succeeded(value, node)?
            };
            return Ok(Expr::Resume(value));
        }
        let outcome = self.result_ty(given.answer.clone(), given.whole.clone(), node)?;
        let code = self.code_of_clause(id, Some(outcome.clone()))?;
        let ty = outcome.clone();
        let call = |this: &mut Self| this.called_at_once(code, ty, &row, node);
        let Some(failure) = own else {
            let value = call(self)?;
            return self.outcome(value, given, node);
        };
        let caught = self.caught(types, call)?;
        let (ok, inner) = self.case_of("Ok", outcome);
        let value = self.outcome(inner, given, node)?;
        let value = self.expressions.alloc(value);
        let error = self.failed_answer(failure, node)?;
        Ok(Expr::Match {
            value: caught,
            arms: [arm(ok, value), error].into(),
        })
    }

    /// The arm that answers with the failure of the clause.
    fn failed_answer(&mut self, failure: TyId, node: NodeId) -> Result<Arm, ErrorReported> {
        let error = self.error_ty(failure, node)?;
        let (err, error) = self.case_of("Err", error);
        let ty = self.type_of_answer(node)?;
        let error = self.created("Err", ty, error);
        let error = self.expressions.alloc(Expr::Resume(error));
        Ok(arm(err, error))
    }

    /// Calls a closure with the code `value` and the effects `row`, which gives a value of the type `given`. It is in a
    /// variable first, because the code of a closure whose every way out is a `return` does not say its type.
    fn called_at_once(
        &mut self,
        value: asterion_core::ExprId,
        given: asterion_core::Ty,
        row: &[TyId],
        node: NodeId,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let effects = self.handled(row, node)?;
        let closure = self.expressions.alloc(Expr::Closure {
            parameters: Box::default(),
            effects: effects.row.clone(),
            value,
        });
        let ty = asterion_core::Ty::Function {
            parameters: Box::default(),
            result: Box::new(given),
            effects: Box::new(effects.row.clone()),
        };
        let variable = self.variable("answer".to_owned(), ty);
        let steps = vec![self.keep(variable, closure)];
        let function = self.expressions.alloc(Expr::Variable(variable));
        let call = Expr::Apply {
            function,
            arguments: Box::default(),
            effects,
        };
        let value = self.after(steps, call);
        Ok(self.expressions.alloc(value))
    }

    /// The answer or the value of a `stop` in what the code of a clause gives.
    fn outcome(
        &mut self,
        value: asterion_core::ExprId,
        given: Given,
        node: NodeId,
    ) -> Result<Expr, ErrorReported> {
        let (ok, answer) = self.case_of("Ok", given.answer);
        let answer = self.succeeded(answer, node)?;
        let answer = self.expressions.alloc(Expr::Resume(answer));
        let (stopped, mut whole) = self.case_of("Err", given.whole);
        if let (Some(types), Some(failure)) = (self.answering.types, given.failing)
            && let Ty::Effect(_, arguments) = self.code.checked.types.get(failure)
            && let [error] = arguments[..]
        {
            // The `stop` failed, and not the operation.
            let ok = types.whole;
            let effects = self.handled(&[failure], node)?;
            let failed = self.unwrap(whole, Parts { ok, error }, effects, node)?;
            whole = self.expressions.alloc(failed);
        }
        Ok(Expr::Match {
            value,
            arms: [arm(ok, answer), arm(stopped, whole)].into(),
        })
    }

    fn case_of(
        &mut self,
        variant: &str,
        ty: asterion_core::Ty,
    ) -> (asterion_core::PatternId, asterion_core::ExprId) {
        let variable: VariableId = self.variable("value".to_owned(), ty);
        let pattern = self.pattern_for(variant, variable);
        let value = self.expressions.alloc(Expr::Variable(variable));
        (pattern, value)
    }

    /// The code of a closure for a clause. A closure uses the handlers of the place where it is called
    /// (EFF-30).
    fn code_of_clause(
        &mut self,
        id: ExprId,
        outcome: Option<asterion_core::Ty>,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let handlers = mem::take(&mut self.handlers);
        let streams = mem::take(&mut self.streams);
        self.answering.outcome = outcome;
        self.answering.is_apart = true;
        let value = self.expr(id);
        let value = value.map(|value| {
            if self.is_primitive(id, Primitive::Never) {
                value
            } else {
                self.left_with("Ok", value)
            }
        });
        self.answering.outcome = None;
        self.answering.is_apart = false;
        self.handlers = handlers;
        self.streams = streams;
        value
    }

    /// The value of a `stop`. It belongs to the code around the `handle`, so no handler in the clause gets what it
    /// does.
    // [EFF-13]
    pub(crate) fn stopped(
        &mut self,
        value: Option<ExprId>,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        if !self.answering.is_apart {
            return self.optional(value);
        }
        let handlers = mem::take(&mut self.handlers);
        let found = match self.answering.failing.clone() {
            None => self.optional(value),
            Some(failing) => self.kept_stop(value, failing),
        };
        self.handlers = handlers;
        found
    }

    /// The value of a `stop` as a `Result`, so that its failure is not one of the operation.
    fn kept_stop(
        &mut self,
        value: Option<ExprId>,
        Failing { ty, failure }: Failing,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let mut row = Vec::new();
        if let Some(value) = value {
            self.row_of(value, &mut row);
        }
        if row.contains(&failure) {
            let types = self.answering.types.map(|types| Types {
                failure: Some(failure),
                ..types
            });
            let Some(types) = types else {
                return self.optional(value);
            };
            return self.caught(types, |this| this.optional(value));
        }
        let value = self.optional(value)?;
        Ok(self.created("Ok", ty, value))
    }

    /// What a `return` or `stop` in a clause leaves the closure of that clause with.
    pub(crate) fn left_with(
        &mut self,
        variant: &str,
        value: asterion_core::ExprId,
    ) -> asterion_core::ExprId {
        match self.answering.outcome.clone() {
            Some(outcome) => self.created(variant, outcome, value),
            None => value,
        }
    }
}

fn arm(pattern: asterion_core::PatternId, value: asterion_core::ExprId) -> Arm {
    Arm {
        pattern,
        condition: None,
        value,
    }
}
