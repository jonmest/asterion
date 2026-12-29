//! What to write if a type fits in several ways (EFF-07).

use asterion_diag::Report;

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// `report` with how to say which effect is meant, if that can be said.
    pub(super) fn unclear(&mut self, report: Report, found: TyId, want: Want) -> Report {
        match self.which_failure(found, want) {
            Some(advice) => report.note(advice),
            None => report,
        }
    }

    /// How to say which failure of `found` is meant, if another argument of the call can say it: a function that gets
    /// the failure.
    fn which_failure(&mut self, found: TyId, want: Want) -> Option<String> {
        let Because::Argument {
            callee: Some(callee),
            ..
        } = want.because
        else {
            return None;
        };
        let takes_a_failure = self.parameters_of(callee)?.into_iter().any(|parameter| {
            let Ty::Function(function) = self.unifier.get(parameter) else {
                return false;
            };
            let first = function.parameters.first().copied();
            first.is_some_and(|first| matches!(self.unifier.get(first), Ty::Param(_)))
        });
        let failure = self.repeated_effect(found)?;
        takes_a_failure.then(|| {
            format!(
                "write the type of the one that is meant, as in `fn(error: {}) ...`",
                self.writer().text(failure)
            )
        })
    }

    /// The type argument of an effect that a type argument of `found` has several times, such as `A` of
    /// `Stream[i32, (Fail[A], Fail[B])]`.
    fn repeated_effect(&self, found: TyId) -> Option<TyId> {
        let Ty::Named(_, arguments) = self.unifier.get(found) else {
            return None;
        };
        let mut found = arguments.iter().filter_map(|argument| {
            let Ty::Row(row) = self.unifier.get(*argument) else {
                return None;
            };
            let effects = row.effects.iter();
            let effects = effects.filter_map(|effect| {
                let Ty::Effect(item, arguments) = self.unifier.get(*effect) else {
                    return None;
                };
                Some((*item, arguments.first().copied()?))
            });
            let effects: Vec<_> = effects.collect();
            let mut repeated = effects
                .iter()
                .filter(|(item, _)| effects.iter().filter(|(other, _)| other == item).count() > 1);
            repeated.next().map(|(_, argument)| *argument)
        });
        found.next()
    }
}
