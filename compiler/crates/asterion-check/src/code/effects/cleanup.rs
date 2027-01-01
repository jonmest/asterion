//! `defer` (section 10 of the expressions chapter).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{ExprId, Primitive};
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
            is_deferred: true,
            is_clause: false,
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
            if performed.caught.iter().any(is_same) || !self.can_end_code(effect, Some(performed)) {
                continue;
            }
            let can = self.can(effect, performed.name);
            let (but, advice) = match (self.error_of(effect), self.unifier.get(effect)) {
                (Some(_), _) => (
                    "cannot fail",
                    "leave out `?`, and write `defer { let _ = ... }` if the failure does not matter"
                        .to_owned(),
                ),
                (None, Ty::Param(_)) => {
                    let name = self.writer().text(effect);
                    let advice = format!("write `{name}: NoFail` where `{name}` is declared");
                    ("has to finish", advice)
                }
                (None, _) => (
                    "has to finish",
                    "handle the effect with `handle`".to_owned(),
                ),
            };
            let message = format!("{can}, but the code of a `defer` {but}");
            let place = self.place(performed.node);
            self.report(Report::new(SpecRule::EXP_36, place, message).note(advice));
            performed.caught.push(effect);
        }
    }
}
