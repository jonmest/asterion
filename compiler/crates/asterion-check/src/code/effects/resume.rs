//! Where `resume` can be called, and how often (EFF-12 to EFF-14).

mod answers;
mod paths;

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{Argument, Expr, ExprId};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Function, Ty, TyId};

pub(crate) use answers::{Answered, Answering, Stop};

/// Whether `resume` can be called.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Resume {
    Possible(Answer),
    Impossible(Impossible),
}

/// What `resume` does in a clause.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Answer {
    pub(crate) operation: Symbol,
    /// The type of its argument.
    pub(crate) value: TyId,
    /// Whether that is a `Result` because the operation can fail.
    pub(crate) can_fail: bool,
    /// The type of the whole `handle`.
    pub(crate) result: TyId,
    /// Where it may have been called already.
    pub(crate) called: Option<NodeId>,
}

/// Why `resume` cannot be called.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Impossible {
    /// The code is not in a clause.
    Outside,
    Closure,
    Guard,
    Deferred,
    Loop,
    /// The operation never returns.
    Never(Symbol),
}

impl Checker<'_, '_> {
    pub(crate) fn with_resume<T>(
        &mut self,
        resume: Resume,
        check: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let around = mem::replace(&mut self.resume, resume);
        let result = check(self);
        self.resume = around;
        result
    }

    /// Checks a part of a clause that cannot call `resume`.
    pub(crate) fn without_resume<T>(
        &mut self,
        why: Impossible,
        check: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let resume = match self.resume {
            Resume::Possible(_) => Resume::Impossible(why),
            Resume::Impossible(_) => self.resume,
        };
        self.with_resume(resume, check)
    }

    /// Whether the operation of the clause around the code can fail.
    pub(crate) fn clause_can_fail(&self) -> bool {
        matches!(self.resume, Resume::Possible(Answer { can_fail: true, .. }))
    }

    /// Where `resume` may have been called already.
    pub(crate) fn resumed(&self) -> Option<NodeId> {
        if let Resume::Possible(answer) = self.resume {
            return answer.called;
        }
        None
    }

    /// Goes back to where `resume` had been called `before` a branch that ends with a mistake, such
    /// as a `return` that cannot leave a clause: what was meant may not reach the code after it.
    pub(crate) fn forget_after_error(&mut self, branch: ExprId, before: Option<NodeId>) {
        let mut last = branch;
        while let Expr::Block { value, .. } = &self.body.expressions[last].content {
            let Some(value) = value else { return };
            last = *value;
        }
        if let Expr::Error(_) = self.body.expressions[last].content {
            self.set_resumed(before);
        }
    }

    pub(crate) fn set_resumed(&mut self, node: Option<NodeId>) {
        if let Resume::Possible(answer) = &mut self.resume {
            answer.called = node;
        }
    }

    /// `resume(value)`
    pub(crate) fn call_resume(
        &mut self,
        id: ExprId,
        function: ExprId,
        arguments: &[Argument],
    ) -> TyId {
        let node = self.node(function);
        let answer = match self.resume {
            Resume::Possible(answer) => answer,
            Resume::Impossible(why) => {
                self.check_alone(arguments);
                return self.cannot_resume(why, node);
            }
        };
        let [argument] = arguments else {
            self.check_alone(arguments);
            let message = "`resume` needs 1 argument, the answer of the operation";
            return self.fail(SpecRule::EFF_12, node, message);
        };
        let ty = Ty::Function(Function {
            parameters: Box::new([answer.value]),
            local: Box::new([false]),
            result: answer.result,
            row: self.unifier.types.pure(),
        });
        let ty = self.unifier.types.add(ty);
        self.record_expr(function, ty);
        let want = Want {
            ty: answer.value,
            because: Because::Answer(answer.operation),
        };
        self.expr(argument.value, Some(want));
        self.found.arguments.insert(id, Box::new([0]));
        if let Some(earlier) = self.resumed() {
            let message = "`resume` can be called only once, and it may have been called already";
            let report = Report::new(SpecRule::EFF_14, self.place(node), message);
            self.report(report.label(self.place(earlier), "the first call is here"));
        }
        self.set_resumed(Some(node));
        answer.result
    }

    /// `resume` that is not called.
    pub(crate) fn resume_as_value(&mut self, node: NodeId) -> TyId {
        let message = "`resume` is not a value; call it, as in `resume(answer)`";
        self.fail(SpecRule::EFF_14, node, message)
    }

    fn cannot_resume(&mut self, why: Impossible, node: NodeId) -> TyId {
        let (rule, message) = match why {
            Impossible::Outside => {
                let error =
                    self.broken(node, "`resume` can be used only in a clause of a `handle`");
                return self.poison(error);
            }
            Impossible::Closure => {
                let message = "`resume` has to be called directly in the clause, not in a closure";
                (SpecRule::EFF_14, message.to_owned())
            }
            Impossible::Guard => {
                let message = "`resume` cannot be called in the condition of an arm";
                (SpecRule::EFF_14, message.to_owned())
            }
            Impossible::Deferred => {
                let message = "`resume` cannot be called in a `defer`";
                (SpecRule::EFF_14, message.to_owned())
            }
            Impossible::Loop => {
                let message = "`resume` cannot be called in a loop, because it can be called only \
                               once";
                (SpecRule::EFF_14, message.to_owned())
            }
            Impossible::Never(operation) => {
                let operation = self.text(operation);
                let message =
                    format!("`{operation}` never returns, so its clause cannot call `resume`");
                (SpecRule::EFF_13, message)
            }
        };
        self.fail(rule, node, message)
    }
}
