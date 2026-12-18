//! `try` and `?`.

use asterion_check::{Ty, TyId};
use asterion_core::{Arm, Effects, Expr, FieldPattern, Pattern};
use asterion_diag::ErrorReported;
use asterion_resolve::ExprId;
use asterion_span::NodeId;

use crate::code::data;
use crate::code::effects::handlers::Handler;
use crate::code::lowering::Lowering;

/// `Ok(value)` or `Err(error)` as a pattern.
struct Case {
    pattern: asterion_core::PatternId,
    /// What is inside.
    value: asterion_core::ExprId,
}

/// The types in a `Result`.
#[derive(Clone, Copy)]
pub(crate) struct Parts {
    pub(crate) ok: TyId,
    pub(crate) error: TyId,
}

impl Lowering<'_, '_> {
    // [EFF-19]
    pub(crate) fn try_(&mut self, id: ExprId, value: ExprId) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let Some(effect) = self.code.checked.caught.get(&id).copied() else {
            return Err(self.broken(node, "it is not known what `try` catches"));
        };
        let ty = self.ty(Some(effect), node)?;
        let variable = self.variable("handler".to_owned(), ty);
        self.handlers.push(Handler { effect, variable });
        let value = self.expr(value);
        self.handlers.pop();
        Ok(Expr::Try {
            handler: variable,
            value: value?,
        })
    }

    /// `result?` becomes a `match`, whose arm for `Err` fails.
    // [EFF-18]
    pub(crate) fn question(&mut self, id: ExprId, value: ExprId) -> Result<Expr, ErrorReported> {
        let result = self.expr(value)?;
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

    fn case(
        &mut self,
        variant: &str,
        name: &str,
        ty: TyId,
        node: NodeId,
    ) -> Result<Case, ErrorReported> {
        let ty = self.ty(Some(ty), node)?;
        let variable = self.variable(name.to_owned(), ty);
        let field = FieldPattern {
            name: data::field_name(0),
            pattern: self.patterns.alloc(Pattern::Variable(variable, None)),
        };
        let pattern = Pattern::Fields {
            variant: Some(variant.to_owned()),
            fields: [field].into(),
        };
        Ok(Case {
            pattern: self.patterns.alloc(pattern),
            value: self.expressions.alloc(Expr::Variable(variable)),
        })
    }
}
