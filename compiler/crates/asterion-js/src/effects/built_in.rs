//! Calls of the functions of `runtime.js`, those of `std/async` among them, which can wait.

use asterion_core::{
    AsyncOperation, BuiltIn, CollectionOperation, Effects, Expr, ExprId, Float, Integer, Number,
    RunOperation, TextOperation,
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
        if let Some(code) = self.simple_built_in(*function, arguments, depth) {
            return code;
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

    /// A built-in that JavaScript does itself, without a call of the runtime.
    fn simple_built_in(
        &self,
        function: BuiltIn,
        arguments: &[ExprId],
        depth: usize,
    ) -> Option<String> {
        match (function, arguments) {
            (BuiltIn::ArrayLength, [array]) => {
                Some(format!("{}.length", self.operand(*array, depth)))
            }
            (BuiltIn::CharCode, [character]) => Some(format!(
                "{}.codePointAt(0)",
                self.operand(*character, depth)
            )),
            (BuiltIn::Convert(from, to), [value]) => self.converted(from, to, *value, depth),
            (BuiltIn::Narrow(from, to), [value]) => self.narrowed(from, to, *value, depth),
            (BuiltIn::Text(operation), arguments) => self.simple_text(operation, arguments, depth),
            _ => None,
        }
    }

    /// The operations of text that JavaScript has with the same arguments and result.
    fn simple_text(
        &self,
        operation: TextOperation,
        arguments: &[ExprId],
        depth: usize,
    ) -> Option<String> {
        let receiver = |id: &ExprId| self.operand(*id, depth);
        let argument = |id: &ExprId| self.expr(*id, depth);
        match (operation, arguments) {
            (TextOperation::Contains, [text, part]) => {
                Some(format!("{}.includes({})", receiver(text), argument(part)))
            }
            (TextOperation::StartsWith, [text, start]) => Some(format!(
                "{}.startsWith({})",
                receiver(text),
                argument(start)
            )),
            (TextOperation::EndsWith, [text, end]) => {
                Some(format!("{}.endsWith({})", receiver(text), argument(end)))
            }
            (TextOperation::Find, [text, part]) => {
                Some(format!("{}.indexOf({})", receiver(text), argument(part)))
            }
            (TextOperation::RFind, [text, part]) => Some(format!(
                "{}.lastIndexOf({})",
                receiver(text),
                argument(part)
            )),
            (TextOperation::Units, [text]) => Some(format!("{}.length", receiver(text))),
            (TextOperation::WithoutStart, [text, start]) => Some(format!(
                "{}.slice({}.length)",
                receiver(text),
                receiver(start)
            )),
            _ => None,
        }
    }

    /// A conversion whose JavaScript is smaller and faster than a call of the runtime.
    fn converted(&self, from: Number, to: Number, value: ExprId, depth: usize) -> Option<String> {
        let big = |ty: Integer| matches!(ty, Integer::I64 | Integer::U64);
        let text = self.expr(value, depth);
        match (from, to) {
            (Number::Integer(from), Number::Integer(to)) if big(from) == big(to) => {
                Some(format!("({text})"))
            }
            (Number::Integer(from), Number::Integer(to)) if big(to) => {
                Some(format!("BigInt({text})"))
            }
            (Number::Integer(_), Number::Integer(_)) => Some(format!("Number({text})")),
            (Number::Float(Float::F32), Number::Float(Float::F64)) => Some(format!("({text})")),
            (Number::Float(Float::F64), Number::Float(Float::F32)) => {
                Some(format!("Math.fround({text})"))
            }
            (Number::Integer(from), Number::Float(Float::F64)) if !big(from) => {
                Some(format!("({text})"))
            }
            (Number::Integer(_), Number::Float(Float::F64)) => Some(format!("Number({text})")),
            (Number::Integer(from), Number::Float(Float::F32)) if !big(from) => {
                Some(format!("Math.fround({text})"))
            }
            _ => None,
        }
    }

    /// A narrowing conversion whose JavaScript is smaller and faster than a call of the runtime.
    fn narrowed(&self, from: Number, to: Integer, value: ExprId, depth: usize) -> Option<String> {
        let big = |ty: Integer| matches!(ty, Integer::I64 | Integer::U64);
        let text = self.expr(value, depth);
        match from {
            Number::Integer(from) if big(from) == big(to) => Some(format!("({text})")),
            Number::Integer(from) if big(to) => Some(format!("BigInt({text})")),
            Number::Integer(_) => Some(format!("Number({text})")),
            Number::Float(_) if big(to) => Some(format!("BigInt(Math.trunc({text}))")),
            Number::Float(_) => Some(format!("(Math.trunc({text}) + 0)")),
        }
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
