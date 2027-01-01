//! `handle` and `resume`: what a clause may do with what it gets (MODE-04).

use asterion_resolve::{Clause, ClauseForm, Expr, ExprId, LocalId};
use asterion_span::NodeId;

use crate::modes::values;
use crate::modes::values::{Limit, Problem, Reason, Use, Values};

/// Parameters of the clauses of `handle` around the code: for each clause, one of its `local`
/// parameters, if a value needs it. Such a value ends when the clause calls `resume`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Clauses {
    /// One bit for each clause, counted from the outside.
    clauses: u64,
    /// One of the parameters, for a message.
    parameter: Option<LocalId>,
}

impl Clauses {
    /// The clauses whose number is too large for a bit share the last one, which is only stricter.
    fn bit(clause: usize) -> u64 {
        1 << clause.min(63)
    }

    /// The same for the parameter `variable`.
    pub(super) fn of(self, variable: LocalId) -> Self {
        let parameter = Some(variable).filter(|_| self.clauses != 0);
        Self { parameter, ..self }
    }

    /// Whether a variable whose value needs these can hold a value that needs `other`. The
    /// value of the variable ends inside of `inside` clauses. Only the innermost of them can call
    /// `resume` before that, so the parameters of the others do not count.
    pub(super) fn covers(self, other: Self, inside: usize) -> bool {
        let innermost = inside.saturating_sub(1);
        let outer = Self::bit(innermost) - 1;
        other.clauses & !self.clauses & !outer == 0
    }

    pub(super) fn with(self, other: Self) -> Self {
        Self {
            clauses: self.clauses | other.clauses,
            parameter: self.parameter.or(other.parameter),
        }
    }
}

impl Limit {
    /// The same limit for a message about the parameter of a clause that the value needs, also if
    /// the value is a closure that is `local` for one more reason.
    pub(super) fn of_clause(self) -> Self {
        match self.passed.parameter {
            Some(parameter) if parameter != self.variable => Self {
                reason: Reason::Uses,
                variable: parameter,
                ..self
            },
            _ => self,
        }
    }
}

/// A clause of `handle` that is being read.
pub(super) struct Resumable {
    /// Whether `resume` can have been called by now. The code that passed the arguments has then
    /// gone on, so the `local` ones are used no more.
    is_resumed: bool,
    /// The limit of what `resume` gives: the value of the whole `handle`.
    result: Option<Limit>,
    /// The scope of the clause. A value with this limit, or a later one, ends inside of it.
    scope: usize,
    /// The limit of what the clause gives with `stop`.
    stopped: Option<Limit>,
}

