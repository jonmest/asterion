//! Traits that a type does not implement, reported once for each type parameter (TYP-20).

use asterion_diag::{Edit, Fix, Report};
use asterion_resolve::{BinaryOperator, Expr, ExprId, Item, PackageId, ParamId, TypeDefinition};
use asterion_span::ItemId;

use crate::checked::Use;
use crate::checker::Checker;
use crate::traits::declared;
use crate::traits::search::{Missing, Need};
use crate::types::ty::Ty;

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
        // What `deriving (Remote)` wrote is reported once for each type at its effect (PRG-20), and
        // what `Decode` needs in the function that reads, not in `shape` as well.
        let own = self.context.program().item(self.item);
        if own.is_some_and(|item| item.written_for.is_some() || item.is_further_derived()) {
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
            let Some(report) = self.missing_trait(one, &together) else {
                continue;
            };
            let debug = self.debug_instead(&one.missing);
            let mut report = if debug.is_none() {
                self.with_deriving(report, one)
            } else {
                report
            };
            if let Some(advice) = debug {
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

    /// Says where to add `deriving (Eq)`, `deriving (Ord)`, or `deriving (Debug)` when code
    /// compares or shows a record or variant of this package that lacks it.
    pub(super) fn with_deriving(&self, report: Report, absent: &Absent) -> Report {
        let Missing::Implementation { ty, of } = absent.missing else {
            return report;
        };
        let Some(derived) = self.derived_trait(absent, of) else {
            return report;
        };
        let Ty::Named(item, _) = *self.unifier.get(ty) else {
            return report;
        };
        if !self.can_add_deriving(item, of) {
            return report;
        }
        let location = self.context.name_of(item);
        let edit = Edit::Derive {
            location,
            name: derived.to_owned(),
        };
        let title = format!("add `deriving ({derived})` to `{}`", self.text(item.name));
        let label = format!("add `deriving ({derived})` to this type");
        report.label(location, label).fix(Fix::new(title, edit))
    }

    /// The trait to derive for the expression that needs `of`, if one can be added.
    fn derived_trait(&self, absent: &Absent, of: ItemId) -> Option<&'static str> {
        let content = &self.body.expressions[absent.id].content;
        let is_binary = |wanted: &[BinaryOperator]| {
            matches!(
                content,
                Expr::Binary { operator, .. } if wanted.contains(operator)
            )
        };
        if self.context.prelude_trait("Eq") == Some(of)
            && is_binary(&[BinaryOperator::Equal, BinaryOperator::NotEqual])
        {
            return Some("Eq");
        }
        let ordering = [
            BinaryOperator::Less,
            BinaryOperator::LessOrEqual,
            BinaryOperator::Greater,
            BinaryOperator::GreaterOrEqual,
        ];
        if self.context.prelude_trait("Ord") == Some(of) && is_binary(&ordering) {
            return Some("Ord");
        }
        let is_display = self.context.prelude_trait("Display") == Some(of)
            && matches!(content, Expr::Display(_));
        is_display.then_some("Debug")
    }

    /// Whether `item` is a record or variant of this package that `deriving` can add `of` to.
    fn can_add_deriving(&self, item: ItemId, of: ItemId) -> bool {
        let is_record_or_variant = self.context.declared(item).is_some_and(|declared| {
            matches!(
                declared.definition,
                TypeDefinition::Record(_) | TypeDefinition::Sum(_)
            )
        });
        let modules = self.context.program().modules;
        let same_package = modules.package_of(item.file) != PackageId::LIBRARY
            && modules.package_of(item.file) == modules.package_of(self.item.file);
        let is_derived = self
            .context
            .program()
            .item(self.item)
            .is_some_and(Item::is_derived);
        is_record_or_variant && same_package && !self.context.is_hidden(of) && !is_derived
    }
}
