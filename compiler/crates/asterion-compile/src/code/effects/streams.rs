//! `for` through a stream (EXP-60), which the loop closes however it ends (EXP-61).
//!
//! ```text
//! {
//!   let source = items
//!   defer close(source)          // a failure of it ends here
//!   loop { match next(source) { Some(item) => body, _ => break } }
//!   { defer close(source) }      // a failure of it goes on
//! }
//! ```
//!
//! Closing twice does nothing, so the `defer` only matters if a failure, a panic, or a cancelled task
//! ends the loop. A `return` in the body keeps its value, ends the loop, and returns after `close`,
//! so that a failure of `close` goes on then as well. Both are deferred code, because a task that is
//! cancelled while it closes a stream does so to the end.

use asterion_check::Use;
use asterion_core::{
    Arm, Expr, ExprId, Field, Holds, Literal, LoopId, Pattern, Step, Stopped, Ty, Variable,
    VariableId,
};
use asterion_diag::ErrorReported;
use asterion_resolve::Primitive;

use crate::code::data;
use crate::code::loops::For;
use crate::code::lowering::Lowering;

/// A loop through a stream around the code, in the same function or closure.
pub(crate) struct Around {
    id: LoopId,
    /// The type of the next value, which is an `Option`.
    option: Ty,
    returned: Vec<Returned>,
}

/// A `return` in a loop through a stream.
struct Returned {
    /// The variable that keeps the value as an `Option`.
    variable: VariableId,
    /// The type of the value.
    ty: Ty,
}

impl Lowering<'_, '_> {
    // [EXP-60], [EXP-61]
    pub(crate) fn for_source(&mut self, next: &Use, parts: For) -> Result<Expr, ErrorReported> {
        let node = self.node(parts.id);
        let ty = self.ty_of(parts.items)?;
        let items = self.without_question(parts.items)?;
        let source = self.variable("source".to_owned(), ty);
        let asked = self.ask_source(next, source, parts)?;
        let option = self.code.checked.rounds.get(&parts.id).copied();
        let option = self.ty(option, node)?;
        let mut returned = Vec::new();
        let repeated = self.loop_(|this, end| {
            let id = this.loops.last().copied();
            let id = id.ok_or_else(|| this.broken(node, "there is no loop here"))?;
            this.streams.push(Around {
                id,
                option,
                returned: Vec::new(),
            });
            let item = this.pattern(parts.pattern);
            let body = this.expr(parts.body);
            returned.extend(this.streams.pop().into_iter().flat_map(|it| it.returned));
            let fits = Arm {
                pattern: this.some(item?),
                condition: None,
                value: body?,
            };
            Ok(this.or_else(asked, fits, end))
        })?;
        let close = self.code.checked.closing.get(&parts.id).copied();
        let close = close.ok_or_else(|| self.broken(node, "nothing closes a stream"))?;
        let close = Use {
            item: close,
            ..next.clone()
        };
        let mut steps = vec![self.keep(source, items)];
        for Returned { variable, .. } in &returned {
            let ty = self.variables[*variable].ty.clone();
            let nothing = self.option_with(ty, None);
            steps.push(self.keep(*variable, nothing));
        }
        let ending = self.ask_source(&close, source, parts)?;
        let ending = self.deferred(ending, Stopped::Ends);
        let closing = self.ask_source(&close, source, parts)?;
        let closing = self.deferred(closing, Stopped::GoesOn);
        let closed = self.after(vec![closing], Expr::Literal(Literal::Unit));
        let repeated = [repeated, closed].map(|step| {
            let step = self.expressions.alloc(step);
            self.without_value(step)
        });
        steps.push(ending);
        steps.extend(repeated);
        for returned in returned {
            let returns = self.return_kept(returned);
            steps.push(self.without_value(returns));
        }
        Ok(self.after(steps, Expr::Literal(Literal::Unit)))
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
        Ok(self.return_from_loop(value, ty))
    }

    fn return_from_loop(&mut self, value: ExprId, ty: Ty) -> Expr {
        let Some(around) = self.streams.last() else {
            return Expr::Return(value);
        };
        let id = around.id;
        let option = with_argument(&around.option, ty.clone());
        let variable = self.variables.alloc(Variable {
            name: "returned".to_owned(),
            ty: option.clone(),
            is_mutable: true,
            holds: Holds::Value,
        });
        if let Some(around) = self.streams.last_mut() {
            around.returned.push(Returned { variable, ty });
        }
        let value = self.option_with(option, Some(value));
        let kept = self.expressions.alloc(Expr::Assign { variable, value });
        let kept = self.without_value(kept);
        self.after(vec![kept], Expr::Break(id))
    }

    /// Returns the value in a variable, if a `return` in the loop before this kept one.
    fn return_kept(&mut self, Returned { variable, ty }: Returned) -> ExprId {
        let value = self.variable("value".to_owned(), ty.clone());
        let found = self.patterns.alloc(Pattern::Variable(value, None));
        let given = self.expressions.alloc(Expr::Variable(value));
        let returned = self.return_from_loop(given, ty);
        let fits = Arm {
            pattern: self.some(found),
            condition: None,
            value: self.expressions.alloc(returned),
        };
        let kept = self.expressions.alloc(Expr::Variable(variable));
        let nothing = self.expressions.alloc(Expr::Literal(Literal::Unit));
        let returned = self.or_else(kept, fits, nothing);
        self.expressions.alloc(returned)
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

/// The type `Option[ty]`, made from an `Option` of another type.
fn with_argument(option: &Ty, ty: Ty) -> Ty {
    let mut option = option.clone();
    if let Ty::Named { arguments, .. } = &mut option {
        *arguments = [ty].into();
    }
    option
}
