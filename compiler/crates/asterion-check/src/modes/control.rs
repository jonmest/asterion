//! Code that chooses, repeats, calls, and assigns.

use asterion_resolve::{Argument, Expr, ExprId};
use asterion_span::NodeId;

use crate::modes::values;
use crate::modes::values::{Limit, Problem, Use, Values};

impl Values<'_> {
    /// `if`, `match`, and `handle`: the value is that of one of several expressions.
    pub(super) fn branches(&mut self, id: ExprId) -> Option<Limit> {
        let content = &self.body.expressions[id].content;
        if let Expr::If {
            condition,
            then,
            otherwise,
        } = content
        {
            self.value(*condition);
            return self.either(*then, *otherwise);
        }
        if let Expr::IfLet {
            pattern,
            value,
            then,
            otherwise,
        } = content
        {
            let matched = self.value(*value);
            self.bind(*pattern, matched);
            return self.either(*then, *otherwise);
        }
        if let Expr::Match { value, arms } = content {
            let matched = self.value(*value);
            let mut limit = None;
            for arm in arms {
                self.bind(arm.pattern, matched);
                if let Some(guard) = arm.guard {
                    self.value(guard);
                }
                limit = values::shorter(limit, self.value(arm.value));
            }
            return limit;
        }
        self.handle(id)
    }

    fn either(&mut self, then: ExprId, otherwise: Option<ExprId>) -> Option<Limit> {
        let then = self.value(then);
        let otherwise = otherwise.and_then(|otherwise| self.value(otherwise));
        values::shorter(then, otherwise)
    }

    fn handle(&mut self, id: ExprId) -> Option<Limit> {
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
        for clause in clauses {
            let answer = self.scoped(|values| {
                for parameter in &clause.parameters {
                    values.parameter(*parameter);
                }
                values.value(clause.value)
            });
            limit = values::shorter(limit, answer);
        }
        limit
    }

    pub(super) fn repeated(&mut self, id: ExprId) -> Option<Limit> {
        let content = &self.body.expressions[id].content;
        if let Expr::For {
            pattern,
            items,
            body,
        } = *content
        {
            // `Iter.start` takes an ordinary value.
            self.keep(items, Use::Ordinary);
            self.bind(pattern, None);
            self.value(body);
        }
        if let Expr::While { condition, body } = *content {
            self.value(condition);
            self.value(body);
        }
        if let Expr::WhileLet {
            pattern,
            value,
            body,
        } = *content
        {
            let matched = self.value(value);
            self.bind(pattern, matched);
            self.value(body);
        }
        None
    }

    /// A call. Its result is an ordinary value (MODE-06).
    pub(super) fn call(&mut self, id: ExprId) -> Option<Limit> {
        let content = &self.body.expressions[id].content;
        if let Expr::Call {
            function,
            arguments,
        } = content
        {
            let called = &self.body.expressions[*function].content;
            let how = if *called == Expr::Resume {
                Some(Use::Resumed)
            } else if let Expr::Constructor(_) = called {
                Some(Use::Stored)
            } else {
                None
            };
            self.value(*function);
            self.arguments(arguments, how);
        }
        if let Expr::MethodCall {
            receiver,
            arguments,
            ..
        } = content
        {
            self.argument(*receiver, None);
            self.arguments(arguments, None);
        }
        if let Expr::Template {
            function,
            arguments,
        } = content
        {
            self.value(*function);
            self.arguments(arguments, None);
        }
        None
    }

    fn arguments(&mut self, arguments: &[Argument], how: Option<Use>) {
        for argument in arguments {
            self.argument(argument.value, how);
        }
    }

    /// An argument may be `local` if its parameter is. `how` is given for what always keeps its
    /// arguments.
    fn argument(&mut self, value: ExprId, how: Option<Use>) {
        let is_kept = how.is_some() || self.passed.kept.contains(&value);
        if is_kept {
            self.keep(value, how.unwrap_or(Use::Passed));
        } else {
            self.value(value);
        }
    }

    /// A variable keeps the limit of its first value, so it gets no value that ends earlier.
    pub(super) fn assign(&mut self, place: ExprId, value: ExprId, node: NodeId) -> Option<Limit> {
        let limit = self.value(value);
        let Expr::Local(local) = self.body.expressions[place].content else {
            // A part of a value is changed.
            self.value(place);
            self.problems.extend(limit.map(|limit| Problem {
                limit,
                how: Use::Stored,
            }));
            return None;
        };
        self.variable(local, node);
        let own = self
            .variables
            .get(&local)
            .and_then(|variable| variable.limit);
        if let Some(limit) = limit
            && own.is_none_or(|own| limit.scope > own.scope)
        {
            let how = Use::Assigned(local);
            self.problems.push(Problem { limit, how });
        }
        None
    }
}
