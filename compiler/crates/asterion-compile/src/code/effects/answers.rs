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
use asterion_core::{Arm, Expr, Field, Literal, Pattern, Step, VariableId};
use asterion_diag::ErrorReported;
use asterion_resolve::{Clause, ExprId, Primitive};
use asterion_span::NodeId;

use crate::code::data;
use crate::code::effects::failures::Parts;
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

/// The types of a clause that answers.
#[derive(Debug, Clone, Copy)]
struct Types {
    /// The type of the result of the operation.
    answer: TyId,
    /// The type of the whole `handle`.
    whole: TyId,
    /// The `Fail` of the operation.
    failure: Option<TyId>,
}

/// The clause whose code is lowered.
#[derive(Debug, Clone, Default)]
pub(crate) struct Answering {
    types: Option<Types>,
    /// The type `Result[answer, whole]` that the code gives if it is a closure and has a `stop`.
    outcome: Option<asterion_core::Ty>,
    /// Whether the code is in such a closure.
    is_apart: bool,
    /// The type `Result[whole, error]` and the `Fail` of what such a `stop` gives, if its value can fail as the
    /// operation can: the closure has the failure of the operation already.
    failing: Option<(asterion_core::Ty, TyId)>,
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

/// Code in a clause.
#[derive(Default)]
struct Inside {
    /// All of it, without the values of its `stop`s.
    code: Vec<ExprId>,
    /// The values of its `stop`s, which belong to the code around the `handle`.
    stopped: Vec<ExprId>,
}

/// How the code of a clause ends.
#[derive(Debug, Default)]
struct Ends {
    values: Vec<(ExprId, End)>,
    has_stop: bool,
}

impl Lowering<'_, '_> {
    /// The code of a clause that answers with its value.
    pub(crate) fn answer(&mut self, clause: &Clause) -> Result<Expr, ErrorReported> {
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

    fn answer_with(&mut self, id: ExprId, types: Types, ends: Ends) -> Result<Expr, ErrorReported> {
        let mut inside = Inside::default();
        self.inside(id, &mut inside);
        let mut stopped = Inside::default();
        for value in &inside.stopped {
            self.inside(*value, &mut stopped);
        }
        let is_end = |id: &ExprId| ends.values.iter().any(|(end, _)| end == id);
        let leaves_early = !stopped.stopped.is_empty()
            || inside
                .code
                .iter()
                .any(|id| self.is_jump(*id) && !is_end(id))
            || stopped.code.iter().any(|id| self.is_jump(*id));
        let at_ends: Vec<_> = ends
            .values
            .iter()
            .flat_map(|(end, _)| self.failing_end(*end))
            .collect();
        let fails_early = inside
            .code
            .iter()
            .any(|id| self.fails(*id, types) && !at_ends.contains(id));
        if leaves_early || fails_early && ends.has_stop {
            return self.early_answer(id, types, &inside);
        }
        if fails_early {
            let jumps = ends.values.iter();
            let jumps = jumps.filter(|(_, end)| matches!(end, End::Value | End::Nothing));
            self.ends.extend(jumps.map(|(id, _)| (*id, End::Value)));
            let caught = self.caught(types, |this| this.expr(id))?;
            return Ok(Expr::Resume(caught));
        }
        self.ends.extend(ends.values);
        let value = self.expr(id)?;
        Ok(self.expressions[value].clone())
    }

    /// Notes each `stop` at the end of a clause that goes on after a `resume`. There is none before the end
    /// (EFF-14).
    pub(crate) fn stops_of(&mut self, id: ExprId) {
        let mut ends = Ends::default();
        self.ends_of(id, &mut ends);
        let stops = ends.values.into_iter().filter(|(id, _)| {
            let content = &self.code.body.expressions[*id].content;
            matches!(content, asterion_resolve::Expr::Stop(_))
        });
        let stops: Vec<_> = stops.collect();
        self.ends.extend(stops);
    }

    /// Finds the values at the end of the code `id`.
    fn ends_of(&self, id: ExprId, ends: &mut Ends) {
        use asterion_resolve::Expr as E;
        match &self.code.body.expressions[id].content {
            E::Block {
                statements,
                value: Some(value),
            } if !self.code.checked.dropped.contains(value) => {
                let is_unit = self.is_primitive(*value, Primitive::Unit);
                let is_open = matches!(
                    self.code.body.expressions[*value].content,
                    E::Block { .. } | E::Tuple(_) | E::Literal(_)
                );
                if !statements.is_empty() && is_unit && !is_open && !self.has_jump(*value) {
                    ends.values.push((*value, End::Done));
                } else {
                    self.ends_of(*value, ends);
                }
            }
            E::Block { .. } => ends.values.push((id, End::Done)),
            E::Return(value) => match value {
                Some(value) => {
                    ends.values.push((id, End::Value));
                    self.ends_of(*value, ends);
                }
                None => ends.values.push((id, End::Nothing)),
            },
            E::Stop(_) => {
                ends.has_stop = true;
                ends.values.push((id, End::Value));
            }
            E::If {
                then,
                otherwise: Some(otherwise),
                ..
            }
            | E::IfLet {
                then,
                otherwise: Some(otherwise),
                ..
            } if self.has_jump(id) => {
                self.ends_of(*then, ends);
                self.ends_of(*otherwise, ends);
            }
            E::Match { arms, .. } if self.has_jump(id) => {
                for arm in arms {
                    self.ends_of(arm.value, ends);
                }
            }
            _ if self.is_primitive(id, Primitive::Never) && self.failing_end(id).is_empty() => {}
            _ => ends.values.push((id, End::Answer)),
        }
    }

    /// Whether a branch of `id` ends with a `return` or `stop`.
    fn has_jump(&self, id: ExprId) -> bool {
        use asterion_resolve::Expr as E;
        match &self.code.body.expressions[id].content {
            E::Return(_) | E::Stop(_) => true,
            E::Block {
                value: Some(value), ..
            } => self.has_jump(*value),
            E::If {
                then,
                otherwise: Some(otherwise),
                ..
            }
            | E::IfLet {
                then,
                otherwise: Some(otherwise),
                ..
            } => self.has_jump(*then) || self.has_jump(*otherwise),
            E::Match { arms, .. } => arms.iter().any(|arm| self.has_jump(arm.value)),
            _ => false,
        }
    }

    fn is_stop(&self, id: ExprId) -> bool {
        matches!(
            self.code.body.expressions[id].content,
            asterion_resolve::Expr::Stop(_)
        )
    }

    fn is_jump(&self, id: ExprId) -> bool {
        use asterion_resolve::Expr as E;
        matches!(
            self.code.body.expressions[id].content,
            E::Return(_) | E::Stop(_)
        )
    }

    /// The code in the clause that runs when it does: without that of closures and of other clauses.
    fn inside(&self, id: ExprId, found: &mut Inside) {
        use asterion_resolve::Expr as E;
        found.code.push(id);
        match &self.code.body.expressions[id].content {
            E::Closure(_) => {}
            E::Stop(value) => found.stopped.extend(value),
            E::Handle {
                value, on_return, ..
            } => {
                self.inside(*value, found);
                if let Some(clause) = on_return {
                    self.inside(clause.value, found);
                }
            }
            _ => {
                for part in asterion_check::parts(self.code.body, id) {
                    self.inside(part, found);
                }
            }
        }
    }

    /// Whether an expression itself fails as the operation of the clause can.
    fn fails(&self, id: ExprId, types: Types) -> bool {
        let Some(failure) = types.failure else {
            return false;
        };
        let checked = self.code.checked;
        let row = checked.effects.get(&id).map(|row| checked.types.get(*row));
        let has_it = matches!(row, Some(Ty::Row(row)) if row.effects.contains(&failure));
        has_it && checked.caught.get(&id) != Some(&failure)
    }

    /// The expressions at the end of a clause whose failure is a part of the answer there: `?` and the call before
    /// it, or `Fail.raise`.
    fn failing_end(&self, id: ExprId) -> Vec<ExprId> {
        use asterion_resolve::Expr as E;
        let Some(types) = self.answering.types else {
            return Vec::new();
        };
        match &self.code.body.expressions[id].content {
            E::Question(value) if self.fails(id, types) || self.fails(*value, types) => {
                vec![id, *value]
            }
            E::Call { .. } if self.raised(id).is_some() && self.fails(id, types) => vec![id],
            E::Block {
                statements,
                value: Some(value),
            } if statements.is_empty() => self.failing_end(*value),
            E::If {
                then,
                otherwise: Some(otherwise),
                ..
            }
            | E::IfLet {
                then,
                otherwise: Some(otherwise),
                ..
            } => [*then, *otherwise]
                .iter()
                .flat_map(|branch| self.failing_end_of_branch(*branch))
                .collect(),
            E::Match { arms, .. } => arms
                .iter()
                .flat_map(|arm| self.failing_end_of_branch(arm.value))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn failing_end_of_branch(&self, id: ExprId) -> Vec<ExprId> {
        if let asterion_resolve::Expr::Block {
            value: Some(value), ..
        } = &self.code.body.expressions[id].content
        {
            return self.failing_end_of_branch(*value);
        }
        self.failing_end(id)
    }

    /// The failure in `Fail.raise(failure)`.
    fn raised(&self, id: ExprId) -> Option<ExprId> {
        let expressions = &self.code.body.expressions;
        if let asterion_resolve::Expr::Call {
            function,
            arguments,
        } = &expressions[id].content
            && let asterion_resolve::Expr::Operation { effect, .. } = expressions[*function].content
            && Some(effect) == self.code.context.fail()
            && let [failure] = &arguments[..]
        {
            return Some(failure.value);
        }
        None
    }

    fn is_primitive(&self, id: ExprId, primitive: Primitive) -> bool {
        matches!(self.code.ty(id), Some(Ty::Primitive(ty)) if *ty == primitive)
    }

    /// An expression at the end of a clause.
    pub(crate) fn at_end(
        &mut self,
        id: ExprId,
        end: End,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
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
                let steps = match &self.expressions[value] {
                    Expr::Block { steps, value } if unit(value) => steps.clone(),
                    _ if unit(&value) => Box::default(),
                    _ => {
                        let pattern = self.patterns.alloc(Pattern::Any);
                        [Step { pattern, value }].into()
                    }
                };
                let unit = self.optional(None)?;
                let unit = self.succeeded(unit, self.node(id))?;
                let value = self.expressions.alloc(Expr::Resume(unit));
                if steps.is_empty() {
                    return Ok(value);
                }
                Ok(self.expressions.alloc(Expr::Block { steps, value }))
            }
        }
    }

    /// The value of an expression as the handler gives it: a `Result` if the operation can fail.
    fn result_of(&mut self, id: ExprId) -> Result<asterion_core::ExprId, ErrorReported> {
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
            self.ends.push((end, End::Result));
        }
        self.expr(id)
    }

