//! Calls with effects, operations, and `try`.

use asterion_core::{Effects, Expr, ExprId, Function, Ty};
use asterion_span::ItemId;

use crate::code::{Code, Shared};
use crate::effects::hidden;
use crate::effects::hidden::Need;
use crate::keys;

/// The variable with the handlers that a function was called with.
pub(crate) const HANDLERS: &str = "$handlers";

/// The variable with the mark of a type parameter.
fn mark(name: &str) -> String {
    format!("${name}$mark")
}

impl Shared {
    /// The names of the hidden parameters of a function.
    pub(crate) fn hidden_parameters(&self, function: &Function) -> Vec<String> {
        let hidden = self.hidden.of(function.id).iter();
        let names = hidden.filter_map(|hidden| {
            let name = function.type_parameters.get(hidden.position)?;
            Some(match hidden.need {
                Need::Text => keys::parameter(name),
                Need::Mark => mark(name),
            })
        });
        names.collect()
    }

    /// The arguments for these parameters.
    pub(crate) fn hidden_arguments(&self, function: ItemId, types: &[Ty]) -> Vec<String> {
        let hidden = self.hidden.of(function).iter();
        let values = hidden.filter_map(|hidden| {
            let ty = types.get(hidden.position)?;
            Some(match (hidden.need, hidden::single_parameter(ty)) {
                (Need::Text, _) => self.keys.argument(ty),
                (Need::Mark, Some(name)) => mark(name),
                (Need::Mark, None) => "Symbol()".to_owned(),
            })
        });
        values.collect()
    }
}

impl Code<'_> {
    /// What is in the parentheses of a call.
    pub(crate) fn arguments(
        &self,
        hidden: Vec<String>,
        arguments: &[ExprId],
        effects: &Effects,
        depth: usize,
    ) -> String {
        let mut values = hidden;
        values.extend(arguments.iter().map(|id| self.expr(*id, depth)));
        if !effects.row.is_pure() {
            values.push(self.handlers(effects));
        }
        values.join(", ")
    }

    /// The handlers for a call: those around it, and otherwise those of the caller.
    pub(crate) fn handlers(&self, effects: &Effects) -> String {
        let name = hidden::parameter(&effects.row).map(mark);
        let mark = name.filter(|name| self.hidden_parameters.contains(name));
        let all = match &mark {
            Some(mark) => format!("$.mark({HANDLERS}, {mark})"),
            None => HANDLERS.to_owned(),
        };
        if let (Some(mark), Some(_)) = (&mark, hidden::single_parameter(&effects.row)) {
            return format!("{all}[{mark}]");
        }
        if effects.handlers.is_empty() {
            return all;
        }
        let mut parts = Vec::new();
        if hidden::parameter(&effects.row).is_some() {
            parts.push(format!("...{all}"));
        }
        for effect in effects.row.parts() {
            let caught = self.handler(effects, effect);
            if caught.is_none() && !parts.is_empty() || matches!(effect, Ty::Parameter(_)) {
                // It is among all handlers already.
                continue;
            }
            let key = self.shared.keys.text(effect);
            let value = caught.map_or_else(|| format!("{HANDLERS}[{key}]"), str::to_owned);
            parts.push(if key.starts_with('"') {
                format!("{key}: {value}")
            } else {
                format!("[{key}]: {value}")
            });
        }
        format!("{{ {} }}", parts.join(", "))
    }

    /// The handler around the call that handles an effect.
    fn handler(&self, effects: &Effects, effect: &Ty) -> Option<&str> {
        let mut handlers = effects.handlers.iter();
        let handler = handlers.find(|id| self.body.variables[**id].ty == *effect)?;
        Some(self.variable(*handler))
    }

    pub(crate) fn effect(&self, id: ExprId, depth: usize) -> String {
        let expr = &self.body.expressions[id];
        if let Expr::Perform {
            operation,
            arguments,
            effects,
        } = expr
        {
            return self.perform(operation, arguments, effects, depth);
        }
        if let Expr::Handle {
            handlers,
            value,
            on_return,
        } = expr
        {
            return self.handle(handlers, *value, *on_return, depth);
        }
        if let Expr::Try { handler, value } = expr {
            let run = self.arrow(self.variable(*handler), *value, depth);
            return format!("$.attempt({run})");
        }
        if let Expr::Resume(value) = expr {
            return format!("(yield {})", self.expr(*value, depth));
        }
        String::new()
    }

    /// Calls a handler.
    fn perform(
        &self,
        operation: &str,
        arguments: &[ExprId],
        effects: &Effects,
        depth: usize,
    ) -> String {
        let handler = effects.row.parts().next().map(|effect| {
            let known = self.handler(effects, effect).map(str::to_owned);
            known.unwrap_or_else(|| format!("{HANDLERS}[{}]", self.shared.keys.text(effect)))
        });
        let handler = handler.unwrap_or_else(|| "undefined".to_owned());
        format!("{handler}.{operation}({})", self.list(arguments, depth))
    }

    /// A function that is not called.
    pub(crate) fn function_value(&self, function: ItemId, types: &[Ty]) -> String {
        let name = self.function(function);
        let hidden = self.shared.hidden_arguments(function, types);
        if hidden.is_empty() {
            return name.to_owned();
        }
        format!("((...values) => {name}({}, ...values))", hidden.join(", "))
    }
}
