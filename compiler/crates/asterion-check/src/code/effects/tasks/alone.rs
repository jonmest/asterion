//! Tasks that nobody looks at, as in the line `scope.spawn { save() }` (EXP-63).

use asterion_diag::{Edge, Edit, Hint, Report};
use asterion_resolve::{ExprId, Primitive};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// Whether the value of a statement is a task that gives nothing.
    pub(crate) fn is_alone(&mut self, id: ExprId, found: TyId) -> bool {
        let is_alone = self.is_task_without_result(found);
        if is_alone {
            self.found.alone.push(id);
        }
        is_alone
    }

    /// Reports a task with a `Result` that nobody looks at: mostly a `?` is missing in its block.
    // [EXP-63]
    pub(crate) fn is_lost_in_task(&mut self, id: ExprId, found: TyId) -> bool {
        let is_result = self
            .result_of_task(found)
            .is_some_and(|ty| self.is_result(ty));
        let Some(kept) = self.kept_at_the_end(id).filter(|_| is_result) else {
            return false;
        };
        let message = "nobody looks at the `Result` of this task, so its failure would be lost";
        let report = Report::new(SpecRule::EXP_63, self.place(self.node(id)), message);
        let hint = Hint {
            message: format!(
                "write `?` after `{}`, so that the scope passes the failure on",
                self.call_text(kept)
            ),
            edits: vec![Edit::Insert {
                location: self.place(self.node(kept)),
                side: Edge::After,
                text: "?".to_owned(),
            }],
        };
        let note = "write `let _ =` before the task if a failure does not matter here";
        self.report(report.hint(hint).note(note));
        true
    }

    fn result_of_task(&self, ty: TyId) -> Option<TyId> {
        let Ty::Named(item, parts) = self.unifier.get(ty) else {
            return None;
        };
        let result = parts.first().copied();
        result.filter(|_| self.context.is_task(*item))
    }

    /// Whether a value is a task that gives nothing, or another such task, as the one at the end of a
    /// scope inside. Its scope waits for it and passes its failure on,
    /// so nothing is lost if nobody looks at it.
    // [EXP-63]
    fn is_task_without_result(&mut self, ty: TyId) -> bool {
        let Some(mut result) = self.result_of_task(ty) else {
            return false;
        };
        while let Some(inner) = self.result_of_task(result) {
            result = inner;
        }
        let unit = self.unifier.types.primitive(Primitive::Unit);
        self.unifier.is(result, Primitive::Never) || self.unifier.unify(result, unit).is_ok()
    }

    /// Whether `id` is such a task at the end of code without a value, where it stands alone as well,
    /// or one whose failure would be lost there.
    pub(crate) fn is_task_at_the_end(&mut self, id: ExprId, found: TyId, want: Want) -> bool {
        let is_end = matches!(
            want.because,
            Because::Result(_)
                | Because::ClosureResult(_)
                | Because::Branch(_)
                | Because::NoElse
                | Because::Handled
                | Because::Stopped(_)
                | Because::Loop
                | Because::For
        );
        is_end
            && self.unifier.is(want.ty, Primitive::Unit)
            && (self.is_alone(id, found) || self.is_lost_in_task(id, found))
    }
}
