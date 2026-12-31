//! A clause with a `resume` calls it on every path, and does something after it (EFF-14).

use asterion_diag::{Edit, Hint, Report};
use asterion_resolve::{BinaryOperator, Clause, ClauseForm, Expr, ExprId, Primitive, Statement};
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::tasks;

/// What a piece of code does before the code after it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    /// It calls `resume`.
    Resumes,
    /// It does not.
    Passes,
    /// Nothing comes after it.
    Ends,
}

/// Code of which one branch runs.
struct Choice {
    /// What runs before the branches.
    asked: ExprId,
    /// `None` is a branch that is not written.
    branches: Vec<Option<ExprId>>,
}

impl Checker<'_, '_> {
    /// Checks where a clause that goes on after a `resume` calls it.
    pub(crate) fn check_resumes(&mut self, effect: ItemId, clause: &Clause) {
        if clause.form == ClauseForm::Answers || self.error.is_some() {
            return;
        }
        let operation = format!("{}.{}", self.text(effect.name), self.text(clause.operation));
        // These errors leave no type open, so they do not hide those in other clauses.
        self.report_resumes(&operation, clause);
        self.error = None;
    }

    fn report_resumes(&mut self, operation: &str, clause: &Clause) {
        let mut without = Vec::new();
        self.path(clause.value, &mut without);
        for branch in &without {
            let message = format!(
                "this branch does not answer `{operation}`, but another one does with `resume`"
            );
            let place = self.place(self.node(*branch));
            let report = Report::new(SpecRule::EFF_14, place, message);
            self.report(report.note(
                "write `resume(...)` here too, or `stop ...` to end the `handle` with a value",
            ));
        }
        let (mut last, mut calls) = (Vec::new(), Vec::new());
        self.last_ways_out(clause.value, &mut last);
        self.ways_out(clause.value, &mut calls);
        let is_stop = |id: &ExprId| matches!(self.body.expressions[*id].content, Expr::Stop(_));
        let early = calls.iter().find(|id| is_stop(id) && !last.contains(id));
        if let Some(early) = early {
            let message =
                "in a clause with a `resume`, `stop` has to be the last thing of a branch";
            let place = self.place(self.node(*early));
            let report = Report::new(SpecRule::EFF_14, place, message);
            self.report(report.note("put the code after it into the other branch, after `else`"));
            return;
        }
        last.retain(|id| !is_stop(id));
        calls.retain(|id| !is_stop(id));
        if !without.is_empty() || calls.iter().any(|call| !last.contains(call)) {
            return;
        }
        let Some(first) = last.first() else {
            return;
        };
        // One without `resume` beside one with it would mean something else, so all of them change at once.
        let can_fail = self.clause_can_fail();
        let answers = last.iter().map(|call| Edit::Answer {
            location: self.place(self.node(*call)),
            can_fail,
        });
        let message = "nothing comes after this `resume`, and the value of a clause is the answer";
        let report = Report::new(SpecRule::EFF_14, self.place(self.node(*first)), message);
        let report = report.hint(Hint {
            message: "write the value alone".to_owned(),
            edits: answers.collect(),
        });
        self.report(report.note(
            "a clause without `resume` ended the `handle` in earlier versions, and answers now",
        ));
    }

    /// What `id` does before the code after it. Puts branches without a `resume` beside one with it into
    /// `without`.
    fn path(&self, id: ExprId, without: &mut Vec<ExprId>) -> Path {
        let content = &self.body.expressions[id].content;
        let found = if self.is_resume(id) {
            Path::Resumes
        } else if let Some(Choice { asked, branches }) = self.choice(id) {
            let first = self.path(asked, without);
            after(first, self.path_of_branches(id, &branches, without))
        } else if let Expr::Block { statements, value } = content {
            self.path_of_block(statements, *value, without)
        } else if let Expr::Handle {
            value, on_return, ..
        } = content
        {
            let then = on_return.as_ref().map(|clause| clause.value);
            self.path_of_parts([*value].into_iter().chain(then), without)
        } else if matches!(
            content,
            Expr::Closure(_) | Expr::For { .. } | Expr::While { .. } | Expr::WhileLet { .. }
        ) {
            // `resume` cannot be in these.
            Path::Passes
        } else {
            self.path_of_parts(tasks::parts(self.body, id), without)
        };
        let ty = self.found.type_of(id);
        let is_over = ty.is_some_and(|ty| self.unifier.is(ty, Primitive::Never));
        if found == Path::Passes && is_over {
            Path::Ends
        } else {
            found
        }
    }

