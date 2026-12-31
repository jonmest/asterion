//! The effect `Fail` of a function: which error it has, and where it cannot be.

use asterion_diag::Report;
use asterion_resolve::{Primitive, SignatureKind};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::scopes::{Limit, Need, Performed, Which};
use crate::types::rows::Waiting;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Comparison, Origin};

impl Checker<'_, '_> {
    /// `Fail[X]`
    pub(crate) fn failure(&mut self, fail: ItemId, error: TyId) -> TyId {
        self.unifier.types.add(Ty::Effect(fail, Box::new([error])))
    }

    /// The `X` in `Fail[X]`.
    pub(crate) fn error_of(&self, effect: TyId) -> Option<TyId> {
        if let Ty::Effect(item, arguments) = self.unifier.get(effect)
            && Some(*item) == self.context.fail()
        {
            return arguments.first().copied();
        }
        None
    }

    /// Reports effects of a test that it has to handle itself (MOD-23).
    pub(crate) fn only_failures(&mut self, performed: &mut Performed) {
        for effect in self.unifier.effects(performed.row).known {
            let is_failure = self.error_of(effect).is_some();
            let is_of_tests = matches!(self.unifier.get(effect), Ty::Effect(item, _) if self.context.is_of_tests(*item));
            let is_change = matches!(self.unifier.get(effect), Ty::Shared(_));
            let is_same = |other: &TyId| self.unifier.compare(effect, *other) == Comparison::Equal;
            if is_failure || is_of_tests || is_change || performed.caught.iter().any(is_same) {
                continue;
            }
            let need = Need {
                performed: performed.clone(),
                to: performed.row,
                limit: Limit::Test,
                closure: None,
                which: Which::All,
                waiting: Waiting::No,
            };
            self.report_missing_effect(effect, &need);
            performed.caught.push(effect);
        }
    }

    /// Looks for effects of a test that were not known before.
    pub(crate) fn check_effects_of_test(&mut self) {
        if self.signature.kind != SignatureKind::Test || self.error.is_some() {
            return;
        }
        if let Some(row) = self.found.row {
            self.only_failures(&mut Performed {
                row,
                caught: Vec::new(),
                name: None,
                operation: None,
                node: self.node(self.body.value),
                call: None,
            });
        }
    }
}
impl Checker<'_, '_> {
    /// Whether an effect is a failure that nothing makes, as that of a function which passes on
    /// the failures of another one, and gets one without any (TYP-41).
    pub(crate) fn never_happens(&self, effect: TyId) -> bool {
        let Some(error) = self.error_of(effect) else {
            return false;
        };
        let origin = self.unifier.origin(error);
        origin.is_some_and(Origin::is_never_by_default) || self.unifier.is(error, Primitive::Never)
    }

    /// Reports the call of a function that passes on failures with a function that has none.
    pub(crate) fn report_nothing_to_pass_on(&mut self, name: Option<Symbol>, node: NodeId) {
        let name = name.map_or_else(
            || "this".to_owned(),
            |name| format!("`{}`", self.text(name)),
        );
        let message =
            format!("{name} passes on a failure, but the code that it gets here cannot fail");
        let advice = format!("do the same without {name}, or give it code that can fail");
        let report = Report::new(SpecRule::EFF_06, self.place(node), message);
        self.report(report.note(advice));
    }
}
