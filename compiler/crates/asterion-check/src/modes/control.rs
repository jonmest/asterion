//! Code that chooses, repeats, calls, and assigns.

use asterion_resolve::{Argument, Expr, ExprId, Located};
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
            let before = self.resumed();
            let mut after = before.clone();
            for arm in arms {
                self.set_resumed(&before);
                self.bind(arm.pattern, matched);
                if let Some(guard) = arm.guard {
                    self.value(guard);
                }
                limit = values::shorter(limit, self.value(arm.value));
                after = self.or_resumed(after);
            }
            self.set_resumed(&after);
            return limit;
        }
        self.handle(id)
    }

    fn either(&mut self, then: ExprId, otherwise: Option<ExprId>) -> Option<Limit> {
        // Only one of the two runs, so `resume` in one says nothing about the other.
        let before = self.resumed();
        let then = self.value(then);
        let after = self.resumed();
        self.set_resumed(&before);
        let otherwise = otherwise.and_then(|otherwise| self.value(otherwise));
        let after = self.or_resumed(after);
        self.set_resumed(&after);
        values::shorter(then, otherwise)
    }

    /// A loop. It never calls `resume` (EFF-14), so a round does not come after one.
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

    /// A call. Its result is an ordinary value (MODE-06), except for that of `resume`.
    pub(super) fn call(&mut self, id: ExprId) -> Option<Limit> {
        let Located { content, node } = &self.body.expressions[id];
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
            let called = self.value(*function);
            self.arguments(called, arguments, how);
            if self.body.expressions[*function].content == Expr::Resume {
                return self.resume(*node);
            }
        }
        if let Expr::MethodCall {
            receiver,
            arguments,
            ..
        } = content
        {
            let receiver = self.argument(*receiver, None);
            self.arguments(receiver, arguments, None);
        }
        if let Expr::Template {
            function,
            arguments,
        } = content
        {
            let called = self.value(*function);
            self.arguments(called, arguments, None);
        }
        None
    }

    /// The arguments of a call, which runs after all of them are known. So what was read first,
    /// starting with `first`, is used after a `resume` in a later argument.
    fn arguments(&mut self, first: Option<Limit>, arguments: &[Argument], how: Option<Use>) {
        let mut read = vec![(first, self.resumed())];
        for argument in arguments {
            let before = self.resumed();
            read.push((self.argument(argument.value, how), before));
        }
        for (limit, before) in read {
            self.check_resumed_since(limit, &before);
        }
    }

    /// An argument may be `local` if its parameter is. `how` is given for what always keeps its
    /// arguments.
    fn argument(&mut self, value: ExprId, how: Option<Use>) -> Option<Limit> {
        let is_kept = how.is_some() || self.passed.kept.contains(&value);
        if is_kept {
            self.keep(value, how.unwrap_or(Use::Passed));
            return None;
        }
        self.value(value)
    }

    /// A variable keeps the limit of its first value, so it gets no value that ends earlier.
    pub(super) fn assign(&mut self, place: ExprId, value: ExprId, node: NodeId) -> Option<Limit> {
        let Expr::Local(local) = self.body.expressions[place].content else {
            // A part of a value is changed. The positions in the place are calculated first.
            self.value(place);
            self.keep(value, Use::Stored);
            return None;
        };
        let limit = self.value(value);
        // The value that the variable had is not used.
        let own = self.used(local, node);
        let limit = limit?;
        if own.is_none_or(|own| limit.scope > own.scope) {
            let how = match own {
                Some(_) => Use::Outlived(local),
                None => Use::Assigned(local),
            };
            self.problems.push(Problem { limit, how });
        } else {
            self.add_to_variable(local, limit);
        }
        None
    }
}
