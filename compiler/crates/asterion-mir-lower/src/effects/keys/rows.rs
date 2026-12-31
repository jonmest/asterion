//! The handlers of effects that a row variable hides (EFF-30, ARC-12).
//!
//! A `handle` catches only the effects that the type of its code names. The effects of a row
//! variable `E` of a function pass through it, also when `E` stands for the same effect. So the
//! handlers of `E` are kept apart, as JavaScript does with marks: an object of handlers can hold,
//! under a key of its own for each function and row variable, the handlers that `E` stands for.
//! An object of handlers can also end with a link to another one, the *parent*, where a key that it
//! does not hold is looked for.
//!
//! When a function with a row variable starts, it puts the handlers of its variable in front of
//! the handlers that it got, so that they hide those that an outer call of the same function put
//! there. A caller says what they are, under the key `&callee` of the object that it passes: the
//! handlers of its own row variable, if the variable of the function stands for it; otherwise, as
//! when a function is called as a value, they are the handlers that the function got, as on
//! JavaScript, where a new mark is made for such a call.

use std::ptr;

use asterion_abi::{HANDLERS, RuntimeFunction};
use asterion_core::{Body, Effects, Expr, Function as CoreFunction, Ty, Used};
use asterion_span::ItemId;

use crate::code::function::{DirectRow, HandlersMark, Lowering};
use crate::evidence::builder::Builder;
use crate::problem::{Feature, Lowered, Problem};
use crate::types::{self, TypeText};
use asterion_mir::Value;
use asterion_mir::{Class, LocalId, Statement};

/// The key that links an object of handlers to its parent. The runtime library knows it.
const PARENT: &str = "*";

/// The key of the handlers that a caller gives for the row variable of the function it calls.
const CALLEE: &str = "&callee";

/// A key and a value that an object of handlers for a call holds besides its effects.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Marked {
    key: LocalId,
    value: LocalId,
}

