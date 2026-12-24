//! Calls with effects, operations, and what catches a failure.

use asterion_core::{AsyncOperation, BuiltIn, Effects, Expr, ExprId, Ty, VariableId};

use crate::code::loops::{Around, FrameState};
use crate::code::statements;
use crate::code::statements::{Code, Shared, Target};
use crate::effects::hidden;
use crate::effects::hidden::{Hidden, Need};
use crate::effects::waiting::{self, Branch, CallSite, ClosureKind, Mode, ResumeStyle};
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

/// Parameters, body, and indentation of an inline JavaScript arrow or generator function.
#[derive(Clone, Copy)]
pub(crate) struct InnerFunction<'code> {
    pub(crate) parameters: &'code str,
    pub(crate) value: ExprId,
    pub(crate) depth: usize,
}

/// The arguments of a call, and its mark.
#[derive(Clone, Copy)]
struct Written<'code> {
    args: &'code str,
    at: &'code str,
}

impl Shared {
    /// The argument for this parameter.
    pub(crate) fn hidden_argument(&self, hidden: Hidden, types: &[Ty]) -> Option<String> {
        let ty = types.get(hidden.position)?;
        Some(match (hidden.need, hidden::single_parameter(ty)) {
            (Need::Text, _) => self.keys.argument(ty),
            (Need::Mark, Some(name)) => mark(name),
            // Nothing is ever looked for under this one, so all such calls share it, and the runtime
            // library copies the handlers only once.
            (Need::Mark, None) if matches!(ty, Ty::Row(effects) if effects.is_empty()) => {
                "$.none".to_owned()
            }
            (Need::Mark, None) => "Symbol()".to_owned(),
        })
    }
}

