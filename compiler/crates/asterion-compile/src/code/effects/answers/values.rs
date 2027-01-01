//! Clauses whose value is the answer (EFF-12). Core has a `Resume` where the answer is given, and the value of
//! its clauses is that of the `handle`, so this puts one around each value at the end of a clause.
//!
//! ```text
//! Store.load(id) => find(id)?                       Resume(find(id)), the `Result` as it is
//! Store.save(note) => if full { stop None } else { keep(note) }
//!                                                   if full { None } else { Resume(keep(note)) }
//! ```
//!
//! A `return`, a `stop`, or a failure in the middle of a clause leaves code that comes after it. For those the
//! code becomes a closure that is called at once, or stands in what catches the failure.

use std::mem;

use asterion_check::{Ty, TyId};
use asterion_core::{Expr, Field, Literal, Pattern, Step};
use asterion_diag::ErrorReported;
use asterion_resolve::{Clause, ExprId, Primitive};
use asterion_span::NodeId;

use crate::code::data;
use crate::code::effects::answers::ends::{Ends, Inside};
use crate::code::effects::handlers::Handler;
use crate::code::lowering::Lowering;

/// What becomes of the value of an expression at the end of a clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// It is the answer.
    Answer,
    /// The answer is `()`, and comes after it.
    Done,
    /// It is the `Result` that a failing operation is answered with, in a branch of the answer.
    Result,
    /// It is a `return` or `stop` with nothing after it, which gives only its value.
    Value,
    /// It is a `return` without a value, with nothing after it.
    Nothing,
}

/// The last steps of a clause, and the answer `()` after them.
pub(crate) struct Last {
    pub(crate) steps: Box<[Step]>,
    pub(crate) value: asterion_core::ExprId,
}

/// An expression at the end of a clause.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ending {
    pub(crate) of: ExprId,
    pub(crate) end: End,
}

/// The types of a clause that answers.
#[derive(Debug, Clone, Copy)]
pub(super) struct Types {
    /// The type of the result of the operation.
    pub(super) answer: TyId,
    /// The type of the whole `handle`.
    pub(super) whole: TyId,
    /// The `Fail` of the operation.
    pub(super) failure: Option<TyId>,
}

/// A `stop` whose value can fail as the operation can.
#[derive(Debug, Clone)]
pub(super) struct Failing {
    /// The type `Result[whole, error]` of what it gives.
    pub(super) ty: asterion_core::Ty,
    /// The `Fail`.
    pub(super) failure: TyId,
}

/// The clause whose code is lowered.
#[derive(Debug, Clone, Default)]
pub(crate) struct Answering {
    pub(super) types: Option<Types>,
    /// The type `Result[answer, whole]` that the code gives if it is a closure and has a `stop`.
    pub(super) outcome: Option<asterion_core::Ty>,
    /// Whether the code is in such a closure.
    pub(super) is_apart: bool,
    /// Set if the value of such a `stop` can fail as the operation can: the closure has the failure of the operation
    /// already.
    pub(super) failing: Option<Failing>,
    /// The block with the last steps of a clause and the answer `()`.
    pub(super) done: Option<asterion_core::ExprId>,
    /// The operation whose handler gives the `Result` that is wanted here.
    pub(crate) operation: Option<ExprId>,
}

impl Answering {
    /// The type of what a `return` or `stop` gives here, whose own value has the type `ty`.
    pub(crate) fn outcome_or(&self, ty: asterion_core::Ty) -> asterion_core::Ty {
        self.outcome.clone().unwrap_or(ty)
    }
}

impl Answering {
    /// Whether the value of a `stop` here is a `Result` with its failure.
    pub(crate) fn keeps_failures(&self) -> bool {
        self.failing.is_some()
    }

    /// The type of the `handle`.
    pub(crate) fn whole(&self) -> Option<TyId> {
        self.types.map(|types| types.whole)
    }
}

impl Lowering<'_, '_> {
    /// The code of a clause that answers with its value.
    pub(crate) fn answer(
        &mut self,
        clause: &Clause,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let id = clause.value;
        let types = self.code.checked.handled.get(&id).map(|types| &types[..]);
        let types = match types {
            Some(&[answer, whole]) => Types {
                answer,
                whole,
                failure: None,
            },
            Some(&[answer, whole, failure]) => Types {
                answer,
                whole,
                failure: Some(failure),
            },
            Some(_) | None => return Err(self.broken(clause.node, "a clause was not checked")),
        };
        let around = mem::take(&mut self.answering);
        self.answering.types = Some(types);
        let mut ends = Ends::default();
        self.ends_of(id, &mut ends);
        let found = self.answer_with(id, types, ends);
        self.answering = around;
        found
    }

