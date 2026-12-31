//! `?` after a call that can fail in several ways, where a `let` asks for the `Result` with one of the
//! failures: `let placed: Result[i64, OrderError] = place(order)?` passes all others on (EFF-50).

use asterion_diag::Report;
use asterion_resolve::{Expr, ExprId, Primitive, Statement};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::{Call, Callable};
use crate::code::effects::missing::LOOK_AT_RESULT;
use crate::code::effects::scopes::Performed;
use crate::found::Several;
use crate::types::mismatch::Want;
use crate::types::ty::TyId;
use crate::types::unify::Comparison;

/// One of the failures of a call, which its `Result` keeps.
#[derive(Debug, Clone, Copy)]
pub(super) struct Kept {
    pub(super) effect: TyId,
    pub(super) ok: TyId,
}

impl Checker<'_, '_> {
    /// What the function of a call with a `?` should give, if a `Result` is needed there and is not
    /// what the function itself gives. `None` if that is only clear after its arguments.
    // [EFF-50]
    pub(super) fn given_for_question(
        &mut self,
        call: &Call<'_>,
        callable: &Callable,
        want: Want,
    ) -> Option<Want> {
        let Some((ok, error)) = self.result_parts(want) else {
            return Some(want);
        };
        // The arguments still decide which failure is which type parameter.
        let mut failures = self.unifier.effects(callable.row).known;
        failures.retain(|effect| self.error_of(*effect).is_some());
        let is_kept = failures.len() > 1 && self.one_with(error, &failures).is_some();
        if is_kept && !self.gives_itself(callable.result, want) {
            return Some(ok);
        }
        if self.is_result(callable.result) {
            return Some(want);
        }
        let is_open = self.unifier.effects(callable.row).rest.is_some();
        let gives_result = call.arguments.iter().any(|argument| {
            let content = &self.body.expressions[argument.value].content;
            matches!(content, Expr::Closure(closure) if self.ends_in_result(closure.value))
        });
        Some(want).filter(|_| !is_open || gives_result)
    }

    /// Whether this call, with its `?` or without, is the value of a `let` with a written type: only there, the
    /// line says which failure stays.
    // [EFF-50]
    pub(crate) fn has_written_type(&self, call: ExprId) -> bool {
        let is_it = |statement: &Statement| {
            let Statement::Let {
                annotation: Some(_),
                value,
                ..
            } = *statement
            else {
                return false;
            };
            value == call || self.body.expressions[value].content == Expr::Question(call)
        };
        let mut expressions = self.body.expressions.iter();
        expressions.any(|(_, expression)| {
            if let Expr::Block { statements, .. } = &expression.content {
                statements.iter().any(is_it)
            } else {
                false
            }
        })
    }

    /// Whether a function gives the `Result` itself that is needed.
    fn gives_itself(&mut self, given: TyId, want: Want) -> bool {
        self.is_result(given) && self.unifier.compare(given, want.ty) != Comparison::Different
    }

    /// Whether code ends in `Ok(...)` or `Err(...)`, so that it is clear that it gives a `Result`.
    fn ends_in_result(&self, code: ExprId) -> bool {
        let mut open = vec![code];
        while let Some(id) = open.pop() {
            let content = &self.body.expressions[id].content;
            if self.is_constructor(id) {
                return ["Ok", "Err"].contains(&self.called_text(id).as_str());
            }
            if let Expr::Block { value, .. } = content {
                open.extend(value);
            } else if let Expr::If {
                then, otherwise, ..
            }
            | Expr::IfLet {
                then, otherwise, ..
            } = content
            {
                open.extend([*then].into_iter().chain(*otherwise));
            } else if let Expr::Match { arms, .. } = content {
                open.extend(arms.iter().map(|arm| arm.value));
            }
        }
        false
    }

    /// Puts the failure first that a message should name as the one to look at: the one of the `Result`
    /// that is needed, or else one that the code around cannot pass on.
    pub(super) fn sort_for_messages(&mut self, call: &Call<'_>, failures: &mut [TyId]) {
        if failures.len() < 2 {
            return;
        }
        let wanted = self.wanted_of(call, failures);
        let passed_on = self
            .context
            .fail()
            .and_then(|fail| self.versions_here(fail));
        let passed_on = passed_on.unwrap_or_default();
        failures.sort_by_cached_key(|effect| {
            let is_same = |other: &TyId| self.unifier.compare(*effect, *other) == Comparison::Equal;
            (Some(*effect) != wanted, passed_on.iter().any(is_same))
        });
    }

    /// The failure whose `Result` is needed in the place of a call.
    pub(crate) fn wanted_of(&mut self, call: &Call<'_>, failures: &[TyId]) -> Option<TyId> {
        let (_, error) = self.result_parts(call.want?)?;
        self.one_with(error, failures)
    }

    /// The failure with this error, if there is one.
    fn one_with(&mut self, error: TyId, failures: &[TyId]) -> Option<TyId> {
        failures.iter().copied().find(|effect| {
            let found = self.error_of(*effect);
            found.is_some_and(|found| self.unifier.compare(found, error) == Comparison::Equal)
        })
    }

