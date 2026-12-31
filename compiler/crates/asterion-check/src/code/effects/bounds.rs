//! `NoFail`, for effects that cannot fail.

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{Operation, ParamId, Primitive};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::missing::LOOK_AT_RESULT;
use crate::code::effects::scopes::Performed;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Comparison;

/// Effects that cannot fail, because the type parameter that they are for has the bound `NoFail`.
pub(crate) struct Bounded {
    pub(crate) row: TyId,
    /// The type parameter.
    pub(crate) parameter: Symbol,
    /// The function that has it.
    pub(crate) function: Symbol,
    pub(crate) node: NodeId,
}

impl Checker<'_, '_> {
    // [EFF-45]
    pub(crate) fn check_bounds(&mut self) {
        for bounded in mem::take(&mut self.bounded) {
            for effect in self.unifier.effects(bounded.row).known {
                if self.can_end_code(effect, None) {
                    self.report_bound(effect, &bounded);
                }
            }
        }
    }

    /// Whether a bound does not allow an effect that the code has.
    pub(crate) fn breaks_bound(&mut self, effect: TyId) -> bool {
        let rows = self.bounded.iter().map(|bounded| bounded.row);
        let effects = rows.flat_map(|row| self.unifier.effects(row).known);
        let effects: Vec<_> = effects.collect();
        let mut effects = effects.into_iter();
        let is_same = |other| self.unifier.compare(effect, other) == Comparison::Equal;
        let is_bounded = effects.any(is_same);
        is_bounded && self.can_end_code(effect, None)
    }

    fn report_bound(&mut self, effect: TyId, bounded: &Bounded) {
        let text = self.writer().text(effect);
        let (function, parameter) = (self.text(bounded.function), self.text(bounded.parameter));
        let (but, advice) = match (self.error_of(effect), self.unifier.get(effect)) {
            (Some(error), _) => {
                let error = self.writer().text(error);
                let but = format!("this can fail with `{error}`");
                (but, LOOK_AT_RESULT.to_owned())
            }
            (None, Ty::Param(_)) => (
                format!("`{text}` can be any effect"),
                format!("write `{text}: NoFail` where `{text}` is declared"),
            ),
            (None, _) => (
                format!("`{text}` has an operation that never returns"),
                "handle the effect with `handle`".to_owned(),
            ),
        };
        let message = format!("the effects `{parameter}` of `{function}` cannot fail, but {but}");
        let place = self.place(bounded.node);
        self.report(Report::new(SpecRule::EFF_45, place, message).note(advice));
    }

    /// Whether an effect has an operation that never returns. If an operation is `called` directly,
    /// only that one matters. A type parameter can stand for any effect, unless it is `NoFail`.
    pub(crate) fn can_end_code(&mut self, effect: TyId, called: Option<&Performed>) -> bool {
        let (item, arguments) = match self.unifier.get(effect) {
            Ty::Effect(item, arguments) => (*item, arguments.clone()),
            Ty::Param(parameter) => return !self.is_no_fail(*parameter),
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Associated(_)
            | Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Shared(_)
            | Ty::Variable(_)
            | Ty::Error(_) => return false,
        };
        let Some(declared) = self.context.effect(item) else {
            return false;
        };
        let called = called.filter(|called| called.operation == Some(item));
        let name = called.and_then(|called| called.name);
        let matters = |operation: &&Operation| name.is_none_or(|name| name == operation.name);
        let mut operations = declared.operations.iter().filter(matters);
        operations.any(|operation| {
            let types = self.operation_types(item, &operation.function, &arguments);
            self.unifier.is(types.result, Primitive::Never)
        })
    }

    /// Whether a type parameter of this declaration has the bound `NoFail`.
    fn is_no_fail(&self, parameter: ParamId) -> bool {
        let generic = self.signature.generics.get(parameter.position());
        generic.is_some_and(|generic| self.context.cannot_fail(generic))
    }
}
