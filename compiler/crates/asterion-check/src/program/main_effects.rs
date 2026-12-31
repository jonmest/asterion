//! A `main` that leaves out its effects, which are then those of its code (PRG-78).

use std::mem;

use asterion_diag::Report;
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;
use asterion_spec::library::{names, paths};

use crate::checker::Checker;
use crate::code::effects::scopes::Performed;
use crate::program::system_effects::{self, ONLY_IN_TESTS};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Comparison;

impl Checker<'_, '_> {
    /// Reports what the code of `main` does and the system cannot handle, where it does that: an
    /// effect of the program that no handler around it handles, and a failure without a text.
    pub(crate) fn check_effects_of_main(&mut self) {
        let mut seen: Vec<TyId> = Vec::new();
        for performed in mem::take(&mut self.found.of_main) {
            for effect in self.unifier.effects(performed.row).known {
                let mut is_seen = false;
                for other in &seen {
                    is_seen |= self.unifier.compare(effect, *other) == Comparison::Equal;
                }
                if !is_seen && self.performs(&performed, effect) {
                    seen.push(effect);
                    self.check_effect_of_main(&performed, effect);
                }
            }
        }
    }

    /// Reports `http.serve(..)` in the `main` of a page: the system handles the effect only in native programs.
    /// Code that names the effect has a message there.
    // [PKG-03]
    fn check_target(&mut self, performed: &Performed, effect: TyId, item: ItemId) {
        let source = self.source(performed, effect);
        let modules = self.context.program().modules;
        let (file, name) = (modules.place_of(item), self.text(item.name));
        let called = source.call.map(|call| self.called_text(call));
        let called = called.unwrap_or_else(|| name.clone());
        let denial = modules.call_without_target(self.item.file, file, &name, &called);
        if let Some(denial) = denial {
            self.report(denial.report(self.place(source.node)));
        }
    }

    fn check_effect_of_main(&mut self, performed: &Performed, effect: TyId) {
        let Ty::Effect(item, _) = *self.unifier.get(effect) else {
            return;
        };
        if self.context.is_system_effect(item) {
            self.check_target(performed, effect, item);
            return;
        }
        let source = self.source(performed, effect);
        let can = self.can(effect, source.name);
        let mut rule = SpecRule::PRG_03;
        let (message, note) = if let Some(error) = self.error_of(effect) {
            let is_open = !self.unifier.variables_in(error).is_empty();
            if is_open || self.implements(error, "Display") {
                return;
            }
            let error = self.writer().text(error);
            let message = format!(
                "{can}, which cannot end the program, because `{error}` does not implement \
                 `Display`"
            );
            let look = self.how_to_look(&source, effect);
            let note = format!("{look}, or write `impl Display for {error}`");
            (message, note)
        } else if self.context.is_of_tests(item) {
            rule = SpecRule::MOD_30;
            (
                system_effects::only_in_tests(source.name.map(|name| self.text(name)).as_deref()),
                ONLY_IN_TESTS.to_owned(),
            )
        } else {
            let note = if self.context.is(item, names::LOG) {
                format!(
                    "write `with {}` at the start of `main`, or `with {}` if nobody wants to hear it, \
                     and `import {}`",
                    names::LOG_WRITTEN.in_code(),
                    names::LOG_IGNORED.in_code(),
                    paths::LOG
                )
            } else {
                format!(
                    "put a `handle` around this code with a clause for each operation of `{}`, or \
                     call a function that has one; only effects of the standard library, such as \
                     `Console`, need none",
                    self.writer().text(effect)
                )
            };
            (format!("{can}, but nothing handles that effect"), note)
        };
        let report = Report::new(rule, self.place(source.node), message).note(note);
        let report = self.passed_on(report, &source, performed.node);
        self.report(report);
    }

    /// Reports the use of a `main` whose effects only its code says.
    pub(crate) fn called_main(&mut self, node: NodeId) -> TyId {
        let message = "`main` cannot be called, because its type does not say its effects";
        let advice = "put this code into a function of its own, with its effects after `does`, and \
                    call that one";
        let report = Report::new(SpecRule::PRG_78, self.place(node), message).note(advice);
        let error = self.report(report);
        self.poison(error)
    }
}