    fn path_of_parts(
        &self,
        parts: impl IntoIterator<Item = ExprId>,
        without: &mut Vec<ExprId>,
    ) -> Path {
        let parts = parts.into_iter();
        parts.fold(Path::Passes, |found, part| {
            after(found, self.path(part, without))
        })
    }

    /// The parts of `id`, if only one of several branches of it runs.
    fn choice(&self, id: ExprId) -> Option<Choice> {
        let content = &self.body.expressions[id].content;
        if let Expr::If {
            condition: asked,
            then,
            otherwise,
        }
        | Expr::IfLet {
            value: asked,
            then,
            otherwise,
            ..
        } = content
        {
            return Some(Choice {
                asked: *asked,
                branches: vec![Some(*then), *otherwise],
            });
        }
        if let Expr::Match { value, arms } = content {
            return Some(Choice {
                asked: *value,
                branches: arms.iter().map(|arm| Some(arm.value)).collect(),
            });
        }
        if let Expr::Binary {
            operator: BinaryOperator::And | BinaryOperator::Or,
            left,
            right,
        } = content
        {
            return Some(Choice {
                asked: *left,
                branches: vec![Some(*right), None],
            });
        }
        None
    }

    fn path_of_block(
        &self,
        statements: &[Statement],
        value: Option<ExprId>,
        without: &mut Vec<ExprId>,
    ) -> Path {
        let mut found = Path::Passes;
        for statement in statements {
            let (Statement::Let { value, .. }
            | Statement::Expression(value)
            | Statement::Defer(value)) = *statement;
            found = after(found, self.path(value, without));
        }
        value.map_or(found, |value| after(found, self.path(value, without)))
    }

    /// `None` is a branch that is not written.
    fn path_of_branches(
        &self,
        id: ExprId,
        branches: &[Option<ExprId>],
        without: &mut Vec<ExprId>,
    ) -> Path {
        let mut passing = Vec::new();
        let mut resumes = false;
        for branch in branches {
            match branch.map_or(Path::Passes, |branch| self.path(branch, without)) {
                Path::Resumes => resumes = true,
                Path::Passes => passing.push(branch.map_or(id, |branch| self.last(branch))),
                Path::Ends => {}
            }
        }
        if resumes {
            without.extend(passing);
            Path::Resumes
        } else if passing.is_empty() {
            Path::Ends
        } else {
            Path::Passes
        }
    }

    /// The calls of `resume` and the `stop`s that are the last thing in `id`. Deferred code comes after a `resume`.
    fn last_ways_out(&self, id: ExprId, calls: &mut Vec<ExprId>) {
        let content = &self.body.expressions[id].content;
        if self.is_resume(id) || matches!(content, Expr::Stop(_)) {
            calls.push(id);
        } else if let Expr::Block { statements, value } = content {
            let mut found = Vec::new();
            if let Some(value) = value {
                self.last_ways_out(*value, &mut found);
            }
            let is_deferred = |statement: &Statement| matches!(statement, Statement::Defer(_));
            if statements.iter().any(is_deferred) {
                found.retain(|id| !self.is_resume(*id));
            }
            calls.extend(found);
        } else if !matches!(content, Expr::Binary { .. })
            && let Some(Choice { branches, .. }) = self.choice(id)
        {
            for branch in branches.into_iter().flatten() {
                self.last_ways_out(branch, calls);
            }
        }
    }

    /// All calls of the `resume` of a clause, and all its `stop`s.
    fn ways_out(&self, id: ExprId, calls: &mut Vec<ExprId>) {
        if self.is_resume(id) || matches!(self.body.expressions[id].content, Expr::Stop(_)) {
            calls.push(id);
        }
        if let Expr::Handle {
            value, on_return, ..
        } = &self.body.expressions[id].content
        {
            self.ways_out(*value, calls);
            if let Some(clause) = on_return {
                self.ways_out(clause.value, calls);
            }
            return;
        }
        for part in tasks::parts(self.body, id) {
            self.ways_out(part, calls);
        }
    }

    fn is_resume(&self, id: ExprId) -> bool {
        matches!(self.body.expressions[id].content, Expr::Call { function, .. }
            if self.body.expressions[function].content == Expr::Resume)
    }
}

/// What two pieces of code do, one after the other.
fn after(first: Path, then: Path) -> Path {
    if first == Path::Passes { then } else { first }
}