    pub(super) fn answer_with(
        &mut self,
        id: ExprId,
        types: Types,
        ends: Ends,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let mut inside = Inside::default();
        self.inside(id, &mut inside);
        let mut stopped = Inside::default();
        for value in &inside.stopped {
            self.inside(*value, &mut stopped);
        }
        let is_end = |id: &ExprId| ends.values.iter().any(|ending| ending.of == *id);
        let leaves_early = !stopped.stopped.is_empty()
            || inside
                .code
                .iter()
                .any(|id| self.is_jump(*id) && !is_end(id))
            || stopped.code.iter().any(|id| self.is_jump(*id));
        let at_ends: Vec<_> = ends
            .values
            .iter()
            .flat_map(|ending| self.failing_end(ending.of))
            .collect();
        let fails_early = inside
            .code
            .iter()
            .any(|id| self.fails(*id, types) && !at_ends.contains(id));
        if leaves_early || fails_early && ends.has_stop {
            let value = self.early_answer(id, types, &inside)?;
            return Ok(self.expressions.alloc(value));
        }
        if fails_early {
            let jumps = ends.values.iter();
            let jumps = jumps.filter(|ending| matches!(ending.end, End::Value | End::Nothing));
            self.ends.extend(jumps.map(|ending| Ending {
                of: ending.of,
                end: End::Value,
            }));
            let caught = self.caught(types, |this| this.expr(id))?;
            return Ok(self.expressions.alloc(Expr::Resume(caught)));
        }
        self.ends.extend(ends.values);
        self.expr(id)
    }

    /// Notes each `stop` at the end of a clause that goes on after a `resume`. There is none before the end
    /// (EFF-14).
    pub(crate) fn stops_of(&mut self, id: ExprId) {
        let mut ends = Ends::default();
        self.ends_of(id, &mut ends);
        let stops = ends.values.into_iter().filter(|ending| {
            let content = &self.code.body.expressions[ending.of].content;
            matches!(content, asterion_resolve::Expr::Stop(_))
        });
        let stops: Vec<_> = stops.collect();
        self.ends.extend(stops);
    }

    /// An expression at the end of a clause, with what is noted about each expression.
    pub(crate) fn ended(
        &mut self,
        id: ExprId,
        end: End,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let points = self.points.len();
        let value = self.at_end(id, end)?;
        self.place(id, value);
        // Mostly, the code of `id` itself was noted already.
        let node = self.node(id);
        let new = self.points.get(points..).unwrap_or_default();
        if new.contains(&node) {
            return Ok(value);
        }
        Ok(self.noted(id, value))
    }

    fn at_end(&mut self, id: ExprId, end: End) -> Result<asterion_core::ExprId, ErrorReported> {
        match end {
            End::Answer => {
                let value = self.result_of(id)?;
                Ok(self.expressions.alloc(Expr::Resume(value)))
            }
            End::Result => self.result_of(id),
            End::Value => {
                let (asterion_resolve::Expr::Return(value) | asterion_resolve::Expr::Stop(value)) =
                    self.code.body.expressions[id].content
                else {
                    return Err(self.broken(self.node(id), "a jump is lost"));
                };
                if self.is_stop(id) {
                    self.stopped(value)
                } else {
                    self.optional(value)
                }
            }
            End::Nothing => {
                let unit = self.optional(None)?;
                let unit = self.succeeded(unit, self.node(id))?;
                Ok(self.expressions.alloc(Expr::Resume(unit)))
            }
            End::Done => {
                let value = self.expr(id)?;
                let unit = |id: &asterion_core::ExprId| {
                    self.expressions[*id] == Expr::Literal(Literal::Unit)
                };
                let steps = if unit(&value) {
                    Box::default()
                } else if let Expr::Block { steps, value } = &self.expressions[value]
                    && unit(value)
                {
                    steps.clone()
                } else {
                    let pattern = self.patterns.alloc(Pattern::Any);
                    [Step { pattern, value }].into()
                };
                let unit = self.optional(None)?;
                let unit = self.succeeded(unit, self.node(id))?;
                let value = self.expressions.alloc(Expr::Resume(unit));
                if steps.is_empty() {
                    return Ok(value);
                }
                let done = self.expressions.alloc(Expr::Block { steps, value });
                self.answering.done = Some(done);
                Ok(done)
            }
        }
    }

    /// The steps before the answer `()` at the end of a block, which become steps of that block.
    pub(crate) fn steps_before_done(&mut self, value: asterion_core::ExprId) -> Option<Last> {
        let done = self.answering.done.take().filter(|done| *done == value)?;
        let Expr::Block { steps, value } = &self.expressions[done] else {
            return None;
        };
        Some(Last {
            steps: steps.clone(),
            value: *value,
        })
    }

