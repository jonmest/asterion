//! Effects that code has and that the function around it does not say (EFF-06).
//!
//! All that one function does not say are one message at the end, because one change of its type
//! solves them. The effects of closures, tests, and other code that cannot have them are reported one
//! by one.

use std::mem;

use asterion_diag::{
    Diagnostics, Difference, Edit, ErrorReported, Fix, Item, List, Part, Report, Side,
};
use asterion_resolve::{SignatureKind, Visibility};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::scopes::{Limit, Need, Performed};
use crate::traits::functions;
use crate::types::headline;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Comparison;

/// The most places that a message about missing effects marks.
const PLACES: usize = 5;

/// An effect that the signature of the function does not say.
#[derive(Debug, Clone)]
pub(crate) struct Missing {
    effect: TyId,
    /// The code that performs it.
    source: Performed,
    /// The call in the function itself, which can be one around that code.
    through: NodeId,
    /// The effects of the signature.
    declared: TyId,
}

impl Checker<'_, '_> {
    /// Reports the effects in `missing`, which `need` has and the code around it cannot have.
    pub(crate) fn report_missing_effects(&mut self, missing: &[TyId], need: &Need) {
        let is_of_trait =
            || functions::trait_function(self.item, self.signature, &self.context).is_some();
        let is_signature = need.limit == Limit::Signature && !is_of_trait();
        for effect in missing {
            if !is_signature || self.never_happens(*effect) {
                self.report_missing_effect(*effect, need);
                continue;
            }
            let source = self.source(&need.performed, *effect);
            self.found.missing.push(Missing {
                effect: *effect,
                source,
                through: need.performed.node,
                declared: need.to,
            });
            // The message comes at the end, and what depends on this is no mistake of its own.
            self.error = self.error.or(Some(self.reported_at_the_end()));
        }
    }

    /// Proof of the error that `report_missing_from_signature` reports.
    fn reported_at_the_end(&self) -> ErrorReported {
        let place = self.context.name_of(self.item);
        Diagnostics::default().error(Report::new(SpecRule::EFF_06, place, "effects are missing"))
    }

    /// Reports the effects that the signature does not say: one in a sentence, and several with
    /// one place for each.
    pub(crate) fn report_missing_from_signature(&mut self) {
        let missing = mem::take(&mut self.found.missing);
        let Some(first) = missing.first() else { return };
        let mut effects: Vec<TyId> = Vec::new();
        let mut shown: Vec<&Missing> = Vec::new();
        for missing in &missing {
            let is_same =
                |other: &TyId| self.unifier.compare(missing.effect, *other) == Comparison::Equal;
            let is_new = !effects.iter().any(is_same);
            // Each failure can be caught where it happens, but the function gets an effect once.
            if is_new || self.error_of(missing.effect).is_some() {
                shown.push(missing);
            }
            if is_new {
                effects.push(missing.effect);
            }
        }
        shown.truncate(PLACES);
        let same_place = shown
            .iter()
            .all(|other| other.source.node == first.source.node);
        let function = self.text(self.item.name);
        let message = match (&effects[..], first.source.name) {
            ([only], name) => {
                let can = self.can(*only, name);
                format!("{can}, but the type of `{function}` does not say so")
            }
            (several, Some(name)) if same_place => format!(
                "`{}` has the effects {}, but the type of `{function}` does not say so",
                self.text(name),
                self.quoted(several)
            ),
            (several, _) => format!(
                "`{function}` has the effects {}, but its type does not say so",
                self.quoted(several)
            ),
        };
        let place = self.place(first.source.node);
        let mut report = Report::new(SpecRule::EFF_06, place, message);
        let is_one = effects.len() == 1;
        let several: &[&Missing] = if same_place { &[] } else { &shown };
        for missing in several {
            if !is_one || missing.source.node != first.source.node {
                let can = self.can(missing.effect, missing.source.name);
                report = report.label(self.place(missing.source.node), can);
            }
        }
        report = self.passed_on(report, &first.source, first.through);
        if !is_one {
            report = self.with_whole_row(report, first.declared, &effects);
        }
        report = report.note(self.advice_for_signature(&effects, &shown));
        report = self.with_tag_advice(report, first.source.node);
        report = self.with_effects_to_add(report, &effects);
        report = self.with_try_to_add(report, &effects, first);
        let is_main = self.text(self.item.name) == asterion_resolve::MAIN;
        self.report(if is_main {
            self.with_advice_for_main(report)
        } else {
            self.with_echo(report, &first.source)
        });
    }

