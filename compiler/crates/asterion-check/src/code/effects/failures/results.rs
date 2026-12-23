//! What a call gives (EFF-19). If its effects name a `Fail[X]`, it gives a `Result[T, X]`, and a `?`
//! after it passes the failure on instead (EFF-18), without a `Result` in between.

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{Argument, Author, ClosureForm, Expr, ExprId, Primitive};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::{Call, Callable};
use crate::code::effects::operations::Destination;
use crate::code::effects::scopes::{Need, Performed};
use crate::found::{OpenCall, OpenKind, TypeAt};
use crate::types::mismatch::Want;
use crate::types::rows::{Waiting, When};
use crate::types::ty::{Row, Ty, TyId};
use crate::types::unify::{Comparison, VariableKind};

/// Where the failures of a call go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Into the `Result` that the call gives.
    Kept,
    /// To the code around it: a `?` follows the call, or `deriving` wrote it.
    PassedOn,
    /// To the code around it, because its function never gives a value.
    Stops,
    /// To the code around it, because it is the call of a `with` (EXP-51).
    With,
}

/// What is known about the result of a call before its arguments are checked.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Expected {
    way: Way,
    /// A `Fail` that the function names itself, and not only through its type parameters.
    named: Option<TyId>,
    /// What is needed in the place of the call.
    want: Option<Want>,
    /// What the function should give, if that is clear before it is known whether it can fail.
    given: Option<Want>,
    /// The failure with the error of the `Result` that is needed.
    failure: Option<TyId>,
    /// Whether the functions that are arguments can still bring a failure.
    is_open: bool,
}

impl Expected {
    /// Where the failures of closures that are arguments end up.
    pub(crate) fn destination(&self) -> Destination {
        match self.way {
            Way::Kept => Destination::Result(self.failure),
            Way::PassedOn | Way::Stops | Way::With => Destination::Around,
        }
    }
}

impl Checker<'_, '_> {
    /// Where the failures of a call go, and what its function should give.
    pub(crate) fn expected(&mut self, call: &Call<'_>, callable: &Callable) -> Expected {
        let effects = self.unifier.effects(callable.row);
        let mut known = effects.known.iter().copied();
        let named = known.find(|effect| self.error_of(*effect).is_some());
        let is_never = self.unifier.is(callable.result, Primitive::Never);
        let is_marked =
            self.found.marked.contains(&call.id) || self.body.author == Author::Deriving;
        let form = call.arguments.last();
        let way = if form.and_then(|last: &Argument| self.block_form(last.value))
            == Some(ClosureForm::With)
        {
            Way::With
        } else if is_never {
            Way::Stops
        } else if is_marked {
            Way::PassedOn
        } else {
            Way::Kept
        };
        let parts = call.want.and_then(|want| self.result_parts(want));
        let is_open = effects.rest.is_some();
        let fails = self.arguments_fail(call, callable);
        let is_closed = !is_open || fails == Some(false);
        let known = call.want.filter(|want| !self.is_undecided(want.ty));
        let gives_result = self.is_result(callable.result);
        let given = match way {
            Way::Kept if named.is_some() => parts.map_or(known, |(ok, _)| Some(ok)),
            Way::Kept if is_open => match parts {
                Some((ok, _)) => {
                    // A block with a failure in it gives `Result[Result[A, X], Y]`.
                    let is_whole = self.catches(callable) || gives_result && !self.is_result(ok.ty);
                    match fails {
                        _ if is_whole => call.want,
                        Some(true) => Some(ok),
                        Some(false) => call.want,
                        None => None,
                    }
                }
                None => known,
            },
            Way::PassedOn if named.is_none() && gives_result => {
                call.want.filter(|_| !is_closed && parts.is_some())
            }
            Way::Kept | Way::PassedOn | Way::Stops | Way::With => call.want,
        };
        let error = parts.map(|(_, error)| error);
        let error = error.filter(|error| !self.is_undecided(*error));
        let failure = self.context.fail().zip(error);
        Expected {
            way,
            named,
            want: call.want,
            given,
            failure: failure.map(|(fail, error)| self.failure(fail, error)),
            is_open: !is_closed,
        }
    }

    /// Whether a function gives the failure of a function that it gets as the error of a `Result`, as
    /// `attempt[T, X, E](body: fn() -> T does (Fail[X], E)) -> Result[T, X]` does.
    fn catches(&self, callable: &Callable) -> bool {
        let Some((_, error)) = self.parts_of_result(callable.result) else {
            return false;
        };
        let is_caught = |parameter: &TyId| {
            let Ty::Function(function) = self.unifier.get(*parameter) else {
                return false;
            };
            let known = self.unifier.effects(function.row).known;
            let mut errors = known.into_iter().filter_map(|effect| self.error_of(effect));
            errors.any(|other| self.unifier.resolve(other) == self.unifier.resolve(error))
        };
        self.is_undecided(error) && callable.parameters.iter().any(is_caught)
    }

