//! Traits that a type does not implement, reported once for each type parameter (TYP-20).

use asterion_diag::{Edit, ErrorReported, Fix, Report};
use asterion_resolve::{
    BinaryOperator, Definition, Expr, ExprId, Item, PackageId, ParamId, Primitive, SignatureKind,
    TypeDefinition,
};
use asterion_span::ItemId;
use asterion_spec::library::{Known, names};

use crate::checked::Use;

use crate::checker::Checker;
use crate::traits::declared;
use crate::traits::search::{Missing, Need};
use crate::types::ty::{Ty, TyId};

/// A trait that a type does not implement, and where it is needed.
pub(super) struct Absent {
    pub(super) id: ExprId,
    pub(super) used: Use,
    pub(super) need: Need,
    pub(super) missing: Missing,
}

/// The traits outside of the prelude that a type can have by `deriving` and that have functions for a value
/// or a type (TYP-24).
const DERIVED_FOR_CALLS: [Known; 3] = [names::ARBITRARY, names::DECODE, names::ENCODE];

/// A secret has no text for people and no JSON on purpose (PRG-33).
const HOW_TO_WRITE_A_SECRET: &str = "a `Secret` is not written by accident: write \
                                     `secret.reveal()` where the value is really needed, and leave \
                                     the field out everywhere else; a log shows `***` for it";

/// A database takes no array where one value stands (PRG-215).
pub(super) const HOW_TO_ASK_WITH_AN_ARRAY: &str = "to put an array into a query, write \
                                                   `Query.list(items)`, as in `where id in \
                                                   (${Query.list(ids)})`, or `Query.array(items)` \
                                                   for one value that is an array of Postgres";

impl Checker<'_, '_> {
    /// What to write in place of what needs the trait `of`, which the type `item` of the library does
    /// not have on purpose.
    pub(crate) fn instead_of(&self, item: ItemId, of: ItemId) -> Option<String> {
        let is = |known| self.context.module_type(known) == Some(item);
        let advice = if is(names::SECRET) {
            HOW_TO_WRITE_A_SECRET
        } else if self.is_ready(of) && self.is_of_this_package(item) {
            let (of, name) = (self.text(of.name), self.text(item.name));
            return Some(format!(
                "write `impl {of} for {name} {{}}`, which uses the functions that the trait \
                 already has, or write your own in the braces"
            ));
        } else if self.context.prelude_trait("Iter") != Some(of) {
            return None;
        } else if self.context.is_stream(item) {
            "a stream can be used only in a `for`; for an array of all its values, write \
             `stream.to_array()`"
        } else if is(names::FEED) {
            "write `for value in feed.values()? { ... }`"
        } else if self.context.option() == Some(item) {
            "take out what is in it first, as in `if let Some(items) = found { ... }`"
        } else if self.is_of_this_package(item) {
            let name = self.text(item.name);
            return Some(format!(
                "write an array in it after `in`, or write `impl Iter for {name}` with `start` and \
                 `next`, which `asterion doc Iter` shows"
            ));
        } else {
            return None;
        };
        Some(advice.to_owned())
    }

    /// Whether an implementation of the trait can be empty, because each function has a body.
    fn is_ready(&self, of: ItemId) -> bool {
        let declared = self.context.declared_trait(of);
        declared.is_some_and(|declared| {
            !declared.members.is_empty() && declared.members.iter().all(|member| member.has_body)
        })
    }

    /// Whether the package that this code belongs to declares the type, and is not the library.
    pub(crate) fn is_of_this_package(&self, item: ItemId) -> bool {
        let modules = self.context.program().modules;
        let package = modules.package_of(item.file);
        package != PackageId::LIBRARY && package == modules.package_of(self.item.file)
    }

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

    /// Whether a type lacks a trait only because the trait could not be found where the type is
    /// declared, which was reported there.
    pub(super) fn follows_from_failed_trait(&mut self, missing: &Missing) -> bool {
        let Missing::Implementation { ty, of } = *missing else {
            return false;
        };
        let is_error = |found: Option<Definition>| matches!(found, Some(Definition::Error(_)));
        let error = if let Ty::Named(item, _) = *self.unifier.get(ty) {
            self.failed_deriving(item)
        } else {
            None
        };
        self.note_failed(error);
        // Nothing says what the type is, because of another mistake.
        let is_lost = self.error.is_some() && self.unifier.is(ty, Primitive::Never);
        is_lost || error.is_some() || is_error(self.context.names.own.find(of.name))
    }

