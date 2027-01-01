//! The code of clauses: what its value is, and where its failures go (EFF-12 to EFF-14).

use std::mem;

use asterion_diag::{Edge, Edit, Hint, Report};
use asterion_resolve::{Clause, ClauseForm, ExprId, Primitive};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::questions::WayOut;
use crate::code::effects::operations::Handled;
use crate::code::effects::scopes::{Performed, Scope};
use crate::found::TypesAt;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::TyId;
use crate::types::unify::Comparison;

/// A clause whose failures go to whoever called its operation.
#[derive(Debug, Clone)]
pub(crate) struct Answering {
    /// The operation as it is written, such as `Store.save`.
    operation: String,
    form: ClauseForm,
    /// The effect with which the operation can fail, and what it fails with.
    own: Option<(TyId, TyId)>,
    /// What its code does.
    performed: Vec<Performed>,
}

/// How code fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// `Fail.raise(error)`
    Raise,
    /// `?`
    Question,
}

/// What a `stop` in a clause gives.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stop {
    /// The type of the `handle`.
    pub(crate) want: Want,
    /// How many scopes there are around the `handle`.
    pub(crate) scopes: usize,
}

/// What the clause of an operation has to give.
pub(crate) struct Answered {
    /// The type of the result of the operation.
    pub(crate) result: TyId,
    /// The effects of the operation, which are a `Fail` or none.
    pub(crate) row: TyId,
}

impl Checker<'_, '_> {
    /// Checks the code of a clause of an operation that returns. `want` is the type of the `handle`.
    pub(crate) fn clause_code(
        &mut self,
        handled: Handled,
        clause: &Clause,
        answered: &Answered,
        want: Want,
    ) {
        let known = self.unifier.effects(answered.row).known;
        let own = known
            .iter()
            .find_map(|effect| Some((*effect, self.error_of(*effect)?)));
        let failure = own.filter(|_| clause.form == ClauseForm::Answers);
        let version = failure.and_then(|(effect, _)| {
            Some(Handled {
                effect: self.context.fail()?,
                version: Some(effect),
            })
        });
        self.scopes.push(Scope::Handler {
            performed: Vec::new(),
            handled: version.into_iter().collect(),
            is_deferred: false,
            is_clause: true,
        });
        match clause.form {
            ClauseForm::GoesOn => {
                self.expr(clause.value, Some(want));
            }
            ClauseForm::Answers => {
                let answer = Want {
                    ty: answered.result,
                    because: Because::Answer(clause.operation),
                };
                self.results.push(answer);
                self.expr(clause.value, Some(answer));
                self.results.pop();
            }
        }
        let Some(Scope::Handler { performed, .. }) = self.scopes.pop() else {
            self.broken(clause.node, "a clause is lost");
            return;
        };
        if clause.form == ClauseForm::Answers {
            let types = [answered.result, want.ty].into_iter();
            self.found.handled.push(TypesAt {
                id: clause.value,
                types: types.chain(failure.map(|(effect, _)| effect)).collect(),
            });
        }
        let effect = self.text(handled.effect.name);
        let mut answering = Answering {
            operation: format!("{effect}.{}", self.text(clause.operation)),
            form: clause.form,
            own: failure,
            performed,
        };
        self.keep_failures(&mut answering);
        for performed in answering.performed.clone() {
            self.pass_on(performed);
        }
        self.found.answering.push(answering);
    }

    /// Takes the failures of a clause out of its effects: those go to whoever called the operation. Any
    /// other failure is reported.
    fn keep_failures(&mut self, answering: &mut Answering) {
        let mut performed = mem::take(&mut answering.performed);
        for performed in &mut performed {
            for effect in self.unifier.effects(performed.row).known {
                let Some(error) = self.error_of(effect) else {
                    continue;
                };
                let is_caught =
                    |caught: &TyId| self.unifier.compare(*caught, effect) == Comparison::Equal;
                if performed.caught.iter().any(is_caught) {
                    continue;
                }
                let is_own = answering
                    .own
                    .is_some_and(|(_, own)| self.unifier.unify(own, error).is_ok());
                if !is_own && !self.never_happens(effect) {
                    self.report_failure_of_clause(answering, performed, effect, error);
                }
                performed.caught.push(effect);
            }
        }
        answering.performed = performed;
    }

    /// Looks again at the failures of clauses when all types are known.
    pub(crate) fn check_failures_of_clauses(&mut self) {
        if self.error.is_some() {
            return;
        }
        for mut answering in mem::take(&mut self.found.answering) {
            self.keep_failures(&mut answering);
        }
    }

