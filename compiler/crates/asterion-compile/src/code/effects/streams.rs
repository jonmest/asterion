//! `for` through a stream (EXP-60), which the loop closes however it ends (EXP-61).
//!
//! ```text
//! {
//!   let mut source = items
//!   let mut is_open = true
//!   defer if is_open { close(source) }              // a failure of it ends here
//!   loop {
//!     let item = match next(source) {
//!       Same(item) => item
//!       Item(item, rest) => { source = rest; item }
//!       Later(_, rest) => { source = rest; continue }
//!       After(over, rest) => { source = rest; close(over); continue }
//!       _ => break
//!     }
//!     body
//!   }
//!   { defer { is_open = false; close(source) } }    // a failure of it goes on
//! }
//! ```
//!
//! `source` is always the stream that has to be closed, so each one is closed once, also if closing it fails. The
//! first `defer` only matters if a failure, a panic, or a cancelled task ends the loop. A `return` in the body keeps
//! its value, ends the loop, and returns after `close`, so that a failure of `close` goes on then as well. Both are
//! deferred code, because a task that is cancelled while it closes a stream does so to the end.
//!
//! A channel stays the same, and its next value is an `Option`.

use asterion_check::Use;
use asterion_core::{
    Arm, Expr, ExprId, Field, FieldPattern, Holds, Literal, LoopId, Pattern, PatternId, Step,
    Stopped, Ty, Variable, VariableId,
};
use asterion_diag::ErrorReported;
use asterion_resolve::Primitive;
use asterion_span::NodeId;
use asterion_spec::library;

use crate::code::data;
use crate::code::loops::For;
use crate::code::lowering::Lowering;

/// A loop through a stream around the code, in the same function or closure.
pub(crate) struct Around {
    id: LoopId,
    returned: Vec<Returned>,
}

/// A `return` in a loop through a stream.
struct Returned {
    /// The variable that keeps the value as an `Option`.
    variable: VariableId,
    /// The type of the value.
    ty: Ty,
}

/// What a loop through a stream needs for each step.
#[derive(Clone, Copy)]
struct Source<'uses> {
    /// The stream that goes on, and has to be closed.
    variable: VariableId,
    next: &'uses Use,
    close: &'uses Use,
    parts: For,
}

impl Lowering<'_, '_> {
    // [EXP-60], [EXP-61]
    pub(crate) fn for_source(&mut self, next: &Use, parts: For) -> Result<Expr, ErrorReported> {
        let node = self.node(parts.id);
        let ty = self.ty_of(parts.items)?;
        let items = self.without_question(parts.items)?;
        let close = self.code.checked.closing.get(&parts.id).copied();
        let close = close.ok_or_else(|| self.broken(node, "nothing closes a stream"))?;
        let close = Use {
            item: close,
            ..next.clone()
        };
        let source = Source {
            variable: self.mutable("source", ty),
            next,
            close: &close,
            parts,
        };
        let is_open = self.mutable("is_open", Ty::Bool);
        let mut returned = Vec::new();
        let repeated = self.loop_(|this, _| {
            let id = this.loops.last().copied();
            let id = id.ok_or_else(|| this.broken(node, "there is no loop here"))?;
            this.streams.push(Around {
                id,
                returned: Vec::new(),
            });
            let item = this.pattern(parts.pattern);
            let body = this.expr(parts.body);
            returned.extend(this.streams.pop().into_iter().flat_map(|it| it.returned));
            this.round(source, id, item?, body?)
        })?;
        let yes = self.expressions.alloc(Expr::Literal(Literal::Bool(true)));
        let mut steps = vec![self.keep(source.variable, items), self.keep(is_open, yes)];
        for Returned { variable, .. } in &returned {
            let ty = self.variables[*variable].ty.clone();
            let nothing = self.option_with(ty, None);
            steps.push(self.keep(*variable, nothing));
        }
        let ending = self.ask_source(&close, source.variable, parts)?;
        let ending = self.if_open(is_open, ending);
        steps.push(self.deferred(ending, Stopped::Ends));
        let closing = self.ask_source(&close, source.variable, parts)?;
        let closing = self.once(is_open, closing);
        let closing = self.deferred(closing, Stopped::GoesOn);
        let closed = self.after(vec![closing], Expr::Literal(Literal::Unit));
        steps.extend([repeated, closed].map(|step| {
            let step = self.expressions.alloc(step);
            self.without_value(step)
        }));
        for returned in returned {
            let returns = self.return_kept(returned)?;
            steps.push(self.without_value(returns));
        }
        Ok(self.after(steps, Expr::Literal(Literal::Unit)))
    }

