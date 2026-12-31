//! Effects that code has and that the function around it does not say (EFF-06).
//!
//! All that one function does not say are one message at the end, because one change of its type
//! solves them. The effects of closures, tests, and other code that cannot have them are reported one
//! by one.

use std::mem;

use asterion_diag::{
    Diagnostics, Difference, Edge, Edit, ErrorReported, Fix, Hint, Item, List, Part, Report, Side,
};
use asterion_resolve::{SignatureKind, Visibility};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::scopes::{Limit, Need, Performed};
use crate::program::system_effects;
use crate::traits::functions;
use crate::types::headline;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Comparison;

/// What to do about a failure that must not go on. The call has a `?`, or it would not go on.
pub(crate) const LOOK_AT_RESULT: &str = "leave out `?`, and look at the `Result` of the call";

/// The same for a failure that `Fail.raise` starts here.
const GIVE_RESULT: &str = "give a `Result` here, as with `Err(error)`";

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
    /// Where else a failure can go, if the code is in a clause.
    advice: Option<String>,
}

impl Missing {
    /// Whether it is an effect of the call at `node`, or of a function that this call gets.
    pub(crate) fn is_of(&self, node: NodeId) -> bool {
        self.through == node || self.source.node == node
    }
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
            let error = self.error_of(*effect);
            let advice = error.and_then(|error| self.advice_for_failure(error));
            self.found.missing.push(Missing {
                advice,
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
        let elsewhere: &[&Missing] = if same_place { &[] } else { &shown };
        let message = self.missing_from_signature(&effects, first, elsewhere);
        let place = self.place(first.source.node);
        let mut report = Report::new(SpecRule::EFF_06, place, message);
        let is_one = effects.len() == 1;
        for missing in elsewhere {
            if !is_one || missing.source.node != first.source.node {
                let can = self.can(missing.effect, missing.source.name);
                report = report.label(self.place(missing.source.node), can);
            }
        }
        report = self.passed_on(report, &first.source, first.through);
        if !is_one {
            report = self.with_whole_row(report, first.declared, &effects);
        }
        if let &[only] = &effects[..]
            && let Some(hint) = self.other_error(only, first.declared, &first.source)
        {
            report = report.hint(hint);
        }
        let of_clause = first.advice.as_ref().filter(|_| is_one);
        report = if let Some(advice) = of_clause {
            report.note(format!("leave out `?`: {advice}"))
        } else {
            let mut advice = self.advice_for_signature(&effects, &shown);
            if is_one && self.is_of_tests(first.effect) {
                let function = self.text(self.item.name);
                advice = format!("if only tests call `{function}`: {advice}");
            }
            let report = self.with_tag_advice(report.note(advice), first.source.node);
            self.with_effects_to_add(report, &effects)
        };
        let is_main = self.text(self.item.name) == asterion_resolve::MAIN;
        self.report(if is_main {
            self.with_advice_for_main(report)
        } else {
            self.with_echo(report, &first.source)
        });
    }

    /// What the signature does not say, in one sentence. `elsewhere` is where else effects are
    /// missing.
    fn missing_from_signature(
        &self,
        effects: &[TyId],
        first: &Missing,
        elsewhere: &[&Missing],
    ) -> String {
        let function = self.text(self.item.name);
        match (effects, first.source.name) {
            ([only], name) if self.is_of_tests(*only) => {
                system_effects::only_in_tests(name.map(|name| self.text(name)).as_deref())
            }
            ([only], name) => {
                let can = self.can(*only, name);
                format!("{can}, but the type of `{function}` does not say so")
            }
            (several, Some(name)) if elsewhere.is_empty() => format!(
                "`{}` has the effects {}, but the type of `{function}` does not say so",
                self.text(name),
                self.quoted(several)
            ),
            (several, _) => format!(
                "`{function}` has the effects {}, but its type does not say so",
                self.quoted(several)
            ),
        }
    }

    /// Whether an effect is `Test`, which no code of a program can have (MOD-30).
    fn is_of_tests(&self, effect: TyId) -> bool {
        matches!(*self.unifier.get(effect), Ty::Effect(item, _) if self.context.is_of_tests(item))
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

    /// How to make the error of the function out of the one of a call, if the function fails with
    /// one other error.
    fn other_error(&mut self, effect: TyId, declared: TyId, source: &Performed) -> Option<Hint> {
        let error = self.error_of(effect)?;
        let call = source
            .call
            .filter(|call| self.found.marked.contains(call))?;
        if self.found.several.get(&call).is_some() {
            return None;
        }
        let known = self.unifier.effects(declared).known;
        let errors: Vec<_> = known
            .iter()
            .filter_map(|known| self.error_of(*known))
            .collect();
        let &[own] = &errors[..] else { return None };
        let change = self.change_of_error(error, own);
        let own = self.writer().text(own);
        Some(Hint {
            message: format!(
                "turn it into the `{own}` that this function can fail with: `{}{change}?`",
                self.call_text(call)
            ),
            edits: vec![Edit::Insert {
                location: self.place(self.node(call)),
                side: Edge::After,
                text: change,
            }],
        })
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
        let failing = places
            .iter()
            .find(|place| self.error_of(place.effect).is_some());
        let look = failing.map_or_else(
            || LOOK_AT_RESULT.to_owned(),
            |place| self.how_to_look(&place.source, place.effect),
        );
        if !can_be_caught || failures.clone().count() == 0 {
            write
        } else if failures.count() == missing.len() {
            format!("{write} to pass it on, or {look}")
        } else {
            format!("{write}; for a failure, you can also {look}")
        }
    }

    /// Reports an effect that a closure, a constant, a guard, a test, or a function of an
    /// implementation cannot have.
    pub(crate) fn report_missing_effect(&mut self, effect: TyId, need: &Need) {
        if self.never_happens(effect) {
            self.report_nothing_to_pass_on(need.performed.name, need.performed.node);
            return;
        }
        if let Ty::Shared(variable) = *self.unifier.get(effect) {
            self.report_sharing(effect, variable, need);
            return;
        }
        let source = self.source(&need.performed, effect);
        let can = self.can(effect, source.name);
        // `Fail.raise` has no name in a message, and a `?` after a value is no call.
        let is_raise = source.name.is_none() && source.call.is_some();
        let handle = if self.error_of(effect).is_none() {
            "handle the effect with `handle`".to_owned()
        } else if let Some(room) = self.room_for_failures(need) {
            room
        } else if is_raise {
            GIVE_RESULT.to_owned()
        } else {
            self.how_to_look(&source, effect)
        };
        let (rule, but, advice) = self.not_allowed(effect, need.limit, &handle);
        let report = Report::new(rule, self.place(source.node), format!("{can}, but {but}"));
        let report = self.passed_on(report.note(advice), &source, need.performed.node);
        let report = self.with_tag_advice(report, source.node);
        self.report(self.with_echo(report, &source));
    }

    /// What to do in a closure or a function that is passed if it can fail in several ways, as the one
    /// of a route can, and has one failure more than that.
    // [EFF-51]
    fn room_for_failures(&self, need: &Need) -> Option<String> {
        let is_passed = matches!(
            need.limit,
            Limit::Closure | Limit::BlockAfterCall | Limit::With | Limit::Value
        );
        let known = self.unifier.effects(need.to).known;
        let errors = known.into_iter().filter_map(|effect| self.error_of(effect));
        let errors: Vec<_> = errors.collect();
        (is_passed && errors.len() > 1).then(|| {
            format!(
                "this code can fail only with {}: turn one failure into another with `map_err`, or \
                 handle one of them",
                self.quoted(&errors)
            )
        })
    }

    /// The rule that code with this limit breaks if it has `effect`, what the code cannot do, and
    /// what helps. `handle` says how to keep the effect here.
    fn not_allowed(&self, effect: TyId, limit: Limit, handle: &str) -> (SpecRule, String, String) {
        match limit {
            Limit::Signature | Limit::Main => {
                let function = self.text(self.item.name);
                let advice = self.advice_in_implementation(effect, handle);
                let advice = advice.unwrap_or_else(|| self.advice_for_signature(&[effect], &[]));
                let but = format!("the type of `{function}` does not say so");
                (SpecRule::EFF_06, but, advice)
            }
            Limit::Closure => (
                SpecRule::EFF_06,
                "this closure must not".to_owned(),
                self.advice_for_closure(effect, handle),
            ),
            Limit::BlockAfterCall => (
                SpecRule::EFF_06,
                "the block after the call must not".to_owned(),
                self.advice_for_closure(effect, handle),
            ),
            Limit::With => (
                SpecRule::EFF_06,
                "the code after `with` must not".to_owned(),
                handle.to_owned(),
            ),
            Limit::Value => (
                SpecRule::EFF_09,
                "a function that can do that is not allowed here".to_owned(),
                format!("{handle}, in a closure"),
            ),
            Limit::Constant => (
                SpecRule::EFF_06,
                "a `let` outside of functions must not".to_owned(),
                self.advice_for_constant(handle, &self.writer().text(effect)),
            ),
            Limit::Guard => (
                SpecRule::EXP_14,
                "the condition of an arm must not".to_owned(),
                handle.to_owned(),
            ),
            Limit::Test => (
                SpecRule::MOD_23,
                "this test does not handle it".to_owned(),
                self.advice_for_test(effect)
                    .unwrap_or_else(|| handle.to_owned()),
            ),
        }
    }

    /// What the library has for a test that uses an effect of the system.
    fn advice_for_test(&self, effect: TyId) -> Option<String> {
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