    /// Reports a failure that whoever called the operation cannot get.
    fn report_failure_of_clause(
        &mut self,
        answering: &Answering,
        performed: &Performed,
        effect: TyId,
        error: TyId,
    ) {
        let source = self.source(performed, effect);
        let operation = &answering.operation;
        let way = if source.name.is_none() && source.call.is_some() {
            Way::Raise
        } else {
            Way::Question
        };
        let is_raise = way == Way::Raise;
        let what = if is_raise { "`Fail.raise`" } else { "`?`" };
        let failure = self.writer().text(error);
        let (rule, message, advice) = match (answering.form, answering.own) {
            (ClauseForm::GoesOn, _) => {
                let first = if is_raise {
                    ""
                } else {
                    "look at the `Result` here, for example with `match`, and "
                };
                (
                    SpecRule::EFF_14,
                    format!("{what} cannot be used in a clause with a `resume`"),
                    format!("{first}{}", self.advice_to_stop(error, way)),
                )
            }
            (ClauseForm::Answers, Some((_, own))) => {
                let (own, failure) = self.writer().both(own, error);
                let first = if is_raise {
                    format!("fail with a `{own}`")
                } else {
                    format!("turn it into a `{own}` with `map_err`")
                };
                let message = format!(
                    "`{operation}` can only fail with `{own}`, so {what} cannot pass on a `{failure}`"
                );
                let advice = format!("{first}, or {}", self.advice_to_stop(error, way));
                (SpecRule::EFF_12, message, advice)
            }
            (ClauseForm::Answers, None) => {
                let stop = self.advice_to_stop(error, way);
                let advice = if is_raise {
                    stop
                } else {
                    format!("look at the `Result` here, for example with `match`, or {stop}")
                };
                let message =
                    format!("`{operation}` cannot fail, so {what} cannot pass on the `{failure}`");
                (SpecRule::EFF_12, message, advice)
            }
        };
        let report = Report::new(rule, self.place(source.node), message);
        let report = self.passed_on(report.note(advice), &source, performed.node);
        self.report(report);
    }

    /// How to end the `handle`: with the failure, if the code around it can fail with that.
    fn advice_to_stop(&mut self, error: TyId, way: Way) -> String {
        let goes_on = !self.scopes.is_empty() && matches!(self.way_out(error), WayOut::Open);
        match (goes_on, way) {
            (true, Way::Raise) => "end the `handle` with it: `stop Fail.raise(...)`".to_owned(),
            (true, Way::Question) => {
                "end the `handle` with it: `Err(error) => stop Fail.raise(error)`".to_owned()
            }
            (false, _) => "write `stop ...` to end the `handle`".to_owned(),
        }
    }

    /// Checks the code of a clause of an operation that never returns, which cannot answer. Its failures go
    /// to the code around the `handle`, because nobody else can get them.
    // [EFF-13]
    pub(crate) fn clause_without_answer(&mut self, effect: ItemId, clause: &Clause, want: Want) {
        let never = Want {
            ty: self.unifier.types.primitive(Primitive::Never),
            because: Because::Answer(clause.operation),
        };
        self.results.push(never);
        self.expr(clause.value, Some(want));
        self.results.pop();
        self.found.handled.push(TypesAt {
            id: clause.value,
            types: Box::new([never.ty, want.ty]),
        });
        if self.error.is_some() || self.never_ends(clause.value) {
            return;
        }
        let last = self.last(clause.value);
        let (effect, operation) = (self.text(effect.name), self.text(clause.operation));
        let message = format!("`{effect}.{operation}` never returns, so it cannot be answered");
        let node = self.node(last);
        let report = Report::new(SpecRule::EFF_13, self.place(node), message);
        self.report(report.hint(Hint {
            message: "write `stop` before it to end the `handle` with this value".to_owned(),
            edits: vec![Edit::Insert {
                location: self.place(node),
                side: Edge::Before,
                text: "stop ".to_owned(),
            }],
        }));
    }

    /// `stop value`. The value is that of the `handle`, so what it does and how it fails counts there.
    // [EFF-13]
    pub(crate) fn stop(&mut self, value: Option<ExprId>, node: NodeId) {
        let Some(Stop { want, scopes }) = self.stops.last().copied() else {
            self.broken(node, "`stop` is outside of a clause");
            return;
        };
        if let Some(value) = value {
            let inside = self.scopes.split_off(scopes.min(self.scopes.len()));
            self.expr(value, Some(want));
            self.scopes.extend(inside);
        } else {
            let unit = self.unifier.types.primitive(Primitive::Unit);
            self.expect(unit, want, node);
        }
    }
}
