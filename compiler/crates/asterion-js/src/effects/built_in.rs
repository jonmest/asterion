//! Calls of the functions of `runtime.js`, those of `std/async` among them, which can wait.

use asterion_core::{
    AsyncOperation, BuiltIn, CollectionOperation, Effects, Expr, ExprId, RunOperation,
};

use crate::code::statements::Code;
use crate::effects::waiting::CallSite;

/// The arguments of a call, and its mark.
#[derive(Clone, Copy)]
struct Written<'code> {
    args: &'code str,
    at: &'code str,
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
        if let BuiltIn::Collection(
            CollectionOperation::TextAppend | CollectionOperation::TextAppendOwned,
        ) = function
        {
            return self.template(id, arguments, depth);
        }
        let (function, at) = (*function, self.mark(id));
        // The tree of maps in JavaScript needs no evidence for the hashes of their keys (decision 0115).
        let is_order = |argument: &ExprId| matches!(&self.body.expressions[*argument], Expr::Function(used) if used.is_order());
        let arguments = match arguments.split_last() {
            Some((last, others)) if is_order(last) => others,
            _ => arguments,
        };
        let args = self.list(arguments, depth);
        if function == BuiltIn::Run(RunOperation::CatchPanic) {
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
}