impl<'core> Lowering<'_, 'core> {
    /// The handlers for a call with these effects. `marks` say where the function that is called
    /// finds the handlers of its row variable.
    pub(crate) fn handlers_for(
        &mut self,
        effects: &Effects,
        marks: Vec<Marked>,
    ) -> Lowered<LocalId> {
        let row = types::effects_of(&effects.row)?;
        let (hidden, named): (Vec<&Ty>, Vec<&Ty>) = row
            .iter()
            .partition(|effect| matches!(effect, Ty::Parameter(_)));
        let parameter = match hidden.as_slice() {
            [] => None,
            [Ty::Parameter(name)] => Some(name.as_str()),
            [..] => return Err(Problem::NotYet(Feature::HiddenEffects)),
        };
        let known = &self.context.core.known;
        if parameter.is_none()
            && marks.is_empty()
            && effects.handlers.is_empty()
            && self.marked_handlers == HandlersMark::Plain
            && !row.iter().any(|effect| known.never_fails(effect))
        {
            return self.handlers.ok_or(Problem::Broken(
                "a call with effects in a function without them",
            ));
        }
        let mut fields = Vec::new();
        for effect in &named {
            fields.push(self.type_text(effect)?);
            fields.push(self.handler_of(effects, effect)?);
        }
        for mark in marks {
            fields.extend([mark.key, mark.value]);
        }
        if let Some(parameter) = parameter {
            let hidden = self.row_handlers(parameter)?;
            if named.is_empty() && fields.is_empty() {
                return Ok(hidden);
            }
            let key = self.own_mark(parameter)?;
            fields.extend([key, hidden]);
            let parent = if named.is_empty() {
                self.row_handlers(parameter)?
            } else {
                self.own_handlers()?
            };
            let key = self.context.text(PARENT)?;
            let key = self.local_value("key", Class::Number, Value::Static(key))?;
            fields.extend([key, parent]);
        }
        self.local_value(
            "handlers",
            Class::Object,
            Value::New {
                tag: HANDLERS,
                fields,
            },
        )
    }

    /// Where a function that is called finds the handlers of its row variable: those of the row
    /// variable of the caller that it stands for, or, if it stands for other effects, the handlers
    /// that the function gets.
    pub(crate) fn marks_for(
        &mut self,
        used: &Used,
        names: &[String],
        row: &Ty,
    ) -> Lowered<Vec<Marked>> {
        let row = types::effects_of(row)?;
        let mut marks = Vec::new();
        for effect in row {
            let Ty::Parameter(name) = effect else {
                continue;
            };
            let position = names.iter().position(|other| other == name);
            let position =
                position.ok_or(Problem::Broken("a row variable that is not declared"))?;
            let argument = used.types.get(position);
            let argument = argument.ok_or(Problem::Broken("a type argument is missing"))?;
            let value = match types::effects_of(argument)? {
                [Ty::Parameter(own)] => self.row_handlers(own)?,
                _ => continue,
            };
            let key = self.context.text(CALLEE)?;
            let key = self.local_value("key", Class::Number, Value::Static(key))?;
            marks.push(Marked { key, value });
        }
        Ok(marks)
    }

    /// At the start of a function with a row variable: puts the handlers of the variable, which the
    /// caller gave, in front of the handlers that the function got. A function whose only effect is
    /// one row variable keeps the handlers for that variable as they are, without an object around
    /// them.
    pub(crate) fn start_row(&mut self, effects: &Ty) -> Lowered<()> {
        let row = types::effects_of(effects)?;
        let Some(Ty::Parameter(parameter)) =
            row.iter().find(|effect| matches!(effect, Ty::Parameter(_)))
        else {
            return Ok(());
        };
        let got = self.own_handlers()?;
        let callee = self.context.text(CALLEE)?;
        let callee = self.local_value("key", Class::Number, Value::Static(callee))?;
        let given = Value::Runtime(RuntimeFunction::CalleeHandlers, vec![got, callee]);
        let given = self.local_value("hidden", Class::Object, given)?;
        if self.direct_row_allowed && direct_row(self.body)? {
            self.handlers = Some(given);
            self.direct_row = Some(DirectRow {
                parameter: parameter.clone(),
                local: given,
            });
            self.marked_handlers = HandlersMark::Plain;
            return Ok(());
        }
        let key = self.own_mark(parameter)?;
        let parent = self.context.text(PARENT)?;
        let parent = self.local_value("key", Class::Number, Value::Static(parent))?;
        let fields = vec![key, given, parent, got];
        let started = self.local_value(
            "handlers",
            Class::Object,
            Value::New {
                tag: HANDLERS,
                fields,
            },
        )?;
        self.handlers = Some(started);
        self.marked_handlers = HandlersMark::Marked;
        Ok(())
    }

    /// The handlers of a row variable of the function that is lowered. They are looked up once at
    /// the start of the function, as the object of handlers and the key do not change.
    fn row_handlers(&mut self, parameter: &str) -> Lowered<LocalId> {
        if let Some(row) = &self.direct_row
            && row.parameter == parameter
            && self.handlers == Some(row.local)
        {
            return Ok(row.local);
        }
        if let Some(found) = self.cached_row_handlers(parameter) {
            return Ok(found);
        }
        let handlers = self.own_handlers()?;
        let key = if let Some(text) = self.scope.texts.iter().find(|text| text.name == parameter) {
            text.local
        } else {
            let owner = self.owner()?.id;
            let key = self.context.mark(owner, parameter)?;
            let local = self.local("key", Class::Number)?;
            self.prologue(Statement::Let(local, Value::Static(key)));
            local
        };
        let found = Value::Runtime(RuntimeFunction::RowHandlers, vec![handlers, key]);
        let local = self.local("hidden", Class::Object)?;
        self.prologue(Statement::Let(local, found));
        self.remember_row_handlers(parameter, local);
        Ok(local)
    }

    /// The handlers that the function got.
    fn own_handlers(&self) -> Lowered<LocalId> {
        self.handlers.ok_or(Problem::Broken(
            "a row variable in a function without handlers",
        ))
    }

    /// The mark of a row variable of the function that is lowered: the key under which the
    /// handlers that it stands for are found. The function gets it from its caller with the texts
    /// of its type parameters, and its closures take it along, so that a closure finds them also
    /// when it is called after the call that made it has ended, as on JavaScript. A function that
    /// does not get it uses a key of its own.
    fn own_mark(&mut self, parameter: &str) -> Lowered<LocalId> {
        let texts = self.scope.texts.iter();
        if let Some(text) = texts.into_iter().find(|text| text.name == parameter) {
            return Ok(text.local);
        }
        let owner = self.owner()?.id;
        fresh_mark(self, owner, parameter)
    }

    /// The function of the Core code that is lowered, which its closures and clauses share.
    fn owner(&self) -> Lowered<&'core CoreFunction> {
        let mut functions = self.context.core.functions.iter();
        let found = functions.find(|function| ptr::eq(ptr::from_ref(&function.body), self.body));
        found.ok_or(Problem::NotYet(Feature::HiddenEffects))
    }
}

/// Whether a function with only one row variable in its effects can keep the handlers of that
/// variable directly: its code has no handler, failure catch, or closure that would need to hide
/// them under a mark of its own.
pub(crate) fn direct_row(body: &Body) -> Lowered<bool> {
    let row = types::effects_of(&body.effects)?;
    let only = row.len() == 1 && matches!(row.first(), Some(Ty::Parameter(_)));
    let plain = !body.expressions.iter().any(|(_, expression)| {
        matches!(
            expression,
            Expr::Handle { .. } | Expr::Try { .. } | Expr::Closure { .. }
        )
    });
    Ok(only && plain)
}

/// The mark that a call passes for a row variable `parameter` of the function `called`, which
/// stands for `row`: the mark of the row variable of the caller if it stands for just that, from
/// `texts`, or else a key of the function that is called.
pub(crate) fn mark_argument<'core>(
    builder: &mut impl Builder<'core>,
    texts: &[TypeText],
    called: (ItemId, &str),
    row: &Ty,
) -> Lowered<LocalId> {
    if let [Ty::Parameter(own)] = types::effects_of(row)? {
        let found = texts.iter().find(|text| text.name == *own);
        let found = found.ok_or(Problem::NotYet(Feature::HiddenEffects))?;
        return Ok(found.local);
    }
    let (function, parameter) = called;
    fresh_mark(builder, function, parameter)
}

/// The key of a row variable of a function, for calls that do not pass on a mark of their own.
fn fresh_mark<'core>(
    builder: &mut impl Builder<'core>,
    function: ItemId,
    parameter: &str,
) -> Lowered<LocalId> {
    let key = builder.context().mark(function, parameter)?;
    builder.let_local("key", Class::Number, Value::Static(key))
}