    /// The mistake in a trait after `deriving` of a type, if one could not be found.
    fn failed_deriving(&self, item: ItemId) -> Option<ErrorReported> {
        let SignatureKind::Type(_, derived) = &(self.context.signatures)(item)?.kind else {
            return None;
        };
        derived.iter().find_map(|derived| derived.of.err())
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
    /// compares, shows, or logs a type of this package that lacks it.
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
        let is_display = self.context.prelude_trait("Display") == Some(of);
        // [MOD-17] An opaque type passes on the text for people as well.
        let passes_on = is_display && self.is_wrapper(item);
        let derived = if passes_on { "Display" } else { derived };
        let Some(report) = self.with_deriving_of(report.clone(), ty, of, derived) else {
            return report;
        };
        if !is_display || passes_on {
            return report;
        }
        let name = self.text(item.name);
        report.note(format!(
            "then `.debug()` shows it to developers; to show it to people, write `impl Display for \
             {name}`"
        ))
    }

    /// Says that `ty`, which is called with a function of the trait `of`, does not implement it, and what to
    /// write so that it does: `deriving (Debug)`, or an implementation.
    pub(in crate::traits) fn with_implementation(
        &self,
        report: Report,
        ty: TyId,
        of: ItemId,
    ) -> Report {
        let without = format!(
            "`{}` does not implement `{}`",
            self.writer().text(ty),
            self.text(of.name)
        );
        let program = self.context.program();
        let mut derived = DERIVED_FOR_CALLS.into_iter();
        let derived = derived.find(|known| program.modules.is(of, *known, program.symbols));
        let mut prelude = ["Debug", "Eq", "Ord"].into_iter();
        let prelude = prelude.find(|name| self.context.prelude_trait(name) == Some(of));
        if let Some(derived) = prelude.or(derived.map(|known| known.name))
            && let Some(report) = self.with_deriving_of(report.clone(), ty, of, derived)
        {
            return report.note(format!(
                "{without}: add `deriving ({derived})` to its declaration"
            ));
        }
        if let Ty::Named(item, _) = *self.unifier.get(ty)
            && let Some(instead) = self.instead_of(item, of)
        {
            return report.note(without).note(instead);
        }
        report.note(match self.implementation_to_write(ty, of) {
            Some(written) => format!("{without}: to add it, write {written}"),
            None => without,
        })
    }

    /// The report with the fix that adds `deriving (derived)` to the type `ty`, if that can be added.
    fn with_deriving_of(
        &self,
        report: Report,
        ty: TyId,
        of: ItemId,
        derived: &str,
    ) -> Option<Report> {
        let Ty::Named(item, _) = *self.unifier.get(ty) else {
            return None;
        };
        if !self.can_add_deriving(item, of) {
            return None;
        }
        let location = self.context.name_of(item);
        let name = self.text(item.name);
        let edit = Edit::Derive {
            location,
            name: derived.to_owned(),
        };
        let title = format!("add `deriving ({derived})` to `{name}`");
        let label = format!("add `deriving ({derived})` to this type");
        let mut fix = Fix::new(title, edit);
        // [TYP-24] What another module imports is not known here.
        if item.file == self.item.file && self.text(of.name) == derived {
            fix.edits.extend(self.import_of(of));
        }
        Some(report.label(location, label).fix(fix))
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
        let is_shown = ["Display", "Debug"]
            .iter()
            .any(|name| self.context.prelude_trait(name) == Some(of));
        is_shown.then_some("Debug")
    }

    /// Whether `item` is an opaque type around another.
    fn is_wrapper(&self, item: ItemId) -> bool {
        let declared = self.context.declared(item);
        declared.is_some_and(|declared| matches!(declared.definition, TypeDefinition::Wrapper(_)))
    }

    /// Whether `item` is a type of this package that `deriving` can add `of` to: a record, one with variants,
    /// or an opaque type, which needs more than the name of a trait that makes values (MOD-21).
    fn can_add_deriving(&self, item: ItemId, of: ItemId) -> bool {
        let program = self.context.program();
        let makes = [names::ARBITRARY, names::DECODE];
        let mut makes = makes.into_iter();
        let makes_values = makes.any(|known| program.modules.is(of, known, program.symbols));
        let is_open = self.context.declared(item).is_some_and(|declared| {
            matches!(
                declared.definition,
                TypeDefinition::Record(_) | TypeDefinition::Sum(_)
            )
        });
        let can_have = is_open || self.is_wrapper(item) && !makes_values;
        let is_derived = self
            .context
            .program()
            .item(self.item)
            .is_some_and(Item::is_derived);
        can_have && self.is_of_this_package(item) && !self.context.is_hidden(of) && !is_derived
    }
}