    /// The values at the ends of the branches of `id`.
    fn branches_of(&self, id: ExprId) -> Vec<ExprId> {
        use asterion_resolve::Expr as E;
        match &self.code.body.expressions[id].content {
            E::Block {
                value: Some(value), ..
            } => vec![*value],
            E::If {
                then,
                otherwise: Some(otherwise),
                ..
            }
            | E::IfLet {
                then,
                otherwise: Some(otherwise),
                ..
            } => {
                let mut ends = self.last_of(*then);
                ends.extend(self.last_of(*otherwise));
                ends
            }
            E::Match { arms, .. } => arms
                .iter()
                .flat_map(|arm| self.last_of(arm.value))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn last_of(&self, id: ExprId) -> Vec<ExprId> {
        match &self.code.body.expressions[id].content {
            asterion_resolve::Expr::Block {
                value: Some(value), ..
            } => self.last_of(*value),
            _ => vec![id],
        }
    }

    /// `Ok(value)` if the operation can fail, and otherwise `value`.
    fn succeeded(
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

    fn created(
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
    fn answer_ty(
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

    /// The type `X` of the effect `Fail[X]`.
    fn error_ty(
        &mut self,
        failure: TyId,
        node: NodeId,
    ) -> Result<asterion_core::Ty, ErrorReported> {
        let error = match self.code.checked.types.get(failure) {
            Ty::Effect(_, arguments) => arguments.first().copied(),
            _ => None,
        };
        self.ty(error, node)
    }

    fn result_ty(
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
    fn caught(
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

    /// The code of a clause that something leaves before its end, as a closure that is called at once.
    fn early_answer(
        &mut self,
        id: ExprId,
        types: Types,
        inside: &Inside,
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let has_stop = inside.code.iter().any(|id| {
            let content = &self.code.body.expressions[*id].content;
            matches!(content, asterion_resolve::Expr::Stop(_))
        });
        let is_never = matches!(
            self.code.checked.types.get(types.answer),
            Ty::Primitive(Primitive::Never)
        );
        let (mut row, mut of_stops) = (Vec::new(), Vec::new());
        self.row_of(id, &mut row);
        for value in &inside.stopped {
            self.row_of(*value, &mut of_stops);
        }
        let own = types.failure.filter(|failure| row.contains(failure));
        let failing = own.filter(|failure| of_stops.contains(failure));
        let answer = self.ty(Some(types.answer), node)?;
        let mut whole = self.ty(Some(types.whole), node)?;
        if let Some(failure) = failing {
            let error = self.error_ty(failure, node)?;
            whole = self.result_ty(whole, error, node)?;
            self.answering.failing = Some((whole.clone(), failure));
        }
        let outcome = if has_stop && !is_never {
            Some(self.result_ty(answer.clone(), whole.clone(), node)?)
        } else {
            None
        };
        for effect in of_stops {
            if !row.contains(&effect) {
                row.push(effect);
            }
        }
        let code = self.code_of_clause(id, outcome.clone())?;
        let given = match &outcome {
            Some(outcome) => outcome.clone(),
            None if is_never => whole.clone(),
            None => answer.clone(),
        };
        let call = |this: &mut Self| this.called_at_once(code, given, &row, node);
        let ty = outcome.map(|ty| (ty, answer, whole, failing));
        if is_never {
            let value = call(self)?;
            return Ok(self.expressions[value].clone());
        }
        if own.is_none() {
            let value = call(self)?;
            let Some((_, answer, whole, _)) = ty else {
                let value = self.succeeded(value, node)?;
                return Ok(Expr::Resume(value));
            };
            return self.outcome(value, (answer, whole, None), node);
        }
        let caught = self.caught(types, call)?;
        let Some((outcome, answer, whole, failing)) = ty else {
            return Ok(Expr::Resume(caught));
        };
        let (ok, inner) = self.case_of("Ok", outcome);
        let value = self.outcome(inner, (answer, whole, failing), node)?;
        let value = self.expressions.alloc(value);
        let error = match own {
            Some(failure) => self.error_ty(failure, node)?,
            None => asterion_core::Ty::Never,
        };
        let (err, error) = self.case_of("Err", error);
        let ty = self.answer_ty(types, node)?;
        let error = self.created("Err", ty, error);
        let error = self.expressions.alloc(Expr::Resume(error));
        Ok(Expr::Match {
            value: caught,
            arms: [arm(ok, value), arm(err, error)].into(),
        })
    }

    /// Calls a closure with the code `value` and the effects `row`, which gives a value of the type `given`. It is in a
    /// variable first, because the code of a closure whose every way out is a `return` does not say its type.
    fn called_at_once(
        &mut self,
        value: asterion_core::ExprId,
        given: asterion_core::Ty,
        row: &[TyId],
        node: NodeId,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let effects = self.handled(row, node)?;
        let closure = self.expressions.alloc(Expr::Closure {
            parameters: Box::default(),
            effects: effects.row.clone(),
            value,
        });
        let ty = asterion_core::Ty::Function {
            parameters: Box::default(),
            result: Box::new(given),
            effects: Box::new(effects.row.clone()),
        };
        let variable = self.variable("answer".to_owned(), ty);
        let steps = vec![self.keep(variable, closure)];
        let function = self.expressions.alloc(Expr::Variable(variable));
        let call = Expr::Apply {
            function,
            arguments: Box::default(),
            effects,
        };
        let value = self.after(steps, call);
        Ok(self.expressions.alloc(value))
    }

    /// The answer or the value of a `stop` in what the code of a clause gives.
    fn outcome(
        &mut self,
        value: asterion_core::ExprId,
        (answer, whole, failing): (asterion_core::Ty, asterion_core::Ty, Option<TyId>),
        node: NodeId,
    ) -> Result<Expr, ErrorReported> {
        let (ok, answer) = self.case_of("Ok", answer);
        let answer = self.succeeded(answer, node)?;
        let answer = self.expressions.alloc(Expr::Resume(answer));
        let (stopped, mut whole) = self.case_of("Err", whole);
        if let (Some(types), Some(failure)) = (self.answering.types, failing)
            && let Ty::Effect(_, arguments) = self.code.checked.types.get(failure)
            && let [error] = arguments[..]
        {
            // The `stop` failed, and not the operation.
            let ok = types.whole;
            let effects = self.handled(&[failure], node)?;
            let failed = self.unwrap(whole, Parts { ok, error }, effects, node)?;
            whole = self.expressions.alloc(failed);
        }
        Ok(Expr::Match {
            value,
            arms: [arm(ok, answer), arm(stopped, whole)].into(),
        })
    }

    fn case_of(
        &mut self,
        variant: &str,
        ty: asterion_core::Ty,
    ) -> (asterion_core::PatternId, asterion_core::ExprId) {
        let variable: VariableId = self.variable("value".to_owned(), ty);
        let pattern = self.pattern_for(variant, variable);
        let value = self.expressions.alloc(Expr::Variable(variable));
        (pattern, value)
    }

    /// The code of a closure for a clause. A closure uses the handlers of the place where it is called
    /// (EFF-30).
    fn code_of_clause(
        &mut self,
        id: ExprId,
        outcome: Option<asterion_core::Ty>,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let handlers = mem::take(&mut self.handlers);
        let streams = mem::take(&mut self.streams);
        self.answering.outcome = outcome;
        self.answering.is_apart = true;
        let value = self.expr(id);
        let value = value.map(|value| {
            if self.is_primitive(id, Primitive::Never) {
                value
            } else {
                self.left_with("Ok", value)
            }
        });
        self.answering.outcome = None;
        self.answering.is_apart = false;
        self.handlers = handlers;
        self.streams = streams;
        value
    }

    /// The value of a `stop`. It belongs to the code around the `handle`, so no handler in the clause gets what it
    /// does.
    // [EFF-13]
    pub(crate) fn stopped(
        &mut self,
        value: Option<ExprId>,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        if !self.answering.is_apart {
            return self.optional(value);
        }
        let handlers = mem::take(&mut self.handlers);
        let found = match self.answering.failing.clone() {
            None => self.optional(value),
            Some((ty, failure)) => self.kept_stop(value, ty, failure),
        };
        self.handlers = handlers;
        found
    }

    /// The value of a `stop` as a `Result`, so that its failure is not one of the operation.
    fn kept_stop(
        &mut self,
        value: Option<ExprId>,
        ty: asterion_core::Ty,
        failure: TyId,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let mut row = Vec::new();
        if let Some(value) = value {
            self.row_of(value, &mut row);
        }
        if row.contains(&failure) {
            let types = self.answering.types.map(|types| Types {
                failure: Some(failure),
                ..types
            });
            let Some(types) = types else {
                return self.optional(value);
            };
            return self.caught(types, |this| this.optional(value));
        }
        let value = self.optional(value)?;
        Ok(self.created("Ok", ty, value))
    }

    /// What a `return` or `stop` in a clause leaves the closure of that clause with.
    pub(crate) fn left_with(
        &mut self,
        variant: &str,
        value: asterion_core::ExprId,
    ) -> asterion_core::ExprId {
        match self.answering.outcome.clone() {
            Some(outcome) => self.created(variant, outcome, value),
            None => value,
        }
    }

    /// The effects of the code in a clause, without those that it handles itself.
    fn row_of(&self, id: ExprId, row: &mut Vec<TyId>) {
        let checked = self.code.checked;
        if let Some(effects) = checked.effects.get(&id)
            && let Ty::Row(effects) = checked.types.get(*effects)
        {
            let caught = checked.caught.get(&id);
            for effect in &effects.effects {
                if Some(effect) != caught && !row.contains(effect) {
                    row.push(*effect);
                }
            }
        }
        let asterion_resolve::Expr::Handle {
            value,
            clauses,
            on_return,
        } = &self.code.body.expressions[id].content
        else {
            if !matches!(
                self.code.body.expressions[id].content,
                asterion_resolve::Expr::Closure(_) | asterion_resolve::Expr::Stop(_)
            ) {
                for part in asterion_check::parts(self.code.body, id) {
                    self.row_of(part, row);
                }
            }
            return;
        };
        let mut inner = Vec::new();
        self.row_of(*value, &mut inner);
        let handled = checked.handled.get(&id);
        inner.retain(|effect| !handled.is_some_and(|handled| handled.contains(effect)));
        for clause in clauses {
            let mut of_clause = Vec::new();
            self.row_of(clause.value, &mut of_clause);
            let own = checked.handled.get(&clause.value);
            let own = own.and_then(|types| types.get(2)).copied();
            inner.extend(of_clause.into_iter().filter(|effect| Some(*effect) != own));
        }
        if let Some(clause) = on_return {
            self.row_of(clause.value, &mut inner);
        }
        for effect in inner {
            if !row.contains(&effect) {
                row.push(effect);
            }
        }
    }
}

fn arm(pattern: asterion_core::PatternId, value: asterion_core::ExprId) -> Arm {
    Arm {
        pattern,
        condition: None,
        value,
    }
}
