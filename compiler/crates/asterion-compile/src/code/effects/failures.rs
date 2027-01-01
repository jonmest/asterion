//! Calls that give a `Result` because their functions can fail, and `?`.

use asterion_check::{Ty, TyId};
use asterion_core::{Arm, Effects, Expr, FieldPattern, Pattern, VariableId};
use asterion_diag::ErrorReported;
use asterion_resolve::{Argument, ExprId};
use asterion_span::NodeId;

use crate::code::data;
use crate::code::effects::handlers::Handler;
use crate::code::lowering::Lowering;

/// `Ok(value)` or `Err(error)` as a pattern.
pub(super) struct Case {
    pub(super) pattern: asterion_core::PatternId,
    /// What is inside.
    pub(super) value: asterion_core::ExprId,
}

/// A call that keeps the failure of its function in a `Result`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Kept {
    pub(crate) call: ExprId,
    /// What catches the failure.
    pub(crate) handler: Handler,
}

/// The types in a `Result`.
#[derive(Clone, Copy)]
pub(crate) struct Parts {
    pub(crate) ok: TyId,
    pub(crate) error: TyId,
}

impl Lowering<'_, '_> {
    /// A call whose function can fail, which gives a `Result`. Only the function itself uses the
    /// handler that catches the failure: one in an argument goes further out.
    // [EFF-19]
    pub(crate) fn kept(&mut self, id: ExprId, effect: TyId) -> Result<Expr, ErrorReported> {
        let ty = self.ty(Some(effect), self.node(id))?;
        let variable = self.variable("handler".to_owned(), ty);
        self.kept.push(Kept {
            call: id,
            handler: Handler { effect, variable },
        });
        let value = self.content(id);
        self.kept.pop();
        Ok(Expr::Try {
            handler: variable,
            value: self.expressions.alloc(value?),
        })
    }

    /// `attempt { ... }` as its code with what catches the failure around it, so that it costs no
    /// call of a function. `None` if this calls something else, or `attempt` with another function
    /// than a block, or if the block cannot fail.
    // [EFF-49]
    pub(crate) fn attempt(
        &mut self,
        id: ExprId,
        function: ExprId,
        arguments: &[Argument],
    ) -> Result<Option<Expr>, ErrorReported> {
        let body = self.code.body;
        let (asterion_resolve::Expr::Function(called), [block]) =
            (&body.expressions[function].content, arguments)
        else {
            return Ok(None);
        };
        let asterion_resolve::Expr::Closure(closure) = &body.expressions[block.value].content
        else {
            return Ok(None);
        };
        if self.code.context.attempt() != Some(*called) || !closure.parameters.is_empty() {
            return Ok(None);
        }
        let Some(effect) = self.caught_by_attempt(id, block.value) else {
            return Ok(None);
        };
        let ty = self.ty(Some(effect), self.node(id))?;
        let variable = self.variable("handler".to_owned(), ty);
        // Another failure of the block can be what the call itself keeps.
        let around = self.kept.iter().rev().find(|kept| kept.call == id);
        let around = around.map(|kept| kept.handler);
        let count = self.handlers.len();
        self.handlers.extend(around);
        self.handlers.push(Handler { effect, variable });
        let value = self.expr(closure.value);
        self.handlers.truncate(count);
        Ok(Some(Expr::Try {
            handler: variable,
            value: value?,
        }))
    }

    /// The failure of a block that the `Result` of `attempt` has.
    fn caught_by_attempt(&self, id: ExprId, block: ExprId) -> Option<TyId> {
        let types = &self.code.checked.types;
        let Ty::Named(_, whole) = self.code.ty(id)? else {
            return None;
        };
        // If the call keeps another failure, its own `Result` is the value in it.
        let is_kept = self.code.checked.caught.get(&id).is_some();
        let own = if is_kept && let Ty::Named(_, own) = types.get(*whole.first()?) {
            own
        } else {
            whole
        };
        let error = *own.get(1)?;
        let Ty::Function(function) = self.code.ty(block)? else {
            return None;
        };
        let Ty::Row(row) = types.get(function.row) else {
            return None;
        };
        let is_caught = |effect: &TyId| {
            matches!(types.get(*effect), Ty::Effect(item, inside)
                if self.code.context.fail() == Some(*item) && inside.first() == Some(&error))
        };
        row.effects.iter().copied().find(is_caught)
    }

