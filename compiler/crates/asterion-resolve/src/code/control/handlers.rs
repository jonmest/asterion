//! `handle`, and the ways out of its clauses.

use asterion_diag::Report;
use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::code::body::{BodyLowering, Surrounding};
use crate::code::tree::{Clause, ClauseForm, Expr, ExprId, ReturnClause};

impl BodyLowering<'_> {
    pub(crate) fn handle(&mut self, handle: &ast::HandleExpr, node: NodeId) -> Expr {
        let value = self.optional_expr(handle.body().as_ref(), node);
        let list = handle.clauses();
        let clauses = list.iter().flat_map(ast::ClauseList::clauses);
        let clauses = clauses.filter_map(|clause| self.clause(&clause)).collect();
        let on_return = list.and_then(|list| list.return_clause()).map(|clause| {
            self.inside(Surrounding::ReturnClause, |this| {
                let node = this.node(&clause);
                let pattern = this.pattern(clause.pattern().as_ref(), node);
                let assignment = clause.assignment();
                let body = clause.body();
                let value = this.value_or_assignment(body.as_ref(), assignment.as_ref(), node);
                ReturnClause { pattern, value }
            })
        });
        Expr::Handle {
            value,
            clauses,
            on_return,
        }
    }

    fn clause(&mut self, clause: &ast::Clause) -> Option<Clause> {
        let node = self.node(clause);
        let effect = match clause.effect() {
            Some(effect) => self.base.effect(&effect),
            None => Err(self.base.missing(node)),
        };
        let form = if has_resume(clause.syntax()) {
            ClauseForm::GoesOn
        } else {
            ClauseForm::Answers
        };
        self.inside(Surrounding::Clause(form), |this| {
            let params = clause.params().into_iter().flat_map(|list| list.patterns());
            let parameters = this.patterns(params.map(Some), node);
            let body = clause.body();
            let assignment = clause.assignment();
            let value = this.value_or_assignment(body.as_ref(), assignment.as_ref(), node);
            let operation = clause.operation()?;
            Some(Clause {
                effect,
                operation: this.base.symbol(&operation),
                parameters: parameters.into(),
                value,
                form,
                node: this.base.node(operation),
            })
        })
    }

    // [EFF-13]
    pub(crate) fn stop(&mut self, value: Option<ExprId>, node: NodeId) -> Expr {
        let around = self.surroundings.iter().rev();
        let mut around = around.filter(|surrounding| **surrounding != Surrounding::Loop);
        let (problem, advice) = match around.next() {
            Some(Surrounding::Clause(_)) => return Expr::Stop(value),
            Some(Surrounding::ReturnClause) => (
                "`stop` cannot be used in the `return` clause, because the code of the `handle` has ended there",
                "write the value alone",
            ),
            Some(Surrounding::Closure) => (
                "`stop` cannot be used in a closure, because the closure can run when the `handle` has ended",
                "write `stop` in the clause itself, for example after the call that gets the closure",
            ),
            Some(Surrounding::BlockAfterCall) => (
                "`stop` cannot be used in the block after a call, because the block is a function of its own",
                "write `stop` in the clause itself, after the call",
            ),
            Some(Surrounding::With) => (
                "`stop` cannot be used after `with`, because the rest of the block is a function of its own",
                "write the `with` and its code in a block of its own, and `stop` after it",
            ),
            Some(Surrounding::Defer) => (
                "`stop` cannot be used in a `defer`",
                "write `stop` in the clause itself",
            ),
            Some(Surrounding::Value | Surrounding::Loop) | None => (
                "`stop` can be used only in a clause of `handle`",
                "write `return` to leave a function",
            ),
        };
        let report = Report::new(SpecRule::EFF_13, self.base.place(node), problem);
        self.left_wrongly(report.note(advice), value, node)
    }
}

/// Whether a clause goes on after a `resume` of its own, and not of a clause inside of it.
fn has_resume(clause: &SyntaxNode) -> bool {
    asterion_syntax::child_tokens(clause).any(|token| token.kind() == SyntaxKind::ResumeKw)
        || clause
            .children()
            .any(|part| part.kind() != SyntaxKind::Clause && has_resume(&part))
}