    /// One round: the next value, or something else that the source does before it, and the body.
    fn round(
        &mut self,
        source: Source<'_>,
        id: LoopId,
        item: PatternId,
        body: ExprId,
    ) -> Result<Expr, ErrorReported> {
        let end = self.expressions.alloc(Expr::Break(id));
        let asked = self.ask_source(source.next, source.variable, source.parts)?;
        let step = self.code.checked.rounds.get(&source.parts.id).copied();
        let Ty::Named {
            id: step,
            arguments,
            ..
        } = self.ty(step, self.node(source.parts.id))?
        else {
            return Err(self.broken(self.node(source.parts.id), "a step has another type"));
        };
        if self.code.context.option() == Some(step) {
            let fits = Arm {
                pattern: self.some(item),
                condition: None,
                value: body,
            };
            return Ok(self.or_else(asked, fits, end));
        }
        let Some(of_item) = arguments.first() else {
            return Err(self.broken(self.node(source.parts.id), "a step has no value"));
        };
        let arms = self.arms_of_step(source, id, of_item, end)?;
        let found = self.expressions.alloc(Expr::Match { value: asked, arms });
        let step = Step {
            pattern: item,
            value: found,
        };
        Ok(Expr::Block {
            steps: [step].into(),
            value: body,
        })
    }

    /// What each variant of a step does. The first two have a value, and the others start the loop again or end it.
    fn arms_of_step(
        &mut self,
        source: Source<'_>,
        id: LoopId,
        of_item: &Ty,
        end: ExprId,
    ) -> Result<Box<[Arm]>, ErrorReported> {
        let of_stream = self.variables[source.variable].ty.clone();
        let variable = |this: &mut Self, name: &str, ty: &Ty| {
            let variable = this.variable(name.to_owned(), ty.clone());
            let pattern = this.patterns.alloc(Pattern::Variable(variable, None));
            let value = this.expressions.alloc(Expr::Variable(variable));
            (pattern, value, variable)
        };
        let (same, same_value, _) = variable(self, "item", of_item);
        let (item, item_value, _) = variable(self, "item", of_item);
        let (item_rest, item_rest_value, _) = variable(self, "rest", &of_stream);
        let (later_rest, later_rest_value, _) = variable(self, "rest", &of_stream);
        let (over, _, over_variable) = variable(self, "over", &of_stream);
        let (after_rest, after_rest_value, _) = variable(self, "rest", &of_stream);
        let close = self.ask_source(source.close, over_variable, source.parts)?;
        let close = self.without_value(close);
        let goes_on = |this: &mut Self, rest: ExprId, then: Option<Step>, value: ExprId| {
            let kept = this.assigned(source.variable, rest);
            let steps = [kept].into_iter().chain(then).collect();
            this.expressions.alloc(Expr::Block { steps, value })
        };
        let item_after = goes_on(self, item_rest_value, None, item_value);
        let again = self.expressions.alloc(Expr::Continue(id));
        let later_after = goes_on(self, later_rest_value, None, again);
        let again = self.expressions.alloc(Expr::Continue(id));
        let after_after = goes_on(self, after_rest_value, Some(close), again);
        let [any, opened] = [(); 2].map(|()| self.patterns.alloc(Pattern::Any));
        let arms = [
            (self.variant(library::step::SAME, &[same]), same_value),
            (
                self.variant(library::step::ITEM, &[item, item_rest]),
                item_after,
            ),
            (
                self.variant(library::step::LATER, &[opened, later_rest]),
                later_after,
            ),
            (
                self.variant(library::step::AFTER, &[over, after_rest]),
                after_after,
            ),
            (any, end),
        ];
        let arms = arms.map(|(pattern, value)| Arm {
            pattern,
            condition: None,
            value,
        });
        Ok(arms.into())
    }

    /// The pattern `name(fields)`.
    fn variant(&mut self, name: &str, fields: &[PatternId]) -> PatternId {
        let fields = fields.iter().enumerate();
        let fields = fields.map(|(position, pattern)| FieldPattern {
            name: data::field_name(position),
            pattern: *pattern,
        });
        self.patterns.alloc(Pattern::Fields {
            variant: Some(name.to_owned()),
            fields: fields.collect(),
        })
    }

    fn mutable(&mut self, name: &str, ty: Ty) -> VariableId {
        self.variables.alloc(Variable {
            name: name.to_owned(),
            ty,
            is_mutable: true,
            holds: Holds::Value,
        })
    }

    fn assigned(&mut self, variable: VariableId, value: ExprId) -> Step {
        let assigned = self.expressions.alloc(Expr::Assign { variable, value });
        self.without_value(assigned)
    }

    /// `value` if the variable `is_open` still says so.
    fn if_open(&mut self, is_open: VariableId, value: ExprId) -> ExprId {
        let is_open = self.expressions.alloc(Expr::Variable(is_open));
        let nothing = self.expressions.alloc(Expr::Literal(Literal::Unit));
        let chosen = self.choice(is_open, value, nothing);
        self.expressions.alloc(chosen)
    }

    /// `value`, before which the variable `is_open` says that nothing is open any more.
    fn once(&mut self, is_open: VariableId, value: ExprId) -> ExprId {
        let no = self.expressions.alloc(Expr::Literal(Literal::Bool(false)));
        let steps = [self.assigned(is_open, no)].into();
        self.expressions.alloc(Expr::Block { steps, value })
    }

    fn deferred(&mut self, value: ExprId, stopped: Stopped) -> Step {
        let value = self.expressions.alloc(Expr::Defer { value, stopped });
        self.without_value(value)
    }

