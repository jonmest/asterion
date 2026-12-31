//! Code that chooses what runs. Each way is walked with what is known on it, and where they meet, only
//! what all of them say is known (TYP-65).

use std::mem;

use asterion_resolve::{Arm, Clause, ClauseForm, Expr, ExprId, LocalId, ReturnClause, Statement};

use crate::warnings::outside::found::{Asked, Way};
use crate::warnings::outside::possible::{Condition, Facts, Seen};
use crate::warnings::outside::taint::{Doubt, Root, Step, Taint};
use crate::warnings::outside::walk::follow::{Change, Walk};

/// One of the ways that the code can take.
struct Branch {
    value: Taint,
    facts: Facts,
    /// The variables that it changed, with their values at its end.
    changed: Vec<(LocalId, Taint)>,
}

impl Walk<'_, '_> {
    /// Code that chooses what runs.
    pub(super) fn control(&mut self, id: ExprId) -> Taint {
        let content = &self.code.body.expressions[id].content;
        if let Expr::If {
            condition,
            then,
            otherwise,
        } = content
        {
            let condition = self.expr(*condition).known();
            return self.either(&condition, |walk| walk.expr(*then), *otherwise);
        }
        if let Expr::IfLet {
            pattern,
            value,
            then,
            otherwise,
        } = content
        {
            let value = self.expr(*value);
            let condition = self.compared(*pattern, &value);
            let then = |walk: &mut Self| {
                walk.bind(*pattern, &value);
                walk.expr(*then)
            };
            return self.either(&condition, then, *otherwise);
        }
        if let Expr::Match { value, arms } = content {
            return self.arms(*value, arms);
        }
        if let Expr::Handle {
            value,
            clauses,
            on_return,
        } = content
        {
            return self.handle(*value, clauses, on_return.as_ref());
        }
        if let Expr::Return(_) | Expr::Stop(_) = content {
            self.left(content);
            return Taint::default();
        }
        if let Expr::Break = content
            && let Some(before) = self.breaks.last_mut()
        {
            *before = mem::take(before).or(&self.facts);
        }
        if let Expr::Break | Expr::Continue = content {
            self.facts.end();
            return Taint::default();
        }
        self.repeated(content);
        Taint::default()
    }

    /// `return value` and `stop value`.
    fn left(&mut self, content: &Expr) {
        let (Expr::Return(value) | Expr::Stop(value)) = content else {
            return;
        };
        let value = value.map(|value| self.expr(value)).unwrap_or_default();
        if let Expr::Stop(_) = content {
            self.stopped = mem::take(&mut self.stopped).with(&value);
            self.facts.end();
        } else if let (true, Some(asked)) = (self.is_answering, self.clause) {
            self.meet_operation(asked, Way::Out, &value.whole());
            self.facts.end();
        } else {
            self.leave(value);
        }
    }

    /// Loops.
    fn repeated(&mut self, content: &Expr) {
        if let Expr::While { condition, body } = content {
            let condition = self.expr(*condition).known();
            self.rounds(&condition, |walk| walk.expr(*body));
        }
        if let Expr::WhileLet {
            pattern,
            value,
            body,
        } = content
        {
            let value = self.expr(*value);
            let condition = self.compared(*pattern, &value);
            self.rounds(&condition, |walk| {
                walk.bind(*pattern, &value);
                walk.expr(*body)
            });
        }
        if let Expr::For {
            pattern,
            items,
            body,
            ..
        } = content
        {
            let items = self.expr(*items);
            let item = self.origins.take(&items, Step::Item);
            self.rounds(&Condition::default(), |walk| {
                walk.bind(*pattern, &item);
                walk.expr(*body)
            });
        }
    }

    /// The first round of a loop, and what is known after it. A variable that a round changes is not
    /// followed after the loop.
    fn rounds(&mut self, condition: &Condition, body: impl FnOnce(&mut Self) -> Taint) {
        self.breaks.push(Facts::ended());
        let inside = self.facts.clone().and(&condition.yes);
        let round = self.branch(inside, body);
        let left = self.breaks.pop().unwrap_or_default();
        self.facts = mem::take(&mut self.facts).and(&condition.no).or(&left);
        for (local, _) in round.changed {
            self.change(local, Taint::default());
        }
    }

