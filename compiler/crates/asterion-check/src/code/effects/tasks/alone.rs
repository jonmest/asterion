//! Tasks that nobody looks at, as in the line `scope.spawn { save() }` (EXP-63).

use asterion_resolve::{ExprId, Primitive};

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// Whether a value is a task that gives nothing. Its scope waits for it and passes its failure on,
    /// so nothing is lost if nobody looks at it.
    // [EXP-63]
    pub(crate) fn is_task_without_result(&mut self, ty: TyId) -> bool {
        let Ty::Named(item, parts) = self.unifier.get(ty).clone() else {
            return false;
        };
        if !self.context.is_task(item) {
            return false;
        }
        let unit = self.unifier.types.primitive(Primitive::Unit);
        parts.first().is_some_and(|result| {
            self.unifier.is(*result, Primitive::Never) || self.unifier.unify(*result, unit).is_ok()
        })
    }

    /// Whether `id` is such a task at the end of code without a value, where it stands alone as well.
    pub(crate) fn is_task_at_the_end(&mut self, id: ExprId, found: TyId, want: Want) -> bool {
        let is_end = matches!(
            want.because,
            Because::Result(_)
                | Because::ClosureResult(_)
                | Because::Branch(_)
                | Because::NoElse
                | Because::Handled
                | Because::Loop
                | Because::For
        );
        let is_alone = is_end
            && self.unifier.is(want.ty, Primitive::Unit)
            && self.is_task_without_result(found);
        if is_alone {
            self.found.alone.push(id);
        }
        is_alone
    }
}