    /// Lets what the result of a call is used for say what the type arguments are. If it does not
    /// fit, that is reported after the arguments.
    pub(crate) fn use_expected(&mut self, callable: &Callable, expected: &Expected) {
        if expected.way == Way::Stops {
            if let Some(want) = expected.want {
                self.unifier.never_by_default(want.ty);
            }
            return;
        }
        if let Some(want) = expected.given {
            let _fits = self.unifier.unify(callable.result, want.ty);
        } else if expected.way == Way::PassedOn
            && !expected.is_open
            && let Some((ok, error)) = self.parts_of_result(callable.result)
        {
            // `?` takes the value out of a `Result` that the function gives, and its error has to
            // be the one that the code around can fail with.
            if let Some(want) = expected.want {
                let _fits = self.unifier.unify(ok, want.ty);
            }
            if self.is_undecided(error)
                && let Some(fail) = self.context.fail()
                && let Some(only) = self.only_effect(fail)
                && let Some(only) = self.error_of(only)
            {
                let _fits = self.unifier.unify(error, only);
            }
        }
    }

    /// Adds the effects of a call to those of the code around it, and returns the type of what it
    /// gives.
    // [EFF-19]
    pub(crate) fn give(
        &mut self,
        call: &Call<'_>,
        callable: &Callable,
        expected: &Expected,
    ) -> TyId {
        self.settle_call(callable);
        let failures = self.failures_of(callable.row);
        if failures.is_empty() && self.unifier.effects(callable.row).error.is_some() {
            // An effect that could not be found, which is reported already, can be the failure that a
            // `?` after the call passes on.
            self.found.passing.insert(call.id);
        }
        let mut caught = Vec::new();
        let ty = match (expected.way, &failures[..]) {
            (Way::Kept | Way::PassedOn | Way::Stops, []) => callable.result,
            (Way::Kept, &[effect]) => {
                caught.push(effect);
                // Code that never ends fits everywhere (TYP-04), also in the `Result`.
                let wanted = expected.want.and_then(|want| self.result_parts(want));
                let ok = match wanted {
                    Some((ok, _)) if self.unifier.is(callable.result, Primitive::Never) => ok.ty,
                    Some(_) | None => callable.result,
                };
                self.keep_failure(call.id, effect, ok)
            }
            (Way::Kept, &[first, second, ..]) => {
                caught.extend(&failures);
                self.report_two_failures(call.id, first, second)
            }
            (Way::Stops, _) => {
                self.found.passing.insert(call.id);
                if self.found.marked.contains(&call.id) {
                    self.report_question_after_stop(call.id);
                }
                callable.result
            }
            (Way::PassedOn, _) => {
                self.found.passing.insert(call.id);
                let is_marked = self.found.marked.contains(&call.id);
                if is_marked && self.needs_result(callable.result, expected.want) {
                    caught.extend(&failures);
                    self.report_question_too_much(call.id)
                } else {
                    callable.result
                }
            }
            (Way::With, _) => {
                self.check_question_of_with(call.id, callable, expected.named);
                self.found.passing.insert(call.id);
                callable.result
            }
        };
        if self.unifier.effects(callable.row).rest.is_some() && expected.way != Way::With {
            self.found.open_calls.push(OpenCall {
                id: call.id,
                row: callable.row,
                name: callable.name,
                failures: caught.clone(),
                kind: if expected.way != Way::Kept && !failures.is_empty() {
                    OpenKind::PassedOn
                } else {
                    OpenKind::Kept
                },
            });
        }
        self.perform_except(call.id, callable, caught);
        ty
    }

    /// The `Result` that a call gives, whose function can fail with `effect` and gives an `ok`.
    fn keep_failure(&mut self, id: ExprId, effect: TyId, ok: TyId) -> TyId {
        let (Some(result), Some(error)) = (self.context.result(), self.error_of(effect)) else {
            return self.fail_broken(self.node(id), "the prelude has no failures");
        };
        self.found.caught.push(TypeAt { id, ty: effect });
        self.found.kept.insert(id);
        let ty = Ty::Named(result, Box::new([ok, error]));
        self.unifier.types.add(ty)
    }

    /// Adds the effects of a call to those of the code around it, without the failures that it
    /// keeps.
    fn perform_except(&mut self, id: ExprId, callable: &Callable, caught: Vec<TyId>) {
        let performed = Performed {
            row: callable.row,
            caught,
            name: callable.name,
            operation: self.called_effect(id),
            node: self.node(id),
            call: Some(id),
        };
        self.perform_all(id, performed);
    }

    /// The failures among some effects. Types that can be the same are the same.
    pub(crate) fn failures_of(&mut self, row: TyId) -> Vec<TyId> {
        let mut found: Vec<TyId> = Vec::new();
        for effect in self.unifier.effects(row).known {
            if self.error_of(effect).is_none() {
                continue;
            }
            let is_new = found
                .iter()
                .all(|other| self.unifier.unify(*other, effect).is_err());
            if is_new {
                found.push(effect);
            }
        }
        found
    }

