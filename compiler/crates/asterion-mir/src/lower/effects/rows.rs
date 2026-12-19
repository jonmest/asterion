//! The handlers of effects that a row variable hides (EFF-30, ARC-12).
//!
//! A `handle` catches only the effects that the type of its code names. The effects of a row
//! variable `E` of a function pass through it, also when `E` stands for the same effect. So the
//! handlers of `E` are kept apart, as JavaScript does with marks: an object of handlers can hold,
//! under a key of its own for each function and row variable, the handlers that `E` stands for.
//! A function finds the handlers of its `E` under that key, or, if nobody put them there, they are
//! the handlers that it got. An object of handlers can also end with a link to another one, the
//! *parent*, where a key that it does not hold is looked for.

use std::ptr;

use asterion_abi::RuntimeFunction;
use asterion_core::{Effects, Function as CoreFunction, Ty, Used};

use crate::lower::function::Lowering;
use crate::lower::types;
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Class, LocalId, Value};

/// The key that links an object of handlers to its parent. The runtime library knows it.
const PARENT: &str = "*";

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
        if parameter.is_none() && marks.is_empty() && effects.handlers.is_empty() {
            return self.handlers.ok_or(Problem::Broken(
                "a call with effects in a function without them",
            ));
        }
        let mut fields = Vec::new();
        for effect in &named {
            let key = self.context.effect_key(effect)?;
            fields.push(self.local_value("key", Class::Number, Value::Static(key))?);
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
            let key = self.mark_key(self.owner()?, parameter)?;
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
        self.local_value("handlers", Class::Object, Value::New { tag: 0, fields })
    }

    /// Where a function that is called finds the handlers of its row variable: those of the row
    /// variable of the caller that it stands for, or, if it stands for other effects, the handlers
    /// that the function gets.
    pub(crate) fn marks_for(&mut self, used: &Used, code: &CoreFunction) -> Lowered<Vec<Marked>> {
        let row = types::effects_of(&code.body.effects)?;
        let mut marks = Vec::new();
        for effect in row {
            let Ty::Parameter(name) = effect else {
                continue;
            };
            let position = code.type_parameters.iter().position(|other| other == name);
            let position =
                position.ok_or(Problem::Broken("a row variable that is not declared"))?;
            let argument = used.types.get(position);
            let argument = argument.ok_or(Problem::Broken("a type argument is missing"))?;
            let value = match types::effects_of(argument)? {
                [Ty::Parameter(own)] => self.row_handlers(own)?,
                _ => self.number(Ty::Unit, 0)?.local,
            };
            let key = self.mark_key(code, name)?;
            marks.push(Marked { key, value });
        }
        Ok(marks)
    }

    /// The handlers of a row variable of the function that is lowered.
    fn row_handlers(&mut self, parameter: &str) -> Lowered<LocalId> {
        let handlers = self.own_handlers()?;
        let key = self.mark_key(self.owner()?, parameter)?;
        let found = Value::Runtime(RuntimeFunction::RowHandlers, vec![handlers, key]);
        self.local_value("hidden", Class::Object, found)
    }

    /// The handlers that the function got.
    fn own_handlers(&self) -> Lowered<LocalId> {
        self.handlers.ok_or(Problem::Broken(
            "a row variable in a function without handlers",
        ))
    }

    /// The key of a row variable of a function.
    fn mark_key(&mut self, function: &CoreFunction, parameter: &str) -> Lowered<LocalId> {
        let key = self
            .context
            .text(&format!("&{:?}.{parameter}", function.id))?;
        self.local_value("key", Class::Number, Value::Static(key))
    }

    /// The function of the Core code that is lowered, which its closures and clauses share.
    fn owner(&self) -> Lowered<&'core CoreFunction> {
        let mut functions = self.context.core.functions.iter();
        let found = functions.find(|function| ptr::eq(ptr::from_ref(&function.body), self.body));
        found.ok_or(Problem::NotYet(Feature::HiddenEffects))
    }
}