    /// Offers to catch the failure of a call, if that is all that is missing.
    fn with_try_to_add(&self, report: Report, effects: &[TyId], missing: &Missing) -> Report {
        let source = &missing.source;
        let can_be_caught = source.name.is_some() && self.error_of(missing.effect).is_some();
        if effects.len() != 1 || !can_be_caught {
            return report;
        }
        let edit = Edit::Try(self.place(source.node));
        report.fix(Fix::new("catch the failure with `try`", edit))
    }

    /// Offers to write these effects into the type of the function, with the imports that they need.
    fn with_effects_to_add(&self, report: Report, effects: &[TyId]) -> Report {
        let texts = effects.iter().map(|effect| self.writer().text(*effect));
        let function = self.text(self.item.name);
        let title = format!(
            "add {} to the effects of `{function}`",
            self.quoted(effects)
        );
        let edit = Edit::Effects {
            function: self.context.name_of(self.item),
            effects: texts.collect(),
        };
        report.fix(self.with_imports(Fix::new(title, edit), effects))
    }

    /// Names `echo` if what is performed is `print` or `print_line`, which many write only to look
    /// at a value (PRG-77).
    fn with_echo(&self, report: Report, performed: &Performed) -> Report {
        let name = performed.name.map(|name| self.text(name));
        let is_printing = matches!(name.as_deref(), Some("print" | "print_line"));
        if !is_printing || performed.operation.is_some() {
            return report;
        }
        report.note("to look at a value while you find a mistake, `echo(value)` needs no effect")
    }

    /// Says that `main` can leave out its effects (PRG-78).
    fn with_advice_for_main(&self, report: Report) -> Report {
        let item = self.context.program().item(self.item);
        let is_private = item.is_some_and(|item| item.visibility == Visibility::Private);
        report.note(if is_private {
            "`main` can also leave out `does`, and then its code says them"
        } else {
            asterion_resolve::PUBLIC_MAIN
        })
    }

    /// Marks the call that passes on the effect of code in a closure.
    pub(crate) fn passed_on(&self, report: Report, source: &Performed, through: NodeId) -> Report {
        if source.node == through {
            return report;
        }
        report.label(self.place(through), "this call passes it on")
    }

    fn quoted(&self, effects: &[TyId]) -> String {
        let texts = effects.iter().map(|effect| self.writer().text(*effect));
        let quoted: Vec<_> = texts.map(|text| format!("`{text}`")).collect();
        headline::listed(&quoted)
    }

    /// Shows the effects that the signature has, and those that it does not say.
    fn with_whole_row(&self, report: Report, declared: TyId, missing: &[TyId]) -> Report {
        let known = self.writer().effects(declared);
        if known.is_empty() {
            return report;
        }
        let item = |only, text| Item {
            only,
            part: Part::Same(text),
        };
        let missing = missing.iter().map(|effect| self.writer().text(*effect));
        let missing = missing.map(|text| item(Some(Side::Actual), text));
        let items = known.into_iter().map(|text| item(None, text));
        let effects = Part::List(List {
            open: "does ".to_owned(),
            items: items.chain(missing).collect(),
            close: String::new(),
        });
        report.difference(Difference::new(effects, None))
    }

    /// What to write so that the function says these effects.
    /// `places` are where the code has them.
    fn advice_for_signature(&self, missing: &[TyId], places: &[&Missing]) -> String {
        let function = self.text(self.item.name);
        let declared = self.found.row.map(|row| self.writer().effects(row));
        let mut all = declared.unwrap_or_default();
        let has_none = all.is_empty();
        let texts: Vec<_> = missing
            .iter()
            .map(|effect| self.writer().text(*effect))
            .collect();
        let write = if !has_none && let [only] = &texts[..] {
            format!("add `{only}` to the effects of `{function}`")
        } else {
            all.extend(texts);
            format!(
                "write `does {}` after the type of the result",
                all.join(", ")
            )
        };
        let failures = missing
            .iter()
            .filter(|effect| self.error_of(**effect).is_some());
        // `Fail.raise` and `?` fail themselves, and only the failure of a call can be caught.
        let mut failing = places
            .iter()
            .filter(|place| self.error_of(place.effect).is_some());
        let can_be_caught = failing.all(|place| place.source.name.is_some());
        if !can_be_caught || failures.clone().count() == 0 {
            write
        } else if failures.count() == missing.len() {
            format!("catch the failure with `try` before the call, or {write} to pass it on")
        } else {
            format!("{write}, or catch a failure with `try` before its call")
        }
    }

