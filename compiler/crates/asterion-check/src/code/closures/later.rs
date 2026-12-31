//! Closures whose parameters get their types from the code after them (TYP-41).

use std::mem;

use asterion_resolve::{ClosureForm, ClosureParameter, Expr, ExprId, LocalId, PatternId};

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::modes::Parameter;
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

/// A closure bound by `let` with parameters whose types are not written. Its body is checked once
/// the code after it has given them types, or at the end of its block (TYP-41).
pub(crate) struct Later {
    pattern: PatternId,
    /// The variables that the closure can see, for a `todo()` in it.
    visible: Vec<LocalId>,
    value: ExprId,
    /// The type of the closure, which its uses see before its body is checked.
    ty: TyId,
    /// The types of the parameters whose types are not written.
    unwritten: Vec<TyId>,
}

impl Checker<'_, '_> {
    /// Lets the body of a closure that `let` binds wait until the code after it decides the types
    /// of its parameters, if some are not written (TYP-41). Returns whether it waits.
    pub(crate) fn wait_for_uses(&mut self, pattern: PatternId, value: ExprId) -> bool {
        let body = self.body;
        let Expr::Closure(closure) = &body.expressions[value].content else {
            return false;
        };
        let is_written = |parameter: &ClosureParameter| parameter.annotation.is_some();
        // Written effects are checked with the body, so such a closure does not wait.
        let is_plain = closure.form == ClosureForm::Fn && closure.effects.is_none();
        if !is_plain || closure.parameters.iter().all(is_written) {
            return false;
        }
        let mut unwritten = Vec::new();
        let mut parameters = Vec::new();
        let mut local = Vec::new();
        for parameter in &closure.parameters {
            let own = if let Some(annotation) = parameter.annotation {
                self.quiet_parameter_annotation(annotation)
            } else {
                let node = body.patterns[parameter.pattern].node;
                let ty = self
                    .unifier
                    .variable(VariableKind::Any, Origin::Parameter, node);
                unwritten.push(ty);
                Parameter {
                    ty,
                    is_local: false,
                }
            };
            parameters.push(own.ty);
            local.push(own.is_local);
        }
        let node = self.node(closure.value);
        let result = self
            .unifier
            .variable(VariableKind::Any, Origin::Result, node);
        let row = self
            .unifier
            .variable(VariableKind::Row, Origin::Effects, self.node(value));
        let function = Function {
            parameters: parameters.into(),
            local: local.into(),
            result,
            row,
        };
        let ty = self.unifier.types.add(Ty::Function(function));
        let visible = self.visible.clone();
        self.only_pattern(pattern, ty);
        self.later.push(Some(Later {
            pattern,
            visible,
            value,
            ty,
            unwritten,
        }));
        true
    }

    /// Checks the bodies of the closures whose parameters now have types. This happens after each
    /// statement and each call, so that the effects and results of later calls are known.
    pub(crate) fn check_decided_closures(&mut self) {
        self.check_closures_where(|checker, later| {
            let is_known = |ty: &TyId| checker.unifier.kind(*ty) != Some(VariableKind::Any);
            later.unwritten.iter().all(is_known)
        });
    }

    /// Checks the bodies of the closures whose types contain the unknown type `ty`, because code
    /// needs to know it now, and only their bodies can say what it is.
    pub(crate) fn check_closures_for(&mut self, ty: TyId) {
        if self.later.is_empty() || self.unifier.kind(ty) != Some(VariableKind::Any) {
            return;
        }
        let ty = self.unifier.resolve(ty);
        self.check_closures_where(|checker, later| {
            checker.unifier.variables_in(later.ty).contains(&ty)
        });
    }

    /// The same for the closures whose effects are those of a call with the effects `row`.
    pub(crate) fn check_closures_of_row(&mut self, row: TyId) {
        if self.later.is_empty() {
            return;
        }
        if let Some(rest) = self.unifier.effects(row).rest {
            self.check_closures_where(|checker, later| {
                let Ty::Function(function) = checker.unifier.get(later.ty) else {
                    return false;
                };
                checker.unifier.effects(function.row).rest == Some(rest)
            });
        }
    }

    fn check_closures_where(&mut self, is_ready: impl Fn(&Self, &Later) -> bool) {
        for index in 0..self.later.len() {
            let slot = self.later.get(index).and_then(Option::as_ref);
            if !slot.is_some_and(|later| is_ready(self, later)) {
                continue;
            }
            if let Some(later) = self.later.get_mut(index).and_then(Option::take) {
                self.check_later(&later);
            }
        }
    }

    /// Checks the bodies of the closures of a block that still wait, at its end.
    pub(crate) fn check_closures_from(&mut self, first: usize) {
        let waiting: Vec<_> = self.later.drain(first..).flatten().collect();
        for later in waiting {
            self.check_later(&later);
        }
    }

    fn check_later(&mut self, later: &Later) {
        let body = self.body;
        let Expr::Closure(closure) = &body.expressions[later.value].content else {
            self.broken(
                self.node(later.value),
                "a closure that waits is not a closure",
            );
            return;
        };
        let want = Want {
            ty: later.ty,
            because: Because::ClosureParameter,
        };
        // The body is checked as where it is written: the calls around a use do not decide its
        // effects (TYP-40), and a `todo()` in it sees the variables there.
        let within = mem::take(&mut self.within);
        let visible = mem::replace(&mut self.visible, later.visible.clone());
        self.lets.push(Some(later.pattern));
        let ty = self.closure(later.value, closure, Some(want));
        self.lets.pop();
        self.visible = visible;
        self.within = within;
        self.record_expr(later.value, ty);
        if self.unifier.unify(later.ty, ty).is_err() {
            let message = "a closure that waited has another type than its uses saw";
            self.broken(self.node(later.value), message);
        }
    }
}
