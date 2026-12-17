//! `defer` (section 10 of the expressions chapter).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{ExprId, Operation, Primitive};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::resume::Impossible;
use crate::code::effects::scopes::{Performed, Scope};
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Comparison;

impl Checker<'_, '_> {
    // [EXP-32], [EXP-35]
    pub(crate) fn defer(&mut self, value: ExprId) {
        let unit = Want {
            ty: self.unifier.types.primitive(Primitive::Unit),
            because: Because::Deferred,
        };
        self.scopes.push(Scope::Handler {
            performed: Vec::new(),
            handled: Vec::new(),
        });
        self.without_resume(Impossible::Deferred, |checker| {
            checker.expr(value, Some(unit))
        });
        let Some(Scope::Handler { performed, .. }) = self.scopes.pop() else {
            self.broken(self.node(value), "a `defer` is lost");
            return;
        };
        for mut performed in performed {
            self.has_to_finish(&mut performed);
            self.deferred.push(performed.clone());
            self.pass_on(performed);
        }
    }

    /// Looks for effects of deferred code that were not known before.
    pub(crate) fn check_deferred(&mut self) {
        for mut performed in mem::take(&mut self.deferred) {
            if self.error.is_none() {
                self.has_to_finish(&mut performed);
            }
        }
    }

    /// Reports effects that can end deferred code early.
    // [EXP-36]
    fn has_to_finish(&mut self, performed: &mut Performed) {
        for effect in self.unifier.effects(performed.row).known {
            let is_same = |other: &TyId| self.unifier.compare(effect, *other) == Comparison::Equal;
            if performed.caught.iter().any(is_same) || !self.can_end_code(effect, performed) {
                continue;
            }
            let can = self.can(effect, performed.name);
            let (but, advice) = match (self.error_of(effect), self.unifier.get(effect)) {
                (Some(_), _) => ("cannot fail", "catch the failure with `try`"),
                (None, Ty::Param(_)) => (
                    "has to finish",
                    "a failure could be among them, and the code here cannot catch it",
                ),
                (None, _) => ("has to finish", "handle the effect with `handle`"),
            };
            let message = format!("{can}, but the code of a `defer` {but}");
            let place = self.place(performed.node);
            self.report(Report::new(SpecRule::EXP_36, place, message).note(advice));
            performed.caught.push(effect);
        }
    }

    /// Whether an effect has an operation that never returns. If an operation is called directly,
    /// only that one matters. A type parameter can stand for any effect.
    fn can_end_code(&mut self, effect: TyId, performed: &Performed) -> bool {
        let (item, arguments) = match self.unifier.get(effect) {
            Ty::Effect(item, arguments) => (*item, arguments.clone()),
            Ty::Param(_) => return true,
            Ty::Primitive(_)
            | Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Variable(_)
            | Ty::Error(_) => return false,
        };
        let Some(declared) = self.context.effect(item) else {
            return false;
        };
        let is_called = |operation: &&Operation| {
            performed.operation != Some(item) || performed.name == Some(operation.name)
        };
        let mut called = declared.operations.iter().filter(is_called);
        called.any(|operation| {
            let types = self.operation_types(item, &operation.function, &arguments);
            self.unifier.is(types.result, Primitive::Never)
        })
    }
}