    /// Reports an effect that a closure, a constant, a guard, a test, or a function of an
    /// implementation cannot have.
    pub(crate) fn report_missing_effect(&mut self, effect: TyId, need: &Need) {
        if self.never_happens(effect) {
            self.report_nothing_to_pass_on(need.performed.name, need.performed.node);
            return;
        }
        let source = self.source(&need.performed, effect);
        let text = self.writer().text(effect);
        let can = self.can(effect, source.name);
        let handle = if self.error_of(effect).is_some() {
            "catch the failure with `try`"
        } else {
            "handle the effect with `handle`"
        };
        let (rule, but, advice) = match need.limit {
            Limit::Signature | Limit::Main => {
                let function = self.text(self.item.name);
                let advice = self.advice_in_implementation(effect, handle);
                let advice = advice.unwrap_or_else(|| self.advice_for_signature(&[effect], &[]));
                let but = format!("the type of `{function}` does not say so");
                (SpecRule::EFF_06, but, advice)
            }
            Limit::Closure => (
                SpecRule::EFF_06,
                "this closure should not".to_owned(),
                self.advice_for_closure(effect, handle),
            ),
            Limit::BlockAfterCall => (
                SpecRule::EFF_06,
                "the block after the call should not".to_owned(),
                self.advice_for_closure(effect, handle),
            ),
            Limit::With => (
                SpecRule::EFF_06,
                "the code after `with` should not".to_owned(),
                handle.to_owned(),
            ),
            Limit::Value => (
                SpecRule::EFF_09,
                "it should not here".to_owned(),
                format!("{handle}, in a closure"),
            ),
            Limit::Constant => (
                SpecRule::EFF_06,
                "a value outside of functions cannot".to_owned(),
                self.advice_for_constant(handle, &text),
            ),
            Limit::Guard => (
                SpecRule::EXP_14,
                "the condition of an arm should not".to_owned(),
                handle.to_owned(),
            ),
            Limit::Test => (
                SpecRule::MOD_23,
                "this test does not handle it".to_owned(),
                self.advice_for_test(effect).unwrap_or(handle).to_owned(),
            ),
        };
        let report = Report::new(rule, self.place(source.node), format!("{can}, but {but}"));
        let report = self.passed_on(report.note(advice), &source, need.performed.node);
        let report = self.with_tag_advice(report, source.node);
        self.report(self.with_echo(report, &source));
    }

    /// What the library has for a test that uses an effect of the system.
    fn advice_for_test(&self, effect: TyId) -> Option<&'static str> {
        if let Ty::Effect(item, _) = self.unifier.get(effect) {
            self.context.for_tests(*item)
        } else {
            None
        }
    }

    /// What a closure may not do can often be done once, before it.
    fn advice_for_closure(&self, effect: TyId, handle: &str) -> String {
        if self.error_of(effect).is_some() {
            return handle.to_owned();
        }
        format!("{handle}, or do it before, as in `let value = ...`, and use the value here")
    }

    /// What helps when a top-level `let` has an effect: a function without parameters can have it
    /// (PRG-04).
    fn advice_for_constant(&self, handle: &str, effect: &str) -> String {
        let name = self.text(self.item.name);
        let ty = self.results.first().map(|want| self.writer().text(want.ty));
        let ty = ty.unwrap_or_default();
        format!(
            "{handle}, or make `{name}` a function without parameters: \
             `fn {name}() -> {ty} does {effect}`"
        )
    }

    /// What helps when a function of an implementation has an effect that the function of the trait
    /// does not allow: writing it in the implementation alone is a mistake too (EFF-09). `None`
    /// if this is no such function, or if the trait allows the effect.
    fn advice_in_implementation(&self, effect: TyId, handle: &str) -> Option<String> {
        let wanted = functions::trait_function(self.item, self.signature, &self.context)?;
        let signature = (self.context.signatures)(wanted)?;
        let SignatureKind::Function(function) = &signature.kind else {
            return None;
        };
        let name = self.text(wanted.name);
        if let Ty::Effect(item, _) = self.unifier.get(effect) {
            let mut allowed = function.effects.effects.iter();
            if allowed.any(|allowed| allowed.effect == *item) {
                return None;
            }
            let advice = format!(
                "{handle}, or first allow it in the trait, in `{name}`: a function of an \
                 implementation can have only the effects that the trait allows"
            );
            return Some(advice);
        }
        let text = self.writer().text(effect);
        Some(format!(
            "a function of an implementation can have only the effects that the trait allows, and \
             `{name}` does not allow `{text}`"
        ))
    }
}
