//! Code that chooses, repeats, calls, and assigns.

use asterion_resolve::{Argument, Expr, ExprId, LocalId, Located, Pattern, PatternId};
use asterion_span::NodeId;

use crate::modes::values;
use crate::modes::values::{Elements, Limit, Problem, Reason, Use, Values};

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
            let mut matched = self.matched(*value);
            let mut limit = None;
            let before = self.resumed();
            let mut after = before.clone();
            for arm in arms {
                self.set_resumed(&before);
                self.bind_matched(arm.pattern, &mut matched);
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
            ..
        } = *content
        {
            self.a_for(pattern, items, body);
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

    /// A `for` loop. A `local` collection of the library gives `local` elements (MODE-05).
    fn a_for(&mut self, pattern: PatternId, items: ExprId, body: ExprId) {
        let local = self.value(items);
        let elements = self.loops.get(&items).copied();
        if elements == Some(Elements::Local)
            && let Some(limit) = local
        {
            self.scoped(|values| {
                values.bind(pattern, None);
                values.localize_pattern(pattern, limit);
                values.value(body)
            });
            return;
        }
        if elements.is_none()
            && let Some(limit) = local
        {
            let how = Use::Ordinary;
            self.problems.push(Problem { limit, how });
        }
        self.bind(pattern, None);
        self.value(body);
    }

    /// Makes the variables of a loop pattern `local`, unless their type is copied (MODE-05).
    fn localize_pattern(&mut self, pattern: PatternId, source: Limit) {
        match &self.body.patterns[pattern].content {
            Pattern::Variable(variable, inner) => {
                if !self.copied.contains(variable) {
                    let limit = Limit {
                        scope: self.scope(),
                        reason: Reason::Element,
                        variable: *variable,
                        node: self.body.locals[*variable].node,
                        passed: source.passed,
                        shares: None,
                    };
                    self.set_local_limit(*variable, limit);
                }
                if let Some(inner) = inner {
                    self.localize_pattern(*inner, source);
                }
            }
            Pattern::Or(parts) | Pattern::Tuple(parts) => {
                for part in parts {
                    self.localize_pattern(*part, source);
                }
            }
            Pattern::Constructor { payload, .. } => {
                for part in payload.iter().flatten() {
                    self.localize_pattern(*part, source);
                }
            }
            Pattern::Record { fields, .. } => {
                for field in fields {
                    self.localize_pattern(field.pattern, source);
                }
            }
            Pattern::List { elements, rest } => {
                for part in elements.iter().chain(rest) {
                    self.localize_pattern(*part, source);
                }
            }
            Pattern::Text(text) => self.localize_pattern(text.steps, source),
            Pattern::Error(_) | Pattern::Wildcard | Pattern::Literal(..) => {}
        }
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
            let limit = self.argument(argument.value, how);
            read.push((limit, self.resumed()));
        }
        for (limit, before) in read {
            self.check_resumed_since(limit, &before);
        }
    }

    /// An argument may be `local` if its parameter is. `how` is given for what always keeps its
    /// arguments.
    fn argument(&mut self, value: ExprId, how: Option<Use>) -> Option<Limit> {
        if how.is_none() && self.passed.tasks.contains(&value) {
            self.keep(value, Use::Task);
            return None;
        }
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
            // A part of a value is changed. The positions in the place are calculated first, and
            // the other parts are read last. A `resume` in a position is reported when the place
            // is read, but only if the part before it is `local` itself, which a field is not.
            let mut before = self.resumed();
            let problems = self.problems.len();
            self.value(place);
            let reported = self.problems.get(problems..).unwrap_or_default();
            if reported
                .iter()
                .any(|problem| problem.how == Use::AfterResume)
            {
                before = self.resumed();
            }
            self.keep(value, Use::Stored);
            let whole = self
                .start_of(place)
                .and_then(|local| self.used(local, node));
            self.check_resumed_since(whole, &before);
            return None;
        };
        let limit = self.value(value);
        // The value that the variable had is not used.
        let own = self.used(local, node);
        let limit = limit?;
        // A value that ends at a `resume` does not go into a variable whose value does not: a
        // closure can share the variable.
        let variable = self.variables.get(&local);
        let declared = variable.map_or(0, |variable| variable.clauses);
        let fits = |own: Limit| {
            let inside = self.ends_inside(own, declared);
            limit.scope <= own.scope && own.passed.covers(limit.passed, inside)
        };
        if !own.is_some_and(fits) {
            let how = match own {
                Some(_) => Use::Outlived(local),
                None => Use::Assigned(local),
            };
            // If only the parameter of a clause is in the way, the message is about it.
            let is_long_enough = own.is_some_and(|own| limit.scope <= own.scope);
            let limit = if is_long_enough {
                limit.of_clause()
            } else {
                limit
            };
            self.problems.push(Problem { limit, how });
        } else if let Some(shared) = limit.shares {
            // The closure could be called through the variable that it shares.
            let limit = Limit {
                reason: Reason::Shares,
                variable: shared,
                ..limit
            };
            let how = Use::Circle(local);
            self.problems.push(Problem { limit, how });
        }
        None
    }

    /// The variable that a place such as `order.lines[0]` starts with.
    fn start_of(&self, place: ExprId) -> Option<LocalId> {
        let mut part = place;
        loop {
            let content = &self.body.expressions[part].content;
            if let Expr::Local(local) = *content {
                return Some(local);
            }
            let (Expr::Field { value, .. }
            | Expr::Element { value, .. }
            | Expr::Index { value, .. }) = *content
            else {
                return None;
            };
            part = value;
        }
    }
}
