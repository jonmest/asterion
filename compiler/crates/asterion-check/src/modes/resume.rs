//! `handle` and `resume`: what a clause may do with what it gets (MODE-04).

use asterion_resolve::{Clause, Expr, ExprId};
use asterion_span::NodeId;

use crate::modes::values;
use crate::modes::values::{Limit, Problem, Use, Values};

/// A clause of `handle` that is being read.
pub(super) struct Resumable {
    /// What its `local` parameters may not outlive.
    scope: usize,
    /// Whether `resume` can have been called by now. The code that passed the arguments has then
    /// gone on, so the `local` ones are used no more.
    is_resumed: bool,
    /// The limit of what `resume` gives: the value of the whole `handle`.
    result: Option<Limit>,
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
        let with_clauses = self.clauses(clauses, limit);
        let scope = |limit: Option<Limit>| limit.map(|limit| limit.scope);
        if scope(with_clauses) == scope(limit) {
            return with_clauses;
        }
        self.problems.truncate(problems);
        self.clauses(clauses, with_clauses)
    }

    fn clauses(&mut self, clauses: &[Clause], result: Option<Limit>) -> Option<Limit> {
        let mut limit = result;
        for clause in clauses {
            let answer = self.scoped(|values| {
                values.resumable.push(Resumable {
                    scope: values.scope(),
                    is_resumed: false,
                    result,
                });
                for parameter in &clause.parameters {
                    values.parameter(*parameter);
                }
                let answer = values.value(clause.value);
                values.resumable.pop();
                answer
            });
            limit = values::shorter(limit, answer);
        }
        limit
    }

    /// A call of `resume`. Its result is as `local` as the value of the `handle`.
    pub(super) fn resume(&mut self, node: NodeId) -> Option<Limit> {
        let clause = self.resumable.last_mut()?;
        clause.is_resumed = true;
        clause.result.map(|limit| Limit { node, ..limit })
    }

    /// Reports the use of a value that a clause got, if `resume` can have been called before.
    pub(super) fn check_resumed(&mut self, limit: Limit) {
        let mut clauses = self.resumable.iter();
        if clauses.any(|clause| clause.is_resumed && clause.scope == limit.scope) {
            let how = Use::AfterResume;
            self.problems.push(Problem { limit, how });
        }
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