    /// Whether `want` needs the `Result` of a call that gives a `given`, and not the value in it.
    fn needs_result(&mut self, given: TyId, want: Option<Want>) -> bool {
        let Some((ok, _)) = want.and_then(|want| self.result_parts(want)) else {
            return false;
        };
        let is_known = !self.is_undecided(given) && !self.unifier.is(given, Primitive::Never);
        is_known
            && !self.is_result(given)
            && self.unifier.compare(given, ok.ty) != Comparison::Different
    }

    /// Decides which failure is which parameter of a function that was called, as the `X` of
    /// `attempt[T, X, E](body: fn() -> T does (Fail[X], E))`, as soon as the arguments are checked,
    /// because what the call gives depends on it. Two that both fit are reported (EFF-07).
    fn settle_call(&mut self, callable: &Callable) {
        self.check_closures_of_row(callable.row);
        let Some(rest) = self.unifier.effects(callable.row).rest else {
            return;
        };
        let mut waiting = Vec::new();
        for (index, need) in self.needs.iter().enumerate() {
            let is_failure = |effect: &TyId| self.error_of(*effect).is_some();
            let fails = self
                .unifier
                .effects(need.performed.row)
                .known
                .iter()
                .any(is_failure);
            let is_same = self.unifier.effects(need.to).rest == Some(rest);
            if need.waiting == Waiting::ForTypes && is_same && fails {
                waiting.push(index);
            }
        }
        let Some(first) = waiting.first().and_then(|index| self.needs.get(*index)) else {
            return;
        };
        let (to, limit, node) = (first.to, first.limit, first.performed.node);
        let mut effects = Vec::new();
        let waiting = waiting.iter().filter_map(|index| self.needs.get(*index));
        for need in waiting {
            let known = self.unifier.effects(need.performed.row).known;
            let is_caught = |effect: &TyId| need.performed.caught.contains(effect);
            effects.extend(known.into_iter().filter(|effect| !is_caught(effect)));
        }
        // Each effect once, so that the same failure at two places is one.
        let mut distinct: Vec<TyId> = Vec::new();
        for effect in effects {
            let is_failure = self.error_of(effect).is_some();
            let is_same = |other: &TyId| self.unifier.compare(effect, *other) == Comparison::Equal;
            if is_failure && !distinct.iter().any(is_same) {
                distinct.push(effect);
            }
        }
        let row = self.unifier.types.add(Ty::Row(Row::sorted(distinct)));
        let need = Need {
            performed: Performed {
                row,
                caught: Vec::new(),
                name: callable.name,
                operation: None,
                node,
                call: None,
            },
            to,
            limit,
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

    /// `f(x)?`, or `?` after another `Result`.
    // [EFF-18]
    pub(crate) fn question(&mut self, id: ExprId, value: ExprId, want: Option<Want>) -> TyId {
        let node = self.node(id);
        let ty = if self.is_call(value) {
            self.found.marked.insert(value);
            let ty = self.infer(value, self.node(value), want);
            self.record_expr(value, ty);
            if self.found.passing.contains(&value) {
                return ty;
            }
            ty
        } else {
            self.expr(value, None)
        };
        self.find_out(ty, node);
        let Some((ok, error)) = self.parts_of_result(ty) else {
            if self.is_question_of_loop(id, ty) {
                return ty;
            }
            return self.question_after(value, ty, node);
        };
        let is_needed = want.is_some_and(|want| {
            self.is_result(want.ty) && self.unifier.compare(ty, want.ty) == Comparison::Equal
        });
        if is_needed && self.is_call(value) && !self.is_result(ok) {
            return self.report_question_too_much(value);
        }
        let Some(fail) = self.context.fail() else {
            return self.fail_broken(node, "the prelude has no failures");
        };
        let effect = self.failure(fail, error);
        let row = self.unifier.types.add(Ty::Row(Row::sorted(vec![effect])));
        self.perform(id, row, None);
        ok
    }

    /// The type of the value and that of the error in the `Result` that is needed, if it is one.
    pub(crate) fn result_parts(&self, want: Want) -> Option<(Want, TyId)> {
        let (ok, error) = self.parts_of_result(want.ty)?;
        Some((Want { ty: ok, ..want }, error))
    }

    /// The types in a `Result`, if a type is one.
    pub(crate) fn parts_of_result(&self, ty: TyId) -> Option<(TyId, TyId)> {
        if let Ty::Named(item, parts) = self.unifier.get(ty)
            && Some(*item) == self.context.result()
            && let &[ok, error] = &parts[..]
        {
            return Some((ok, error));
        }
        None
    }

    pub(crate) fn is_result(&self, ty: TyId) -> bool {
        self.parts_of_result(ty).is_some()
    }

    pub(crate) fn is_undecided(&self, ty: TyId) -> bool {
        self.unifier.kind(ty) == Some(VariableKind::Any)
    }

    /// Whether an expression calls something, so that a `?` after it is about that call.
    pub(crate) fn is_call(&self, id: ExprId) -> bool {
        matches!(
            self.body.expressions[id].content,
            Expr::Call { .. } | Expr::MethodCall { .. } | Expr::Template { .. }
        )
    }
}