    /// The value of an expression as the handler gives it: a `Result` if the operation can fail.
    pub(super) fn result_of(&mut self, id: ExprId) -> Result<asterion_core::ExprId, ErrorReported> {
        use asterion_resolve::Expr as E;
        let node = self.node(id);
        let Some(types) = self.answering.types else {
            return Err(self.broken(node, "there is no clause around this"));
        };
        let Some(failure) = types.failure else {
            return self.expr(id);
        };
        if self.failing_end(id).is_empty() {
            let value = self.expr(id)?;
            if self.is_primitive(id, Primitive::Never) {
                return Ok(value);
            }
            return self.succeeded(value, node);
        }
        if let E::Question(value) = self.code.body.expressions[id].content {
            if !self.passes_on(value) {
                return self.expr(value);
            }
            let found = if self.is_operation(value) {
                let around = self.answering.operation.replace(value);
                let found = self.content(value);
                self.answering.operation = around;
                found?
            } else {
                self.kept(value, failure)?
            };
            return Ok(self.expressions.alloc(found));
        }
        if let Some(error) = self.raised(id) {
            let error = self.expr(error)?;
            let ty = self.answer_ty(types, node)?;
            return Ok(self.created("Err", ty, error));
        }
        // The branches give their own `Result`s.
        for end in self.branches_of(id) {
            self.ends.push(Ending {
                of: end,
                end: End::Result,
            });
        }
        self.expr(id)
    }

    /// `Ok(value)` if the operation can fail, and otherwise `value`.
    pub(super) fn succeeded(
        &mut self,
        value: asterion_core::ExprId,
        node: NodeId,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        match self.answering.types {
            Some(types) if types.failure.is_some() => {
                let ty = self.answer_ty(types, node)?;
                Ok(self.created("Ok", ty, value))
            }
            Some(_) | None => Ok(value),
        }
    }

    pub(super) fn created(
        &mut self,
        variant: &str,
        ty: asterion_core::Ty,
        value: asterion_core::ExprId,
    ) -> asterion_core::ExprId {
        self.expressions.alloc(Expr::Create {
            ty,
            variant: Some(variant.to_owned()),
            fields: [Field {
                name: data::field_name(0),
                value,
            }]
            .into(),
        })
    }

    /// The type that the handler gives: `Result[answer, error]`.
    pub(super) fn answer_ty(
        &mut self,
        types: Types,
        node: NodeId,
    ) -> Result<asterion_core::Ty, ErrorReported> {
        let answer = self.ty(Some(types.answer), node)?;
        let error = match types.failure {
            Some(failure) => self.error_ty(failure, node)?,
            None => asterion_core::Ty::Never,
        };
        self.result_ty(answer, error, node)
    }

    /// The type that the handler of the clause around the code gives, for an operation that can fail.
    pub(super) fn type_of_answer(
        &mut self,
        node: NodeId,
    ) -> Result<asterion_core::Ty, ErrorReported> {
        match self.answering.types {
            Some(types) => self.answer_ty(types, node),
            None => Err(self.broken(node, "there is no clause around this")),
        }
    }

    /// The type `X` of the effect `Fail[X]`.
    pub(super) fn error_ty(
        &mut self,
        failure: TyId,
        node: NodeId,
    ) -> Result<asterion_core::Ty, ErrorReported> {
        let error = if let Ty::Effect(_, arguments) = self.code.checked.types.get(failure) {
            arguments.first().copied()
        } else {
            None
        };
        self.ty(error, node)
    }

    pub(super) fn result_ty(
        &mut self,
        ok: asterion_core::Ty,
        error: asterion_core::Ty,
        node: NodeId,
    ) -> Result<asterion_core::Ty, ErrorReported> {
        let result = self.code.context.result();
        let result = result.ok_or_else(|| self.broken(node, "there is no `Result`"))?;
        Ok(asterion_core::Ty::Named {
            id: result,
            name: self.code.project.text(result.name),
            arguments: [ok, error].into(),
        })
    }

    /// Runs `lower` for code whose failure is caught as the `Result` of the operation.
    pub(super) fn caught(
        &mut self,
        types: Types,
        lower: impl FnOnce(&mut Self) -> Result<asterion_core::ExprId, ErrorReported>,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let Some(effect) = types.failure else {
            return lower(self);
        };
        let ty = self.ty(Some(effect), NodeId::ROOT)?;
        let handler = self.variable("handler".to_owned(), ty);
        self.handlers.push(Handler {
            effect,
            variable: handler,
        });
        let value = lower(self);
        self.handlers.pop();
        let value = value?;
        Ok(self.expressions.alloc(Expr::Try { handler, value }))
    }
}
