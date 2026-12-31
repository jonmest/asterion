//! Which effects of a call that are still open are failures, decided when nothing else can say more.

use std::mem;

use asterion_diag::Report;
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::Callable;
use crate::code::effects::scopes::{Limit, Need, Performed, Which};
use crate::found::OpenKind;
use crate::types::rows::{Waiting, When};
use crate::types::ty::{Row, Ty, TyId};
use crate::types::unify::Comparison;

/// Code that waits until it is clear which of its failures is which type parameter.
struct Failing {
    failures: Vec<TyId>,
    /// The types of the effects in `to` that are not known.
    undecided: Vec<TyId>,
    to: TyId,
    limit: Limit,
    node: NodeId,
}

impl Checker<'_, '_> {
    /// Decides which failure is which parameter of a function that was called, as the `X` of
    /// `attempt[T, X, E](body: fn() -> T does (Fail[X], E))`, as soon as the arguments are checked,
    /// because what the call gives depends on it. Two that both fit are reported (EFF-07).
    pub(super) fn settle_call(&mut self, callable: &Callable) {
        self.check_closures_of_row(callable.row);
        let Some(rest) = self.unifier.effects(callable.row).rest else {
            return;
        };
        let mut waiting = Vec::new();
        for need in &self.needs {
            let is_same = self.unifier.effects(need.to).rest == Some(rest);
            if need.waiting == Waiting::ForTypes && is_same {
                let known = self.unifier.effects(need.performed.row).known;
                let is_caught = |effect: &TyId| need.performed.caught.contains(effect);
                let fails = |effect: &TyId| self.error_of(*effect).is_some() && !is_caught(effect);
                waiting.push(Failing {
                    failures: known.into_iter().filter(fails).collect(),
                    undecided: self.undecided_in(need.to),
                    to: need.to,
                    limit: need.limit,
                    node: need.performed.node,
                });
            }
        }
        waiting.retain(|failing| !failing.failures.is_empty());
        // Code whose failures can be the same type parameter is compared at once. Other calls can have
        // the same variable for more effects, as those that give the elements of an array.
        while !waiting.is_empty() {
            let first = waiting.remove(0);
            let is_with_first = |other: &Failing| {
                let mut undecided = other.undecided.iter();
                undecided.any(|effect| first.undecided.contains(effect))
            };
            let (together, others) = waiting.into_iter().partition(is_with_first);
            waiting = others;
            self.settle_together(callable.name, first, together);
        }
    }

    /// The types in the effects of a row that are not known.
    fn undecided_in(&self, row: TyId) -> Vec<TyId> {
        let known = self.unifier.effects(row).known.into_iter();
        let undecided = known.flat_map(|effect| self.unifier.variables_in(effect));
        undecided.collect()
    }

    fn settle_together(&mut self, name: Option<Symbol>, first: Failing, others: Vec<Failing>) {
        // Each effect once, so that the same failure at two places is one.
        let mut distinct: Vec<TyId> = Vec::new();
        let others = others.into_iter().flat_map(|other| other.failures);
        for effect in first.failures.into_iter().chain(others) {
            let is_same = |other: &TyId| self.unifier.compare(effect, *other) == Comparison::Equal;
            if !distinct.iter().any(is_same) {
                distinct.push(effect);
            }
        }
        let row = self.unifier.types.add(Ty::Row(Row::sorted(distinct)));
        let need = Need {
            performed: Performed {
                row,
                caught: Vec::new(),
                name,
                operation: None,
                node: first.node,
                call: None,
            },
            to: first.to,
            limit: first.limit,
            closure: None,
            which: Which::All,
            waiting: Waiting::No,
        };
        self.include(need, When::Last);
    }

    /// Reports calls whose function turned out to fail only through code after the call.
    pub(crate) fn check_open_calls(&mut self) {
        for call in mem::take(&mut self.found.open_calls) {
            if self.error.is_some() || call.kind == OpenKind::PassedOn {
                continue;
            }
            let late = self.failures_of(call.row).into_iter().find(|effect| {
                let is_same =
                    |other: &TyId| self.unifier.compare(*effect, *other) == Comparison::Equal;
                !call.failures.iter().any(is_same)
            });
            let Some(late) = late.filter(|late| !self.never_happens(*late)) else {
                continue;
            };
            if call.kind == OpenKind::Stream {
                self.report_late_failure_of_loop(call.id, late);
                continue;
            }
            let can = self.can(late, call.name);
            let message = format!("{can}, but only code after this call says so");
            let place = self.place(self.node(call.id));
            let called = self.called_text(call.id);
            let advice = format!(
                "write the type of `{called}` where it is made, with its `does`, so that it is known \
                 here whether the call gives a `Result`"
            );
            self.report(Report::new(SpecRule::EFF_19, place, message).note(advice));
        }
    }
}