impl Code<'_> {
    /// Calls a built-in runtime function, passing handlers and `yield*` for waiting async ones.
    pub(crate) fn built_in_expr(&self, id: ExprId, depth: usize) -> String {
        let Expr::BuiltIn {
            function,
            arguments,
            effects,
        } = &self.body.expressions[id]
        else {
            return String::new();
        };
        let (function, at) = (*function, self.mark(id));
        let args = self.list(arguments, depth);
        if function == BuiltIn::CatchPanic {
            return self.catch_panic_expr(&args, effects, &at);
        }
        let BuiltIn::Async(operation) = function else {
            return format!("$.{}{at}({args})", function.name());
        };
        self.async_expr(
            operation,
            Written {
                args: &args,
                at: &at,
            },
            effects,
        )
    }

    /// Calls a function of `std/async` with its arguments and the mark of the call.
    fn async_expr(
        &self,
        operation: AsyncOperation,
        written: Written<'_>,
        effects: &Effects,
    ) -> String {
        let Written { args, at } = written;
        let async_key = || {
            self.shared.waiting.async_effect().map_or_else(
                || "\"Async\"".to_owned(),
                |id| self.shared.keys.effect_key(id),
            )
        };
        let name = BuiltIn::Async(operation).name();
        let handlers = || self.handlers(effects);
        let run = |name: &str| {
            format!(
                "yield* $.{name}{at}({args}, {}, {})",
                handlers(),
                async_key()
            )
        };
        match operation {
            AsyncOperation::Scope => run("async_scope"),
            AsyncOperation::Check => {
                format!("yield* $.async_check{at}({}, {})", handlers(), async_key())
            }
            AsyncOperation::Timeout => run("async_timeout"),
            AsyncOperation::Simulate => {
                let env = self.env();
                let site = CallSite {
                    body: self.body,
                    effects,
                    env: &env,
                };
                if self.shared.waiting.effects_are_now(site) {
                    run("async_simulateWaiting")
                } else {
                    format!(
                        "$.async_simulate{at}({args}, {}, {})",
                        handlers(),
                        async_key()
                    )
                }
            }
            AsyncOperation::Chance => {
                format!("$.async_chance{at}({}, {})", handlers(), async_key())
            }
            AsyncOperation::Locked => run("async_locked"),
            AsyncOperation::LockedNow => run("async_locked_now"),
            AsyncOperation::Spawn
            | AsyncOperation::Wait
            | AsyncOperation::Send
            | AsyncOperation::Receive => format!("yield* $.{name}{at}({args})"),
            // These do not wait.
            AsyncOperation::Cancel
            | AsyncOperation::Lock
            | AsyncOperation::Channel
            | AsyncOperation::Answer
            | AsyncOperation::Close
            | AsyncOperation::TrySend
            | AsyncOperation::Publisher
            | AsyncOperation::Subscribe
            | AsyncOperation::Publish
            | AsyncOperation::Subscribers
            | AsyncOperation::Elapsed => format!("$.{name}{at}({args})"),
        }
    }

    /// Runs a function that may panic, and waits if the function can wait (MOD-30).
    fn catch_panic_expr(&self, arguments: &str, effects: &Effects, at: &str) -> String {
        let env = self.env();
        let site = CallSite {
            body: self.body,
            effects,
            env: &env,
        };
        let handlers = self.handlers(effects);
        if self.shared.waiting.effects_are_now(site) {
            format!("yield* $.catch_panic_waiting{at}({arguments}, {handlers})")
        } else {
            format!("$.catch_panic{at}({arguments}, {handlers})")
        }
    }

    /// Calls a declared function or trait function.
    pub(crate) fn call_expr(&self, id: ExprId, depth: usize) -> String {
        let Expr::Call {
            used,
            arguments,
            effects,
        } = &self.body.expressions[id]
        else {
            return String::new();
        };
        let at = self.mark(id);
        let env = self.env();
        let site = CallSite {
            body: self.body,
            effects,
            env: &env,
        };
        let callee_waiting = self.shared.waiting.call_waiting(used, site);
        let hidden = self.shared.hidden_arguments(used, self.scope());
        let arguments = self.arguments(hidden, arguments, effects, depth);
        let function = self.shared.callee(used, self.scope(), &callee_waiting);
        if !self.shared.waiting.call_yields(used, &callee_waiting, site) {
            return format!("{function}{at}({arguments})");
        }
        if used.member.is_some() {
            waiting::call_through(&function, &arguments, &at)
        } else {
            format!("yield* {function}{at}({arguments})")
        }
    }

    /// Calls a function value.
    pub(crate) fn apply_expr(&self, id: ExprId, depth: usize) -> String {
        let Expr::Apply {
            function,
            arguments,
            effects,
        } = &self.body.expressions[id]
        else {
            return String::new();
        };
        let (function, at) = (*function, self.mark(id));
        let env = self.env();
        let site = CallSite {
            body: self.body,
            effects,
            env: &env,
        };
        let arguments = self.arguments(Vec::new(), arguments, effects, depth);
        if self.shared.waiting.effects_are_now(site) {
            return waiting::call_through(&self.expr(function, depth), &arguments, &at);
        }
        format!("{}{at}({arguments})", self.operand(function, depth))
    }

    /// A closure, marked as waiting or paired with a generator when its effects can wait.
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
        let part = InnerFunction {
            parameters: &parameters,
            value,
            depth,
        };
        let env = self.env();
        match self.shared.waiting.closure_kind(effects, &env) {
            ClosureKind::Plain => {
                let state = FrameState {
                    around,
                    mode: Mode::Plain,
                    resume: ResumeStyle::Plain,
                    env: env.closure_plain(),
                };
                self.arrow_in(state, part)
            }
            ClosureKind::Waiting => {
                let state = FrameState {
                    around,
                    mode: Mode::Waiting,
                    resume: ResumeStyle::Plain,
                    env: self.shared.waiting.closure_waiting(effects, &env),
                };
                format!("$.waiting({})", self.generator_in(state, part))
            }
            ClosureKind::Dual => {
                let plain_state = FrameState {
                    around,
                    mode: Mode::Plain,
                    resume: ResumeStyle::Plain,
                    env: env.closure_plain(),
                };
                let plain = self.arrow_in(plain_state, part);
                if !self.yields.contains(value, Branch::Waiting) {
                    return plain;
                }
                let wait_state = FrameState {
                    around,
                    mode: Mode::Waiting,
                    resume: ResumeStyle::Plain,
                    env: self.shared.waiting.closure_waiting(effects, &env),
                };
                format!("$.dual({plain}, {})", self.generator_in(wait_state, part))
            }
        }
    }

    /// An arrow function written in an explicit waiting environment.
    pub(crate) fn arrow_in(&self, state: FrameState, part: InnerFunction<'_>) -> String {
        let is_statement = matches!(
            self.body.expressions[part.value],
            Expr::Block { .. } | Expr::Match { .. } | Expr::Loop { .. }
        );
        if !is_statement && !self.jumping.contains(&part.value) {
            let written = self.inside_env(state, || self.operand(part.value, part.depth));
            return format!("({}) => {}", part.parameters, written.code);
        }
        let write = || self.statements(part.value, Target::Block, part.depth + 1);
        let code = self
            .inside_env(state, write)
            .in_function("", part.depth + 1);
        format!(
            "({}) => {{\n{code}{}}}",
            part.parameters,
            statements::indent(part.depth)
        )
    }

    /// A generator function for a waiting closure, a caught failure, `handle`, or `defer`.
    pub(crate) fn generator(
        &self,
        around: Around,
        parameters: &str,
        value: ExprId,
        depth: usize,
    ) -> String {
        let state = FrameState {
            around,
            mode: Mode::Waiting,
            resume: self.resume_style(),
            env: self.env(),
        };
        let part = InnerFunction {
            parameters,
            value,
            depth,
        };
        self.generator_in(state, part)
    }

    /// A generator function written in an explicit waiting environment.
    pub(crate) fn generator_in(&self, state: FrameState, part: InnerFunction<'_>) -> String {
        let write = || self.statements(part.value, Target::Block, part.depth + 1);
        let code = self
            .inside_env(state, write)
            .in_function("", part.depth + 1);
        format!(
            "function* ({}) {{\n{code}{}}}",
            part.parameters,
            statements::indent(part.depth)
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
        if effects.handlers.is_empty() && !effects.row.parts().any(Ty::never_fails) {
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
            let value = match caught {
                Some(handler) => handler.to_owned(),
                // The code around the call may have no handlers at all.
                None if effect.never_fails() => "{}".to_owned(),
                None => format!("{HANDLERS}[{key}]"),
            };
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
        if let Expr::Perform { .. } = expr {
            return self.perform(id, depth);
        }
        if matches!(expr, Expr::Handle { .. }) {
            return self.handle(id, depth);
        }
        if let Expr::Try { handler, value } = expr {
            let name = self.variable(*handler);
            let yields = self.yields.contains(*value, self.branch());
            let through = self.resuming.contains(&id);
            if yields || through {
                let mode = if yields { Mode::Waiting } else { self.mode() };
                let state = FrameState {
                    around: Around::Inner,
                    mode,
                    resume: self.resume_style(),
                    env: self.env(),
                };
                let part = InnerFunction {
                    parameters: name,
                    value: *value,
                    depth,
                };
                let run = self.generator_in(state, part);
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

    /// Calls a handler. Evidence for the type parameters of the operation comes first (EFF-02).
    fn perform(&self, id: ExprId, depth: usize) -> String {
        let Expr::Perform {
            operation,
            types,
            evidence,
            arguments,
            effects,
        } = &self.body.expressions[id]
        else {
            return String::new();
        };
        let at = self.mark(id);
        let id = if let Some(Ty::Effect { id, .. }) = effects.row.parts().next() {
            Some(*id)
        } else {
            None
        };
        let texts = id.map(|id| self.shared.hidden.of_operation(id, operation));
        let texts = texts.unwrap_or_default().iter();
        let texts = texts.filter_map(|position| types.get(*position));
        let texts = texts.map(|ty| self.shared.keys.argument(ty));
        let handler = effects.row.parts().next().map(|effect| {
            let known = self.handler(effects, effect).map(str::to_owned);
            known.unwrap_or_else(|| format!("{HANDLERS}[{}]", self.shared.keys.text(effect)))
        });
        let handler = handler.unwrap_or_else(|| "undefined".to_owned());
        let scope = self.scope();
        let evidence = evidence
            .iter()
            .map(|evidence| self.shared.evidence(evidence, scope));
        let mut evidence: Vec<_> = texts.chain(evidence).collect();
        if !arguments.is_empty() {
            evidence.push(self.list(arguments, depth));
        }
        let arguments = evidence.join(", ");
        let env = self.env();
        let site = CallSite {
            body: self.body,
            effects,
            env: &env,
        };
        if self.shared.waiting.effects_are_now(site) {
            return waiting::call_through(&format!("{handler}.{operation}"), &arguments, &at);
        }
        format!("{handler}.{operation}{at}({arguments})")
    }
}
