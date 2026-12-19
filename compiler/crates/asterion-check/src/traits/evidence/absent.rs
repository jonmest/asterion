//! Traits that a type does not implement, reported once for each type parameter (TYP-20).

use asterion_resolve::ParamId;
use asterion_span::ItemId;

use crate::checked::Use;
use crate::checker::Checker;
use crate::traits::declared;
use crate::traits::search::{Missing, Need};
use crate::types::ty::Ty;
use asterion_resolve::ExprId;

/// A trait that a type does not implement, and where it is needed.
pub(super) struct Absent {
    pub(super) id: ExprId,
    pub(super) used: Use,
    pub(super) need: Need,
    pub(super) missing: Missing,
}

impl Checker<'_, '_> {
    /// Reports the traits that are missing. A type parameter that several traits are missing for
    /// gets one report, which shows all of them, and whose fix asks for all of them.
    pub(super) fn report_absent(&mut self, absent: &[Absent]) {
        // What `deriving (Remote)` wrote is reported once for each type at its effect (PRG-20).
        let own = self.context.program().item(self.item);
        if own.is_some_and(|item| item.written_for.is_some()) {
            return;
        }
        let parameters: Vec<_> = absent.iter().map(|one| self.parameter_of(one)).collect();
        for (index, one) in absent.iter().enumerate() {
            let parameter = parameters.get(index).copied().flatten();
            let same = |other: &Option<ParamId>| parameter.is_some() && *other == parameter;
            if parameters.iter().take(index).any(same) {
                continue;
            }
            let mut together = Vec::new();
            let group: Vec<&Absent> = parameters
                .iter()
                .zip(absent)
                .filter(|(other, _)| same(other))
                .map(|(_, other)| other)
                .collect();
            for other in &group {
                if let Missing::Implementation { of, .. } = other.missing
                    && !together.contains(&of)
                {
                    together.push(of);
                }
            }
            let together = self.without_implied(&together);
            let Some(mut report) = self.missing_trait(one, &together) else {
                continue;
            };
            if let Some(advice) = self.debug_instead(&one.missing) {
                report = report.note(advice);
            }
            for other in group.iter().skip(1) {
                let Missing::Implementation { of, .. } = other.missing else {
                    continue;
                };
                let label = format!("this needs `{}` too", self.text(of.name));
                report = report.label(self.place(other.used.node), label);
            }
            self.report(report);
        }
    }

    /// For a type that has `Debug` where `Display` is missing, how to show it as text for
    /// developers (TYP-50). A type parameter gets a bound instead.
    fn debug_instead(&mut self, missing: &Missing) -> Option<String> {
        let Missing::Implementation { ty, of } = *missing else {
            return None;
        };
        let is_display = self.context.prelude_trait("Display") == Some(of);
        let is_parameter = matches!(self.unifier.get(ty), Ty::Param(_));
        if !is_display || is_parameter {
            return None;
        }
        self.debug_advice(ty)
    }

    /// The traits that are not already required by another of them, as `Eq` is by `Ord`.
    fn without_implied(&self, traits: &[ItemId]) -> Vec<ItemId> {
        let implied = |of: ItemId| {
            let others = traits.iter().filter(|other| **other != of);
            let mut others =
                others.flat_map(|other| declared::with_required(*other, &self.context));
            others.any(|required| required == of)
        };
        traits.iter().copied().filter(|of| !implied(*of)).collect()
    }

    /// The type parameter of the function that a trait is missing for.
    fn parameter_of(&self, absent: &Absent) -> Option<ParamId> {
        let Missing::Implementation { ty, .. } = absent.missing else {
            return None;
        };
        let Ty::Param(parameter) = *self.unifier.get(ty) else {
            return None;
        };
        Some(parameter)
    }
}
