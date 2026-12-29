//! A `Result` in a `Result` that the code around a call does not see (EFF-52).

use std::mem;

use asterion_diag::{Edge, Edit, Hint, Report};
use asterion_resolve::{Constructor, Expr, ExprId, Pattern, PatternId, Statement};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::mismatch::Want;
use crate::types::ty::TyId;

/// The functions of a `Result` whose answer does not have the value in it.
const BLIND: [&str; 3] = ["is_ok", "is_err", "err"];

/// A call that can fail, and whose function gives a `Result` itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Nested {
    id: ExprId,
    /// What it gives.
    ty: TyId,
}

impl Checker<'_, '_> {
    /// Remembers code that goes where a `Result` with any value fits, as `Result[T, X]` for a
    /// parameter says. This has to be asked before the code decides what the value is.
    pub(crate) fn note_hidden(&mut self, id: ExprId, want: Want) {
        let parts = self.result_parts(want);
        if parts.is_some_and(|(ok, _)| self.is_undecided(ok.ty)) {
            self.found.hidden.insert(id);
        }
    }

    /// Remembers a call that gives the `Result` `ty` with another one in it, for `warn_about_nested`.
    pub(super) fn note_nested(&mut self, id: ExprId, ty: TyId) {
        self.found.nested.push(Nested { id, ty });
    }

    /// Warns about calls that give a `Result` in a `Result` where nobody sees the inner one: the
    /// outer one is `Ok` also if the inner one is an `Err`.
    // [EFF-52]
    pub(crate) fn warn_about_nested(&mut self) {
        if self.error.is_some() {
            return;
        }
        for nested in mem::take(&mut self.found.nested) {
            if self.is_unseen(nested.id) {
                self.report_nested(nested);
            }
        }
    }

    /// Whether the code around a value uses it without a look at the value in `Ok`.
    fn is_unseen(&self, id: ExprId) -> bool {
        let mut contents = self.body.expressions.iter().map(|(_, expr)| &expr.content);
        let is_unseen_in = |content: &Expr| {
            if let Expr::Block { statements, .. } = content {
                let mut statements = statements.iter();
                statements.any(|statement| self.is_unseen_after(statement, id))
            } else if let Expr::MethodCall { receiver, name, .. } = content {
                *receiver == id && BLIND.contains(&&*self.text(*name))
            } else if let Expr::Match { value, arms } = content {
                let mut patterns = arms.iter().map(|arm| arm.pattern);
                *value == id && patterns.all(|pattern| self.leaves_value_out(pattern))
            } else if let Expr::IfLet { value, pattern, .. } = content {
                *value == id && self.leaves_value_out(*pattern)
            } else {
                false
            }
        };
        self.found.hidden.contains(&id) || contents.any(is_unseen_in)
    }

    /// Whether a statement gives the value a name, and nothing that uses this name sees what is in
    /// it.
    fn is_unseen_after(&self, statement: &Statement, id: ExprId) -> bool {
        let Statement::Let {
            pattern,
            annotation: None,
            value,
            ..
        } = *statement
        else {
            return false;
        };
        let Pattern::Variable(name, _) = self.body.patterns[pattern].content else {
            return false;
        };
        if value != id {
            return false;
        }
        let uses = self.body.expressions.iter();
        let mut uses = uses.filter(|(_, expr)| expr.content == Expr::Local(name));
        let first = uses.next();
        first.is_some_and(|(id, _)| self.is_unseen(id)) && uses.all(|(id, _)| self.is_unseen(id))
    }

    /// Whether a pattern for a `Result` says nothing about the value in `Ok`.
    fn leaves_value_out(&self, pattern: PatternId) -> bool {
        let content = &self.body.patterns[pattern].content;
        let Pattern::Constructor {
            constructor: Constructor::Unqualified { name, .. },
            payload: Some(inside),
        } = content
        else {
            return *content == Pattern::Wildcard;
        };
        let is_open = |inner: &PatternId| self.body.patterns[*inner].content == Pattern::Wildcard;
        self.text(*name) == "Err" || inside.iter().all(is_open)
    }

    fn report_nested(&mut self, nested: Nested) {
        let Nested { id, ty } = nested;
        let (called, place) = (self.called_text(id), self.place(self.node(id)));
        let whole = self.writer().text(ty);
        let message = format!(
            "`{called}` can fail and gives a `Result` itself, so this is `Ok` even if the `Result` in it \
             is an `Err`"
        );
        let mut report = Report::new(SpecRule::EFF_52, place, message);
        if let Some(inner) = self.kept_at_the_end(id) {
            let message = format!(
                "write `?` after `{}`, so that its failure is one of `{called}`",
                self.call_text(inner)
            );
            let edits = vec![Edit::Insert {
                location: self.place(self.node(inner)),
                side: Edge::After,
                text: "?".to_owned(),
            }];
            report = report.hint(Hint { message, edits });
        }
        let call = self.call_text(id);
        self.diagnostics.warning(report.note(format!(
            "to look at both, write the type: `let found: {whole} = {call}`"
        )));
    }

    /// The call without a `?` at the end of the block that a call gets.
    pub(crate) fn kept_at_the_end(&self, id: ExprId) -> Option<ExprId> {
        let (Expr::Call { arguments, .. } | Expr::MethodCall { arguments, .. }) =
            &self.body.expressions[id].content
        else {
            return None;
        };
        let Expr::Closure(closure) = &self.body.expressions[arguments.last()?.value].content else {
            return None;
        };
        let end = self.last(closure.value);
        self.found.kept.contains(&end).then_some(end)
    }
}