    pub(super) fn block(&mut self, statements: &[Statement], value: Option<ExprId>) -> Taint {
        for statement in statements {
            match statement {
                Statement::Let {
                    pattern,
                    value,
                    otherwise: Some(otherwise),
                    ..
                } => {
                    let value = self.expr(*value);
                    let condition = self.compared(*pattern, &value);
                    self.either(&condition, |_| Taint::default(), Some(*otherwise));
                    self.bind(*pattern, &value);
                }
                Statement::Let { pattern, value, .. } => {
                    let taint = self.expr(*value);
                    self.bind(*pattern, &taint);
                }
                Statement::Defer(value) => {
                    // It runs at the end, whatever happens until then.
                    let facts = self.facts.clone();
                    self.branch(facts, |walk| walk.expr(*value));
                }
                Statement::Expression(value) => {
                    self.expr(*value);
                }
            }
        }
        value.map(|value| self.expr(value)).unwrap_or_default()
    }

    /// Walks one of the ways that the code can take, and comes back.
    fn branch(&mut self, facts: Facts, walk: impl FnOnce(&mut Self) -> Taint) -> Branch {
        let before = mem::replace(&mut self.facts, facts);
        let mark = self.changes.len();
        let value = walk(self);
        let value = self.as_known_here(value);
        let mut changed: Vec<(LocalId, Taint)> = Vec::new();
        for Change { local, before } in self.changes.split_off(mark).into_iter().rev() {
            let now = self.locals.insert(local, before).unwrap_or_default();
            // The last change of a variable comes first here.
            if !changed.iter().any(|(other, _)| *other == local) {
                let now = self.as_known_here(now);
                changed.push((local, now));
            }
        }
        Branch {
            value,
            facts: mem::replace(&mut self.facts, before),
            changed,
        }
    }

    /// A value with all that is known about it at this place, for a place where less is known.
    fn as_known_here(&mut self, mut value: Taint) -> Taint {
        let numbers = mem::take(&mut value.numbers).into_iter();
        for number in numbers {
            let seen = Seen {
                facts: &self.facts,
                origins: &self.origins,
                unknown_from: Doubt::Numbers,
            };
            value.numbers.push(self.values.there(number, seen));
        }
        value
    }

    /// `then` if the condition holds, and `otherwise` if not.
    fn either(
        &mut self,
        condition: &Condition,
        then: impl FnOnce(&mut Self) -> Taint,
        otherwise: Option<ExprId>,
    ) -> Taint {
        let [yes, no] = [&condition.yes, &condition.no].map(|more| self.facts.clone().and(more));
        let then = self.branch(yes, then);
        let otherwise = self.branch(no, |walk| {
            otherwise.map(|value| walk.expr(value)).unwrap_or_default()
        });
        self.meet(vec![then, otherwise])
    }

    /// Goes on where these ways meet. Those that ended say nothing.
    fn meet(&mut self, branches: Vec<Branch>) -> Taint {
        let is_open = |branch: &Branch| !branch.facts.is_ended();
        let open: Vec<Branch> = branches.into_iter().filter(is_open).collect();
        let Some((first, rest)) = open.split_first() else {
            self.facts.end();
            return Taint::default();
        };
        self.facts = rest
            .iter()
            .fold(first.facts.clone(), |facts, branch| facts.or(&branch.facts));
        let mut changed: Vec<LocalId> = Vec::new();
        let all = open.iter().flat_map(|branch| &branch.changed);
        for (local, _) in all {
            if !changed.contains(local) {
                changed.push(*local);
            }
        }
        for local in changed {
            let before = self.locals.get(&local).cloned().unwrap_or_default();
            let mut value = Taint::default();
            for branch in &open {
                let mut own = branch.changed.iter();
                let own = own.find(|(other, _)| *other == local);
                let own = match own {
                    Some((_, now)) => now.clone(),
                    None => self.as_known_in(&branch.facts, before.clone()),
                };
                value = value.with(&own);
            }
            self.change(local, value);
        }
        joined(&open)
    }

