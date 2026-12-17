//! Where `resume` can be called, and how often (EFF-12 to EFF-14).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{Argument, ExprId};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Function, Ty, TyId};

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
    /// The code is in a `try` or `handle` inside of the clause.
    Nested,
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

    /// Where `resume` may have been called already.
    pub(crate) fn resumed(&self) -> Option<NodeId> {
        if let Resume::Possible(answer) = self.resume {
            return answer.called;
        }
        None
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
            let message = "`resume` may have been called already, and can be called only once";
            let report = Report::new(SpecRule::EFF_14, self.place(node), message);
            self.report(report.label(self.place(earlier), "the first call"));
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
                let error = self.broken(node, "`resume` is outside of a clause");
                return self.poison(error);
            }
            Impossible::Closure => {
                let message = "`resume` has to be called directly in the clause, not in a closure";
                (SpecRule::EFF_14, message.to_owned())
            }
            Impossible::Guard => {
                let message = "the condition of an arm cannot `resume`";
                (SpecRule::EFF_14, message.to_owned())
            }
            Impossible::Deferred => {
                let message = "the code of a `defer` cannot `resume`";
                (SpecRule::EFF_14, message.to_owned())
            }
            Impossible::Loop => {
                let message = "a loop cannot `resume`, because it could do that more than once";
                (SpecRule::EFF_14, message.to_owned())
            }
            Impossible::Never(operation) => {
                let operation = self.text(operation);
                let message = format!("`{operation}` never returns, so its clause cannot `resume`");
                (SpecRule::EFF_13, message)
            }
            Impossible::Nested => {
                let message = "`resume` inside of `try` or another `handle` is not supported yet";
                (SpecRule::EFF_12, message.to_owned())
            }
        };
        self.fail(rule, node, message)
    }
}
