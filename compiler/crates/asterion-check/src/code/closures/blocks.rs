//! Blocks after calls (EXP-50) and the code after `with` (EXP-51), which are closures too.

use asterion_diag::Report;
use asterion_resolve::{Argument, Closure, ClosureForm, Expr, ExprId};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls;
use crate::types::mismatch::Want;
use crate::types::ty::{Function, Ty, TyId};

impl Checker<'_, '_> {
    /// How an argument that is a block after the call (EXP-50) or the code after `with` (EXP-51)
    /// is written, or `None` for other arguments.
    pub(crate) fn block_form(&self, argument: ExprId) -> Option<ClosureForm> {
        let Expr::Closure(closure) = &self.body.expressions[argument].content else {
            return None;
        };
        let is_block = matches!(
            closure.form,
            ClosureForm::BlockAfterCall | ClosureForm::With
        );
        is_block.then_some(closure.form)
    }

    /// Reports that what is called at `node` is a `ty` and not a function. Returns the type that
    /// stands for the error.
    pub(crate) fn not_a_function(
        &mut self,
        node: NodeId,
        ty: TyId,
        arguments: &[Argument],
    ) -> TyId {
        let ty = self.writer().text(ty);
        let report = Report::new(
            SpecRule::EXP_08,
            self.place(node),
            format!("this is `{ty}`, not a function"),
        );
        let report = match arguments
            .last()
            .and_then(|last| self.block_form(last.value))
        {
            Some(ClosureForm::BlockAfterCall) => {
                report.note("a block after a name calls it, with the block as the last argument")
            }
            Some(ClosureForm::With) => {
                report.note("`with` calls it, with the rest of the block as the last argument")
            }
            Some(ClosureForm::Fn | ClosureForm::Gap) | None => report,
        };
        let error = self.report(report);
        self.poison(error)
    }

    /// How the code at `node` is written, if it is a block after a call or the code after `with`.
    pub(crate) fn block_form_at(&self, node: NodeId) -> Option<ClosureForm> {
        let expressions = self.body.expressions.iter();
        let mut forms = expressions.filter(|(_, expr)| expr.node == node);
        forms.find_map(|(id, _)| self.block_form(id))
    }

    /// Reports a block after a call (EXP-50) or the code after `with` (EXP-51) whose function does
    /// not take a function with as many parameters as its last argument. Returns the type that the
    /// code around it wants. The message is at the block, or at the line of the `with`.
    pub(super) fn misplaced_block(
        &mut self,
        closure: &Closure,
        want: Option<Want>,
        wanted: Option<&Function>,
        node: NodeId,
    ) -> Option<TyId> {
        let want = want?;
        let subject = self.subject(want.because);
        let given = closure.parameters.len();
        let is_with = closure.form == ClosureForm::With;
        let message = match (wanted, self.unifier.get(want.ty)) {
            (Some(function), _) if function.parameters.len() == given => return None,
            (Some(function), _) => {
                let count = calls::count(function.parameters.len(), "parameter");
                if !is_with {
                    format!(
                        "{subject} needs a function with {count}, but a block after a call has no \
                         parameters"
                    )
                } else if given == 0 {
                    format!(
                        "{subject} needs a function with {count}, but this `with` names no \
                         parameters"
                    )
                } else {
                    let passed = calls::count(given, "parameter");
                    format!(
                        "{subject} needs a function with {count}, but this `with` names {passed}"
                    )
                }
            }
            (None, Ty::Variable(_) | Ty::Associated(_) | Ty::Error(_)) => return None,
            (
                None,
                Ty::Primitive(_)
                | Ty::Array(_)
                | Ty::Named(..)
                | Ty::Param(_)
                | Ty::Tuple(_)
                | Ty::Row(_)
                | Ty::Effect(..)
                | Ty::Shared(_)
                | Ty::Function(_),
            ) => {
                let ty = self.writer().text(want.ty);
                let what = if is_with {
                    "this call cannot be used with `with`"
                } else {
                    "this call cannot have a block after it"
                };
                format!("{subject} is `{ty}`, not a function, so {what}")
            }
        };
        let (rule, advice) = if is_with {
            let advice = "`with` passes the rest of the block as the last argument, a function with \
                        the parameters named before `=`, as in `with scope = async.scope`";
            (SpecRule::EXP_51, advice)
        } else {
            let advice = if wanted.is_some() {
                "write the function as the last argument, as in `fn(item) { ... }`, or `with item = ` \
                 before the call, which passes it the rest of the block"
            } else {
                "a block after a call is a function without parameters"
            };
            (SpecRule::EXP_50, advice)
        };
        self.report(Report::new(rule, self.place(node), message).note(advice));
        Some(want.ty)
    }
}

/// What a message about the number of arguments of a call says about its last one, if that is a
/// block after the call or the code after `with`.
pub(crate) fn last_argument_note(form: ClosureForm) -> Option<&'static str> {
    match form {
        ClosureForm::BlockAfterCall => Some("the block after the call is its last argument"),
        ClosureForm::With => Some("`with` passes the rest of the block as its last argument"),
        ClosureForm::Fn | ClosureForm::Gap => None,
    }
}