    /// Whether an expression calls an operation. Its handler answers with a `Result` if the operation
    /// can fail (EFF-44), so nothing has to be caught.
    pub(crate) fn is_operation(&self, id: ExprId) -> bool {
        let expressions = &self.code.body.expressions;
        matches!(expressions[id].content, asterion_resolve::Expr::Call { function, .. }
            if matches!(expressions[function].content, asterion_resolve::Expr::Operation { .. }))
    }

    /// Whether the failure of a call goes on, because the call names a `Fail` among its effects and
    /// does not keep it.
    pub(crate) fn passes_on(&self, call: ExprId) -> bool {
        let checked = self.code.checked;
        let Some(row) = checked.effects.get(&call) else {
            return false;
        };
        let Ty::Row(row) = checked.types.get(*row) else {
            return false;
        };
        let is_failure = |effect: &TyId| {
            matches!(checked.types.get(*effect), Ty::Effect(item, _)
                if self.code.context.fail() == Some(*item))
        };
        checked.caught.get(&call).is_none() && row.effects.iter().any(is_failure)
    }

    /// Whether a `?` gives the `Result` of its call, with one of several failures, and passes only
    /// the others on.
    // [EFF-50]
    fn is_kept_by_question(&self, question: ExprId, call: ExprId) -> bool {
        let types = &self.code.checked.expressions;
        self.code.checked.caught.get(&call).is_some() && types.get(&question) == types.get(&call)
    }

    /// `load(id)?` is only the call, whose failure goes on by itself. `result?` becomes a `match`,
    /// whose arm for `Err` fails.
    // [EFF-18]
    pub(crate) fn question(&mut self, id: ExprId, value: ExprId) -> Result<Expr, ErrorReported> {
        if self.passes_on(value) {
            return self.content(value);
        }
        if let Some(other) = self.other_error(id, value)? {
            return Ok(other);
        }
        let result = self.expr(value)?;
        if self.is_kept_by_question(id, value) {
            return Ok(self.expressions[result].clone());
        }
        let Some(Ty::Named(_, parts)) = self.code.ty(value) else {
            // The code never gets to the question mark.
            return Ok(self.expressions[result].clone());
        };
        let node = self.node(id);
        let &[ok, error] = &parts[..] else {
            return Err(self.broken(node, "a `Result` has two type arguments"));
        };
        let effects = self.effects(id)?;
        self.unwrap(result, Parts { ok, error }, effects, node)
    }

    /// The value in `Ok`, or a failure with the error in `Err`.
    pub(crate) fn unwrap(
        &mut self,
        result: asterion_core::ExprId,
        parts: Parts,
        effects: Effects,
        node: NodeId,
    ) -> Result<Expr, ErrorReported> {
        let ok = self.case("Ok", "value", parts.ok, node)?;
        let err = self.case("Err", "error", parts.error, node)?;
        let raise = Expr::Perform {
            operation: "raise".to_owned(),
            types: Box::default(),
            evidence: Box::default(),
            arguments: [err.value].into(),
            effects,
        };
        let succeeds = Arm {
            pattern: ok.pattern,
            condition: None,
            value: ok.value,
        };
        let fails = Arm {
            pattern: err.pattern,
            condition: None,
            value: self.expressions.alloc(raise),
        };
        Ok(Expr::Match {
            value: result,
            arms: [succeeds, fails].into(),
        })
    }

    pub(super) fn case(
        &mut self,
        variant: &str,
        name: &str,
        ty: TyId,
        node: NodeId,
    ) -> Result<Case, ErrorReported> {
        let ty = self.ty(Some(ty), node)?;
        let variable = self.variable(name.to_owned(), ty);
        Ok(Case {
            pattern: self.pattern_for(variant, variable),
            value: self.expressions.alloc(Expr::Variable(variable)),
        })
    }

    /// The pattern `variant(variable)`.
    pub(super) fn pattern_for(
        &mut self,
        variant: &str,
        variable: VariableId,
    ) -> asterion_core::PatternId {
        let field = FieldPattern {
            name: data::field_name(0),
            pattern: self.patterns.alloc(Pattern::Variable(variable, None)),
        };
        self.patterns.alloc(Pattern::Fields {
            variant: Some(variant.to_owned()),
            fields: [field].into(),
        })
    }
}