    /// Calls a function of a source with the effects of the loop.
    fn ask_source(
        &mut self,
        function: &Use,
        source: VariableId,
        parts: For,
    ) -> Result<ExprId, ErrorReported> {
        let effects = self.effects(parts.id)?;
        self.ask(function, &[source], effects, self.node(parts.id))
    }

    /// What a loop goes through, without the `?` that belongs to the loop: one that changes nothing
    /// about the type.
    fn without_question(
        &mut self,
        items: asterion_resolve::ExprId,
    ) -> Result<ExprId, ErrorReported> {
        let expressions = &self.code.checked.expressions;
        if let asterion_resolve::Expr::Question(value) = self.code.body.expressions[items].content
            && expressions.get(&value) == expressions.get(&items)
        {
            return self.expr(value);
        }
        self.expr(items)
    }

    /// `return value`. In a loop through a stream, the value is kept until the loop has closed the
    /// stream.
    // [EXP-22], [EXP-61]
    pub(crate) fn return_(
        &mut self,
        value: Option<asterion_resolve::ExprId>,
    ) -> Result<Expr, ErrorReported> {
        let ty = match value {
            Some(value) => self.code.ty(value),
            None => Some(&asterion_check::Ty::Primitive(Primitive::Unit)),
        };
        let never_ends = matches!(ty, Some(asterion_check::Ty::Primitive(Primitive::Never)));
        let ty = match value {
            Some(value) if !self.streams.is_empty() && !never_ends => self.ty_of(value)?,
            Some(_) | None => Ty::Unit,
        };
        let value = self.optional(value)?;
        if never_ends {
            return Ok(Expr::Return(value));
        }
        let ty = self.answering.outcome_or(ty);
        let value = self.left_with("Ok", value);
        self.return_from_loop(value, ty)
    }

    /// `stop value` before the end of a clause, whose code is a closure then.
    // [EFF-13]
    pub(crate) fn stop(
        &mut self,
        value: Option<asterion_resolve::ExprId>,
    ) -> Result<Expr, ErrorReported> {
        let ty = value.and_then(|value| self.code.ty(value));
        let never_ends = matches!(ty, Some(asterion_check::Ty::Primitive(Primitive::Never)));
        let value = self.stopped(value)?;
        if never_ends && !self.answering.keeps_failures() {
            return Ok(Expr::Return(value));
        }
        let ty = match self.answering.whole() {
            Some(whole) => self.ty(Some(whole), NodeId::ROOT)?,
            None => Ty::Unit,
        };
        let ty = self.answering.outcome_or(ty);
        let value = self.left_with("Err", value);
        self.return_from_loop(value, ty)
    }

    fn return_from_loop(&mut self, value: ExprId, ty: Ty) -> Result<Expr, ErrorReported> {
        let Some(around) = self.streams.last() else {
            return Ok(Expr::Return(value));
        };
        let id = around.id;
        let option = self.code.context.option();
        let option = option.ok_or_else(|| self.broken(NodeId::ROOT, "there is no `Option`"))?;
        let option = Ty::Named {
            id: option,
            name: self.code.project.text(option.name),
            arguments: [ty.clone()].into(),
        };
        let variable = self.mutable("returned", option.clone());
        if let Some(around) = self.streams.last_mut() {
            around.returned.push(Returned { variable, ty });
        }
        let value = self.option_with(option, Some(value));
        let kept = self.assigned(variable, value);
        Ok(self.after(vec![kept], Expr::Break(id)))
    }

    /// Returns the value in a variable, if a `return` in the loop before this kept one.
    fn return_kept(
        &mut self,
        Returned { variable, ty }: Returned,
    ) -> Result<ExprId, ErrorReported> {
        let value = self.variable("value".to_owned(), ty.clone());
        let found = self.patterns.alloc(Pattern::Variable(value, None));
        let given = self.expressions.alloc(Expr::Variable(value));
        let returned = self.return_from_loop(given, ty)?;
        let fits = Arm {
            pattern: self.some(found),
            condition: None,
            value: self.expressions.alloc(returned),
        };
        let kept = self.expressions.alloc(Expr::Variable(variable));
        let nothing = self.expressions.alloc(Expr::Literal(Literal::Unit));
        let returned = self.or_else(kept, fits, nothing);
        Ok(self.expressions.alloc(returned))
    }

    /// `Some(value)` or `None` of the type `ty`.
    fn option_with(&mut self, ty: Ty, value: Option<ExprId>) -> ExprId {
        let variant = if value.is_some() { "Some" } else { "None" };
        let field = value.map(|value| Field {
            name: data::field_name(0),
            value,
        });
        self.expressions.alloc(Expr::Create {
            ty,
            variant: Some(variant.to_owned()),
            fields: field.into_iter().collect(),
        })
    }

    /// A step whose value nobody needs.
    fn without_value(&mut self, value: ExprId) -> Step {
        Step {
            pattern: self.patterns.alloc(Pattern::Any),
            value,
        }
    }
}