impl Values<'_> {
    pub(super) fn handle(&mut self, id: ExprId) -> Option<Limit> {
        let Expr::Handle {
            value,
            clauses,
            on_return,
        } = &self.body.expressions[id].content
        else {
            return None;
        };
        let mut limit = self.value(*value);
        if let Some(clause) = on_return {
            self.bind(clause.pattern, limit);
            limit = self.value(clause.value);
        }
        // `resume` gives the value of the whole `handle`, which another clause can decide. So if
        // the clauses make the limit shorter, they are read again with that limit.
        let problems = self.problems.len();
        let end = |limit: Option<Limit>| limit.map(|limit| (limit.scope, limit.passed.clauses));
        loop {
            let with_clauses = self.clauses(clauses, limit);
            if end(with_clauses) == end(limit) {
                return with_clauses;
            }
            // It only gets shorter, so this ends.
            self.problems.truncate(problems);
            limit = with_clauses;
        }
    }

    fn clauses(&mut self, clauses: &[Clause], result: Option<Limit>) -> Option<Limit> {
        let mut limit = result;
        for clause in clauses {
            let answer = self.scoped(|values| {
                values.resumable.push(Resumable {
                    is_resumed: false,
                    result,
                    scope: values.scope(),
                    stopped: None,
                });
                let ends = values.this_clause();
                for parameter in &clause.parameters {
                    values.parameter_of(*parameter, ends);
                }
                let given = match clause.form {
                    ClauseForm::Answers => {
                        values.keep(clause.value, Use::Answered);
                        None
                    }
                    ClauseForm::GoesOn => values.value(clause.value),
                };
                let stopped = values.resumable.pop().and_then(|clause| clause.stopped);
                values::shorter(given, stopped)
            });
            limit = values::shorter(limit, answer);
        }
        limit
    }

    /// `stop value`, which leaves the clause with the value.
    pub(super) fn stop(&mut self, value: Option<ExprId>) -> Option<Limit> {
        let limit = self.value(value?)?;
        let clause = self.resumable.last_mut()?;
        if limit.scope >= clause.scope {
            let how = Use::Leaves;
            self.problems.push(Problem { limit, how });
        } else {
            clause.stopped = values::shorter(clause.stopped, Some(limit));
        }
        None
    }

    /// A call of `resume`. Its result is as `local` as the value of the `handle`.
    pub(super) fn resume(&mut self, node: NodeId) -> Option<Limit> {
        let clause = self.resumable.last_mut()?;
        clause.is_resumed = true;
        clause.result.map(|limit| Limit { node, ..limit })
    }

    /// How many clauses a value with the limit `own` ends inside of, if it is in a variable that
    /// was declared inside of `declared` clauses. If the value can leave the innermost of them, as
    /// the value of its `handle`, it can be used after a `resume` of a clause further out.
    pub(super) fn ends_inside(&self, own: Limit, declared: usize) -> usize {
        let innermost = declared.checked_sub(1);
        let clause = innermost.and_then(|innermost| self.resumable.get(innermost));
        let stays = clause.is_some_and(|clause| own.scope >= clause.scope);
        if stays { declared } else { 0 }
    }

    /// What a `local` parameter of the clause that is being read needs.
    fn this_clause(&self) -> Clauses {
        let Some(clause) = self.resumable.len().checked_sub(1) else {
            return Clauses::default();
        };
        Clauses {
            clauses: Clauses::bit(clause),
            parameter: None,
        }
    }

    /// Reports the use of a value that a clause got, if `resume` can have been called before.
    pub(super) fn check_resumed(&mut self, limit: Limit) {
        self.check_resumed_since(Some(limit), &[]);
    }

    /// The same for a value that was read when the clauses were as far as `before` says, and is
    /// used only now. What was a problem then was reported then.
    pub(super) fn check_resumed_since(&mut self, limit: Option<Limit>, before: &[bool]) {
        let Some(limit) = limit else {
            return;
        };
        let mut clauses = self.resumable.iter().enumerate();
        let is_late = clauses.any(|(position, clause)| {
            let was_resumed = before.get(position).is_some_and(|before| *before);
            let is_needed = limit.passed.clauses & Clauses::bit(position) != 0;
            clause.is_resumed && is_needed && !was_resumed
        });
        if !is_late {
            return;
        }
        let limit = limit.of_clause();
        let how = Use::AfterResume;
        self.problems.push(Problem { limit, how });
    }

    /// For each clause around the code, whether `resume` can have been called.
    pub(super) fn resumed(&self) -> Vec<bool> {
        let clauses = self.resumable.iter();
        clauses.map(|clause| clause.is_resumed).collect()
    }

    pub(super) fn set_resumed(&mut self, resumed: &[bool]) {
        for (clause, is_resumed) in self.resumable.iter_mut().zip(resumed) {
            clause.is_resumed = *is_resumed;
        }
    }

    /// What holds after one of two pieces of code: the state now, or `other`.
    pub(super) fn or_resumed(&self, other: Vec<bool>) -> Vec<bool> {
        let now = self.resumed();
        let both = now.into_iter().zip(other);
        both.map(|(now, other)| now || other).collect()
    }
}
