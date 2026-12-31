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
        let can_fail = self.clause_can_fail();
        for call in last {
            let place = self.place(self.node(call));
            let message =
                "nothing comes after this `resume`, and the value of a clause is the answer";
            let report = Report::new(SpecRule::EFF_14, place, message).hint(Hint {
                message: "write the value alone".to_owned(),
                edits: vec![Edit::Answer {
                    location: place,
                    can_fail,
                }],
            });
            self.report(report.note(
                "a clause without `resume` ended the `handle` in earlier versions, and answers now",
            ));
        }
    }

    /// What `id` does before the code after it. Puts branches without a `resume` beside one with it into
    /// `without`.
    fn path(&self, id: ExprId, without: &mut Vec<ExprId>) -> Path {
        let found = match &self.body.expressions[id].content {
            Expr::Call {
                function,
                arguments,
            } if self.body.expressions[*function].content == Expr::Resume => {
                for argument in arguments {
                    self.path(argument.value, without);
                }
                Path::Resumes
            }
            Expr::Block { statements, value } => self.path_of_block(statements, *value, without),
            Expr::If {
                condition,
                then,
                otherwise,
            } => {
                let first = self.path(*condition, without);
                let branches = [Some(*then), *otherwise];
                after(first, self.path_of_branches(id, &branches, without))
            }
            Expr::IfLet {
                value,
                then,
                otherwise,
                ..
            } => {
                let first = self.path(*value, without);
                let branches = [Some(*then), *otherwise];
                after(first, self.path_of_branches(id, &branches, without))
            }
            Expr::Match { value, arms } => {
                let first = self.path(*value, without);
                let branches: Vec<_> = arms.iter().map(|arm| Some(arm.value)).collect();
                after(first, self.path_of_branches(id, &branches, without))
            }
            Expr::Handle {
                value, on_return, ..
            } => {
                let first = self.path(*value, without);
                match on_return {
                    Some(clause) => after(first, self.path(clause.value, without)),
                    None => first,
                }
            }
            Expr::Binary {
                operator: BinaryOperator::And | BinaryOperator::Or,
                left,
                right,
            } => {
                let first = self.path(*left, without);
                after(
                    first,
                    self.path_of_branches(id, &[Some(*right), None], without),
                )
            }
            // `resume` cannot stand in these.
            Expr::Closure(_) | Expr::For { .. } | Expr::While { .. } | Expr::WhileLet { .. } => {
                Path::Passes
            }
            _ => {
                let parts = tasks::parts(self.body, id).into_iter();
                parts.fold(Path::Passes, |found, part| {
                    after(found, self.path(part, without))
                })
            }
        };
        let ty = self.found.type_of(id);
        let is_over = ty.is_some_and(|ty| self.unifier.is(ty, Primitive::Never));
        if found == Path::Passes && is_over {
            Path::Ends
        } else {
            found
        }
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

    /// `None` stands for a branch that is not written.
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

    /// The calls of `resume` and the `stop`s that are the last thing in `id`.
    fn last_ways_out(&self, id: ExprId, calls: &mut Vec<ExprId>) {
        match &self.body.expressions[id].content {
            Expr::Block {
                value: Some(value), ..
            } => self.last_ways_out(*value, calls),
            Expr::If {
                then, otherwise, ..
            }
            | Expr::IfLet {
                then, otherwise, ..
            } => {
                for branch in [Some(*then), *otherwise].into_iter().flatten() {
                    self.last_ways_out(branch, calls);
                }
            }
            Expr::Match { arms, .. } => {
                for arm in arms {
                    self.last_ways_out(arm.value, calls);
                }
            }
            Expr::Stop(_) => calls.push(id),
            _ if self.is_resume(id) => calls.push(id),
            _ => {}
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
