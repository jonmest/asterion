//! Where `resume` can be called, and how often (EFF-12 to EFF-14).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::{Argument, Clause, Expr, ExprId, Primitive};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::Comparison;

/// Whether `resume` can be called.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Resume {
    Possible(Answer),
    Impossible(Impossible),
}

/// A clause that ends without `resume`, and so stops the code that performed the operation.
pub(crate) struct Stopping {
    /// The operation as it is written, such as `Store.save`.
    operation: String,
    /// What to write to go on.
    resume: &'static str,
    /// The type of the whole `handle`.
    result: TyId,
    node: NodeId,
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

    /// Remembers a clause that never calls `resume` and has a value, for `warn_about_stopping`.
    pub(crate) fn note_stopping(&mut self, effect: ItemId, clause: &Clause) {
        let Resume::Possible(answer) = self.resume else {
            return;
        };
        if answer.called.is_some() || self.never_ends(clause.value) {
            return;
        }
        let operation = self.text(answer.operation);
        self.found.stopping.push(Stopping {
            operation: format!("{}.{operation}", self.text(effect.name)),
            resume: self.answer_to_write(answer.value),
            result: answer.result,
            node: clause.node,
        });
    }

    /// Warns about clauses that stop the code without a value that says so: whoever wants the code
    /// to go on forgets `resume` easily, and then the rest of it silently never runs.
    // [EFF-13]
    pub(crate) fn warn_about_stopping(&mut self) {
        if self.error.is_some() {
            return;
        }
        for stopping in mem::take(&mut self.found.stopping) {
            if !self.unifier.is(stopping.result, Primitive::Unit) {
                continue;
            }
            let Stopping {
                operation, resume, ..
            } = stopping;
            let message = format!(
                "this clause does not call `resume`, so the code after `{operation}(...)` never runs"
            );
            let note = format!(
                "write `{resume}` to continue that code, or end the clause with a value other than \
                 `()`, such as `false`, to stop it on purpose"
            );
            let report = Report::new(SpecRule::EFF_13, self.place(stopping.node), message);
            self.diagnostics.warning(report.note(note));
        }
    }

    /// How `resume` is called with an answer of the type `ty`.
    fn answer_to_write(&self, ty: TyId) -> &'static str {
        let is_unit = |ty| self.unifier.is(ty, Primitive::Unit);
        match self.ok_of(ty) {
            Some(ok) if is_unit(ok) => "resume(Ok(()))",
            Some(_) => "resume(Ok(...))",
            None if is_unit(ty) => "resume(())",
            None => "resume(...)",
        }
    }

    /// The type of the value in a `Result`.
    fn ok_of(&self, ty: TyId) -> Option<TyId> {
        let Ty::Named(item, parts) = self.unifier.get(ty) else {
            return None;
        };
        let is_result = Some(*item) == self.context.result();
        parts.first().copied().filter(|_| is_result)
    }

    /// What to do with a failure in a clause whose operation can fail with the same `error`: whoever
    /// called the operation can deal with it. A `?` ends all of the code that has the handler, such as
    /// a server.
    // [EFF-44]
    pub(crate) fn advice_for_failure(&mut self, error: TyId) -> Option<String> {
        let Resume::Possible(answer) = self.resume else {
            return None;
        };
        let (_, own) = self.parts_of_result(answer.value)?;
        let is_same = self.unifier.compare(own, error) == Comparison::Equal;
        let operation = self.text(answer.operation);
        is_same.then(|| {
            format!(
                "the code that called `{operation}` gets the failure with `resume(Err(error))`, or \
                 with `resume` and the whole `Result`; `?` would end everything that runs with \
                 this handler"
            )
        })
    }

    /// What to write if the value of a clause is the answer of its operation, and `resume` was
    /// forgotten: `Ask.name() => "Ada"`.
    pub(crate) fn advice_for_answer(&mut self, found: TyId, want: TyId) -> Option<String> {
        let Resume::Possible(answer) = self.resume else {
            return None;
        };
        if answer.called.is_some() || answer.result != want {
            return None;
        }
        let ok = self.ok_of(answer.value);
        let write = if self.unifier.compare(found, answer.value) != Comparison::Different {
            "resume(...)"
        } else if ok.is_some_and(|ok| self.unifier.compare(found, ok) != Comparison::Different) {
            "resume(Ok(...))"
        } else {
            return None;
        };
        let operation = self.text(answer.operation);
        Some(format!(
            "to give this to the code that called `{operation}`, write `{write}` around it"
        ))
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