    /// The failure that the `Result` of a call with a `?` keeps, because that `Result` is needed.
    /// `None` if the value is needed.
    // [EFF-50]
    pub(super) fn kept_of_several(
        &mut self,
        call: &Call<'_>,
        given: TyId,
        failures: &[TyId],
    ) -> Result<Option<Kept>, TyId> {
        let wanted = call
            .want
            .and_then(|want| Some((want, self.result_parts(want)?)));
        let Some((want, (ok, error))) = wanted else {
            return Ok(None);
        };
        let is_known = !self.is_undecided(given) && !self.unifier.is(given, Primitive::Never);
        if !is_known
            || self.gives_itself(given, want)
            || self.unifier.compare(given, ok.ty) == Comparison::Different
        {
            return Ok(None);
        }
        let is_several = failures.len() > 1;
        if let Some(effect) = self.one_with(error, failures).filter(|_| is_several) {
            if self.has_written_type(call.id) {
                return Ok(Some(Kept { effect, ok: given }));
            }
            return Err(self.report_kept_without_name(call.id, given, effect));
        }
        match failures {
            _ if self.is_result(given) => Ok(None),
            [first, second, ..] => {
                Err(self.report_other_error(call.id, given, error, [*first, *second]))
            }
            _ => Err(self.report_question_too_much(call.id)),
        }
    }

    /// Reports `answered(sign_up(name)?)`, where the `Result` with one of the failures is needed, and the line
    /// does not say so.
    // [EFF-50]
    fn report_kept_without_name(&mut self, id: ExprId, given: TyId, effect: TyId) -> TyId {
        let called = self.called_text(id);
        let error = self.error_of(effect).unwrap_or(effect);
        let one = self.writer().text(error);
        let message = format!(
            "the code around this takes a `Result` with the error `{one}`, but `?` passes on every \
             failure of `{called}`"
        );
        let report = Report::new(SpecRule::EFF_50, self.place(self.node(id)), message);
        let kept = self.kept_text(id, given, &one);
        let error = self.report(report.note(format!(
            "to keep that error, write this on a line before: `{kept}`"
        )));
        self.poison(error)
    }

    /// Reports that no failure of a call has the error of the `Result` that is needed.
    fn report_other_error(
        &mut self,
        id: ExprId,
        given: TyId,
        error: TyId,
        failures: [TyId; 2],
    ) -> TyId {
        let called = self.called_text(id);
        let [first, second] = failures.map(|effect| self.error_of(effect).unwrap_or(effect));
        let (one, other) = self.writer().both(first, second);
        let fails = format!("`{called}` can fail with `{one}` and with `{other}`");
        let message = if self.is_undecided(error) {
            format!("{fails}, and the code does not say which one is in this `Result`")
        } else {
            let error = self.writer().text(error);
            format!("{fails}, but the code around this takes a `Result` with the error `{error}`")
        };
        let report = Report::new(SpecRule::EFF_50, self.place(self.node(id)), message);
        let report = report.note(self.advice_for_one(id, given, &one));
        let error = self.report(report);
        self.poison(error)
    }

    /// Reports `place(order)?.map_err(refused)`, where the `?` passed all failures on.
    // [EFF-50]
    pub(crate) fn report_question_of_several(&mut self, id: ExprId, several: Several) -> TyId {
        let called = self.called_text(id);
        let message = format!(
            "the code around this takes a `Result`, but `?` passes on every failure of `{called}`"
        );
        let first = self.error_of(several.first).unwrap_or(several.first);
        let one = self.writer().text(first);
        let report = Report::new(SpecRule::EFF_50, self.place(self.node(id)), message);
        let report = report.note(self.advice_for_one(id, several.given, &one));
        let error = self.report(report);
        self.poison(error)
    }

    /// What to do about a failure that must not go on.
    pub(crate) fn how_to_look(&self, source: &Performed, effect: TyId) -> String {
        let several = source.call.and_then(|call| {
            let several = self.found.several.get(&call)?;
            Some((call, several.given, self.error_of(effect)?))
        });
        match several {
            // One of them is looked at already, and the `?` passes this one on.
            Some((call, ..)) if self.found.kept.contains(&call) => {
                "catch it with `attempt { ... }` around this code".to_owned()
            }
            Some((call, given, error)) => {
                let kept = self.kept_text(call, given, &self.writer().text(error));
                format!("keep it as a value: `{kept}`")
            }
            None => LOOK_AT_RESULT.to_owned(),
        }
    }

    /// How to look at the failure with the error `one` of a call that can fail in several ways.
    pub(crate) fn advice_for_one(&self, id: ExprId, given: TyId, one: &str) -> String {
        let kept = self.kept_text(id, given, one);
        format!(
            "to look at one of them, say which: `{kept}` keeps it, and `?` passes the others on"
        )
    }

    /// `let found: Result[i64, OrderError] = place(...)?`
    fn kept_text(&self, id: ExprId, given: TyId, error: &str) -> String {
        let call = self.call_text(id);
        let given = if self.is_undecided(given) {
            "_".to_owned()
        } else {
            self.writer().text(given)
        };
        format!("let found: Result[{given}, {error}] = {call}?")
    }
}
