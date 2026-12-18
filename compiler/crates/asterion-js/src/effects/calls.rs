//! Calls with effects, operations, and `try`.

use asterion_core::{Effects, Expr, ExprId, Ty, Used, VariableId};

use crate::code::loops::Around;
use crate::code::statements;
use crate::code::statements::{Code, Shared, Target};
use crate::effects::hidden;
use crate::effects::hidden::{Hidden, Need};
use crate::effects::waiting::{self, Mode, ResumeStyle, Waiting};
use crate::keys;

/// The variable with the handlers that a function was called with.
pub(crate) const HANDLERS: &str = "$handlers";

/// The variable with the mark of a type parameter.
fn mark(name: &str) -> String {
    format!("${name}$mark")
}

impl Hidden {
    /// The name of the parameter, if the type parameters of the function have these names.
    pub(crate) fn parameter(self, names: &[String]) -> Option<String> {
        let name = names.get(self.position)?;
        Some(match self.need {
            Need::Text => keys::parameter(name),
            Need::Mark => mark(name),
        })
    }
}

impl Shared {
    /// The argument for this parameter.
    pub(crate) fn hidden_argument(&self, hidden: Hidden, types: &[Ty]) -> Option<String> {
        let ty = types.get(hidden.position)?;
        Some(match (hidden.need, hidden::single_parameter(ty)) {
            (Need::Text, _) => self.keys.argument(ty),
            (Need::Mark, Some(name)) => mark(name),
            (Need::Mark, None) => "Symbol()".to_owned(),
        })
    }
}

impl Code<'_> {
    /// Which row parameters of `used` include `Async` at this point.
    pub(crate) fn waiting_of(&self, used: &Used) -> Waiting {
        Waiting::from_types(
            &used.types,
            &self.waiting_names,
            self.shared.waiting.async_effect(),
        )
    }

    /// Whether a row includes `Async` in the current compiled copy.
    pub(crate) fn row_waits(&self, row: &Ty) -> bool {
        waiting::row_waits(row, &self.waiting_names, self.shared.waiting.async_effect())
    }

    /// Calls a declared function or trait function.
    pub(crate) fn call_expr(
        &self,
        used: &Used,
        arguments: &[ExprId],
        effects: &Effects,
        depth: usize,
    ) -> String {
        let callee_waiting = self.waiting_of(used);
        let hidden = self.shared.hidden_arguments(used, self.scope());
        let arguments = self.arguments(hidden, arguments, effects, depth);
        let function = self.shared.callee(used, self.scope(), &callee_waiting);
        let yields =
            self.shared
                .waiting
                .call_yields(used, &callee_waiting, effects, &self.waiting_names);
        if !yields {
            return format!("{function}({arguments})");
        }
        if used.member.is_some() {
            waiting::call_through(&function, &arguments)
        } else {
            format!("yield* {function}({arguments})")
        }
    }

    /// Calls a function value.
    pub(crate) fn apply_expr(
        &self,
        function: ExprId,
        arguments: &[ExprId],
        effects: &Effects,
        depth: usize,
    ) -> String {
        let arguments = self.arguments(Vec::new(), arguments, effects, depth);
        if self.row_waits(&effects.row) {
            return waiting::call_through(&self.expr(function, depth), &arguments);
        }
        format!("{}({arguments})", self.operand(function, depth))
    }

    /// A closure, marked as waiting when its effects include `Async`.
    pub(crate) fn closure(
        &self,
        parameters: &[VariableId],
        effects: &Ty,
        value: ExprId,
        depth: usize,
    ) -> String {
        let mut parameters = self.variables(parameters);
        if !effects.is_pure() {
            parameters.push(HANDLERS);
        }
        let around = Around::Body(Target::Block);
        let parameters = parameters.join(", ");
        if self.row_waits(effects) {
            let body = self.generator(around, &parameters, value, depth);
            return format!("$.waiting({body})");
        }
        self.arrow_inside(around, &parameters, value, depth)
    }

    /// A generator function for a waiting closure, `try`, `handle`, or `defer`.
    pub(crate) fn generator(
        &self,
        around: Around,
        parameters: &str,
        value: ExprId,
        depth: usize,
    ) -> String {
        let write = || self.statements(value, Target::Block, depth + 1);
        let code = self
            .inside_with(around, Mode::Waiting, ResumeStyle::Plain, write)
            .in_function("", depth + 1);
        format!(
            "function* ({parameters}) {{\n{code}{}}}",
            statements::indent(depth)
        )
    }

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
        let has_all = hidden::parameter(&effects.row).is_some();
        if has_all {
            parts.push(format!("...{all}"));
        }
        for effect in effects.row.parts() {
            let caught = self.handler(effects, effect);
            if caught.is_none() && has_all || matches!(effect, Ty::Parameter(_)) {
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
            let name = self.variable(*handler);
            if self.yields.contains(*value, self.mode()) {
                let run = self.generator(Around::Inner, name, *value, depth);
                return format!("yield* $.attemptWaiting({run})");
            }
            let run = self.arrow(name, *value, depth);
            return format!("$.attempt({run})");
        }
        if let Expr::Resume(value) = expr {
            let value = self.expr(*value, depth);
            return match self.resume_style() {
                ResumeStyle::Plain => format!("(yield {value})"),
                ResumeStyle::Tagged => format!("(yield $.resume({value}))"),
            };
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
        let arguments = self.list(arguments, depth);
        let async_effect = self.shared.waiting.async_effect();
        if self
            .yields
            .perform_yields(effects, self.mode(), &self.waiting_names, async_effect)
        {
            return waiting::call_through(&format!("{handler}.{operation}"), &arguments);
        }
        format!("{handler}.{operation}({arguments})")
    }
}
