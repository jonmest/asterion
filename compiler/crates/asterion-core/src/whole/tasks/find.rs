//! Tasks that use a handler which does something after `resume` (EFF-58).
//!
//! The code under such a `handle` waits in the middle, in one task, until its clause goes on. Code of
//! `async.scope` and `async.timeout` is in other tasks, which on the native target run on other threads,
//! so it cannot reach the handler.
//!
//! This finds where an effect of such code meets such a handler. An effect goes from where it is used out
//! through the code around it, until a handler takes it. On the way, it notes whether it left a scope. A
//! function has a summary of what leaves it, so that calls are followed: the effects that its tasks use
//! ([`Summary::effects`]), and the parameters that it calls under such a handler ([`Summary::under`]).
//! `async.simulate` and whatever else handles `Async` runs its tasks itself, where they can reach a
//! handler around it.

use asterion_span::ItemId;

use crate::tree::{Body, Expr, ExprId, Program};
use crate::ty::Ty;
use crate::whole::tasks::later;
use crate::whole::tasks::summary::Known;
use crate::whole::tasks::walk::Walk;

/// How often the summaries are made again, at most. Each time follows the calls one function further. Only
/// functions that call themselves with larger and larger types need more (ARC-20).
const ROUNDS: usize = 64;

/// Where the code of a [`Unreachable`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeOf {
    /// In this function.
    Function(ItemId),
    /// In the test at this position of the program.
    Test(usize),
}

/// A task that uses a handler that it cannot reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreachable {
    /// Where it is.
    pub code: CodeOf,
    /// The code that runs tasks, or that uses the effect in one.
    pub used: ExprId,
    /// The effect.
    pub effect: Ty,
    /// The handler.
    pub handler: HandlerOf,
}

/// A handler that does something after `resume`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandlerOf {
    /// A `handle` in the same code.
    Handle(ExprId),
    /// A `handle` in this function, which gets the code as an argument.
    Function(ItemId),
}

impl Body {
    /// Whether the code has a `handle` that does something after `resume`.
    #[must_use]
    pub fn has_later_handler(&self) -> bool {
        self.expressions.iter().any(|(_, expression)| {
            matches!(expression, Expr::Handle { handlers, .. }
                if later::goes_on_after_resume(self, handlers))
        })
    }
}

impl Program {
    /// The tasks of the program that use a handler that they cannot reach, in the order of the code.
    /// `async_effect` is `Async`.
    #[must_use]
    pub fn unreachable_handlers(&self, async_effect: Option<ItemId>) -> Vec<Unreachable> {
        let bodies = self.functions.iter().map(|function| &function.body);
        let mut bodies = bodies.chain(self.tests.iter().map(|test| &test.body));
        if !bodies.any(Body::has_later_handler) {
            return Vec::new();
        }
        let known = self.summaries(Known::new(self, async_effect));
        let mut found = Vec::new();
        for function in &self.functions {
            let code = CodeOf::Function(function.id);
            found.extend(Walk::new(&known, &function.body).problems(code));
        }
        for (position, test) in self.tests.iter().enumerate() {
            let code = CodeOf::Test(position);
            found.extend(Walk::new(&known, &test.body).problems(code));
        }
        found
    }

    fn summaries<'program>(&'program self, mut known: Known<'program>) -> Known<'program> {
        for _ in 0..ROUNDS {
            let mut has_more = false;
            for function in &self.functions {
                let summary = Walk::new(&known, &function.body).summary();
                if known.summaries.get(&function.id) != Some(&summary) {
                    known.summaries.insert(function.id, summary);
                    has_more = true;
                }
            }
            if !has_more {
                break;
            }
        }
        known
    }
}