    fn as_known_in(&mut self, facts: &Facts, value: Taint) -> Taint {
        let before = mem::replace(&mut self.facts, facts.clone());
        let value = self.as_known_here(value);
        self.facts = before;
        value
    }

    fn arms(&mut self, value: ExprId, arms: &[Arm]) -> Taint {
        let value = self.expr(value);
        // What is known where no arm so far was right.
        let mut left = self.facts.clone();
        let mut branches = Vec::new();
        for arm in arms {
            let condition = self.compared(arm.pattern, &value);
            let inside = left.clone().and(&condition.yes);
            let mut refused = Facts::ended();
            let branch = self.branch(inside, |walk| {
                walk.bind(arm.pattern, &value);
                if let Some(guard) = arm.guard {
                    let guard = walk.expr(guard).known();
                    refused = walk.facts.clone().and(&guard.no);
                    walk.facts = mem::take(&mut walk.facts).and(&guard.yes);
                }
                walk.expr(arm.value)
            });
            branches.push(branch);
            left = left.and(&condition.no).or(&refused);
        }
        self.meet(branches)
    }

    /// A handler. A clause gets values from outside if some code gives them to its operation.
    fn handle(
        &mut self,
        value: ExprId,
        clauses: &[Clause],
        on_return: Option<&ReturnClause>,
    ) -> Taint {
        let before = self.facts.clone();
        let mut result = self.expr(value);
        if let Some(clause) = on_return {
            self.bind(clause.pattern, &result);
            result = self.expr(clause.value);
        }
        let mut ends = Facts::ended();
        for clause in clauses {
            let effect = clause.effect.as_ref().ok();
            let asked = effect.map(|effect| Asked {
                effect: effect.effect,
                name: clause.operation,
            });
            let known = self.known;
            let source = asked.and_then(|asked| known.operations.source(asked, Way::In));
            let around = mem::replace(&mut self.clause, asked);
            let is_answer = clause.form == ClauseForm::Answers;
            let answering = mem::replace(&mut self.is_answering, is_answer);
            let stopped = mem::take(&mut self.stopped);
            let branch = self.branch(before.clone(), |walk| {
                for parameter in &clause.parameters {
                    let taint = match source {
                        Some(source) => walk.origins.root(Root::Source(source)),
                        None => Taint::default(),
                    };
                    walk.bind(*parameter, &taint);
                }
                let value = walk.expr(clause.value);
                match asked.filter(|_| is_answer) {
                    Some(asked) => {
                        walk.meet_operation(asked, Way::Out, &value.whole());
                        Taint::default()
                    }
                    None => value,
                }
            });
            self.clause = around;
            self.is_answering = answering;
            let stopped = mem::replace(&mut self.stopped, stopped);
            result = result.with(&stopped);
            result = result.with(&branch.value);
            ends = ends.or(&branch.facts);
            for (local, _) in branch.changed {
                self.change(local, Taint::default());
            }
        }
        // A clause can end the code, or go on with it. What the code found out counts, because nobody
        // knows which.
        if self.facts.is_ended() {
            self.facts = ends;
        }
        result
    }
}

/// The value of code with these ways, and what is known where it is `true` or `Ok`, and where it is not.
fn joined(branches: &[Branch]) -> Taint {
    let values = branches.iter().map(|branch| &branch.value);
    let mut value = values.fold(Taint::default(), Taint::with);
    if branches
        .iter()
        .any(|branch| branch.value.condition.is_some())
    {
        let mut all = Condition {
            yes: Facts::ended(),
            no: Facts::ended(),
        };
        for branch in branches {
            let Condition { yes, no } = branch.value.known();
            all.yes = all.yes.or(&branch.facts.clone().and(&yes));
            all.no = all.no.or(&branch.facts.clone().and(&no));
        }
        value = value.with_condition(all);
    }
    value
}
