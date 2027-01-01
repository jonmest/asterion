//! The ways out of a panic in a request (PRG-100, decision 0068).
//!
//! In a program that answers requests, a panic in one is a stop signal that no handler takes
//! (`PANICKED`), and leaves the code as a cancelled task does: deferred code runs. The pass
//! `panics.rs` of `asterion-mir-counts` adds a check after each value that can panic, which passes
//! the signal on to the caller. Where deferred code is around the value, the way out has to run it,
//! which only the lowering can do, so it adds the check there itself.
//!
//! Nearly every value can panic, so these ways out share the deferred code. All that comes after a
//! `defer` in its block is inside of a labeled block, and a panic leaves that block. After it, the
//! deferred code stands once more, and then the way to the deferred code before it:
//!
//! ```text
//! 'done {
//!   'landing {
//!     the rest of the block, with the deferred code at its end
//!     break 'done
//!   }
//!   the deferred code
//!   on to the next landing, or out of the function
//! }
//! ```
//!
//! A check comes before the next statement that is not the turn of a clause or the end of a fiber,
//! which come between a call and its check.

use std::mem;

use asterion_abi::{PANICKED, RuntimeFunction};
use asterion_core::{ExprId, Step, Stopped};
use asterion_mir::{Block, Class, LabelId, LocalId, Statement, Value, ownership};
use asterion_mir::{Compared, Comparison};

use crate::code::expressions::End;
use crate::code::function::{Lowering, Valued};
use crate::effects::deferred::{self, Stopping};
use crate::effects::exits::{Deferred, Exit};
use crate::problem::{Lowered, Problem};

/// Where a panic goes to run deferred code.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Landing {
    /// The label of the block that the panic leaves.
    label: LabelId,
    /// The local that gets the message.
    message: LocalId,
}

impl Lowering<'_, '_> {
    /// Adds a statement to the innermost block. In a request, a value in it that panics runs the
    /// deferred code around it.
    pub(crate) fn emit(&mut self, statement: Statement) {
        if !is_part_of_call(&statement) {
            self.check_panic();
        }
        if !self.context.answers_requests() || !self.has_deferred() {
            return self.push(statement);
        }
        if let Statement::Panic(message, _) = statement {
            let raised = self.raise(message, self.exits.len());
            self.keep_problem(raised);
            return;
        }
        let can_panic = matches!(
            &statement,
            Statement::Let(_, value) if ownership::gives_signal(value)
                && !ownership::stops_quietly(value)
        );
        self.push(statement);
        if can_panic {
            self.unchecked = Some(self.exits.clone());
        }
    }

    /// Adds the check for the last value, if it can panic and has none. Nothing else stops such a
    /// value.
    pub(crate) fn check_panic(&mut self) {
        if let Some(exits) = self.unchecked.take() {
            let around = mem::replace(&mut self.exits, exits);
            let checked = self.leave_after_panic(self.exits.len());
            self.exits = around;
            self.keep_problem(checked);
        }
    }

    /// After an operation: what happens if its clause stopped. The runtime library ends the program
    /// if the clause panicked and is of a `handle` outside of the request.
    pub(crate) fn check_operation_stop(&mut self, clause: LocalId) -> Lowered<()> {
        if !self.context.answers_requests() {
            return self.check_stop();
        }
        self.unchecked = None;
        let value = self.local("stopped", Class::Number)?;
        let signal = self.local("signal", Class::Number)?;
        let (then, ()) = self.block(|this| {
            this.runtime(RuntimeFunction::HttpClauseStopped, vec![clause, signal])?;
            this.unwind(value, signal)
        })?;
        self.emit(Statement::Stopped {
            value,
            signal,
            then,
        });
        Ok(())
    }

    /// `defer code` in a program that answers requests, with the rest of its block.
    pub(crate) fn defer_in_request(
        &mut self,
        code: ExprId,
        stopped: Stopped,
        rest: &[Step],
        value: ExprId,
    ) -> Lowered<Valued> {
        let position = self.exits.len().checked_sub(1);
        let position = position.ok_or(Problem::Broken("a `defer` outside of a block"))?;
        let message = self.local("panicked", Class::Number)?;
        self.emit(Statement::Declare(message));
        let landing = Landing {
            label: self.label(),
            message,
        };
        let Some(Exit::Deferred(deferred)) = self.exits.last_mut() else {
            return Err(Problem::Broken("a `defer` outside of a block"));
        };
        let before = deferred.clone();
        deferred.push(Deferred {
            code,
            stopped,
            landing: Some(landing),
        });
        let done = self.label();
        let result = self.local("result", Class::Number)?;
        self.emit(Statement::Declare(result));
        let (inner, ty) = self.block(|this| {
            let value = this.steps_from(rest, value, End::RunsDeferred)?;
            this.emit(Statement::Set(result, value.local));
            this.emit(Statement::Break(done));
            Ok(value.ty)
        })?;
        let class = self.context.class(&ty, &self.scope)?;
        let place = usize::try_from(result.0).ok();
        let place = place.and_then(|place| self.locals.get_mut(place));
        place.ok_or(Problem::Broken("no result"))?.class = class;
        self.exits.truncate(position);
        let (outer, ()) = self.block(|this| {
            this.push(Statement::Labeled(landing.label, inner));
            this.land(landing, before, code, stopped)
        })?;
        self.push(Statement::Labeled(done, outer));
        Ok(Valued { local: result, ty })
    }

    /// Runs deferred code after a panic, and goes on to that of `before`, which was put off earlier.
    fn land(
        &mut self,
        landing: Landing,
        before: Vec<Deferred>,
        code: ExprId,
        stopped: Stopped,
    ) -> Lowered<()> {
        let signal = self.local_value("signal", Class::Number, Value::Number(PANICKED))?;
        let stop = Stopping {
            value: landing.message,
            signal,
        };
        self.exits.push(Exit::Deferred(before));
        let has_effects = deferred::has_effects(self.body, code);
        if has_effects {
            self.runtime(RuntimeFunction::DeferEnter, Vec::new())?;
        }
        self.exits.push(Exit::Barrier(Some(stop)));
        self.deferred_code(code, stopped)?;
        self.check_panic();
        self.exits.pop();
        if has_effects {
            self.leave_deferred_code(Some(stop))?;
        }
        self.leave_with_panic(self.exits.len(), stop)?;
        self.exits.pop();
        Ok(())
    }

    /// In a request: if the stop is a panic, goes to the deferred code around, or out of the
    /// function.
    pub(crate) fn leave_if_panicked(&mut self, stop: Stopping) -> Lowered<()> {
        if !self.context.answers_requests() || !self.has_deferred() {
            return Ok(());
        }
        let panicked = self.local_value("panicked", Class::Number, Value::Number(PANICKED))?;
        let compared = Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Word,
            left: stop.signal,
            right: panicked,
        };
        let condition = self.local_value("panic", Class::Number, compared)?;
        let (then, ()) = self.block(|this| this.leave_with_panic(this.exits.len(), stop))?;
        self.emit(Statement::If {
            condition,
            then,
            otherwise: Block::default(),
        });
        Ok(())
    }

    /// A stop other than a panic would leave deferred code, whose barrier is at `position` among the
    /// exits: a handler further out cannot do that (EXP-36), so this is a panic.
    pub(crate) fn leave_barrier(&mut self, position: usize, stop: Stopping) -> Lowered<()> {
        if self.context.answers_requests() {
            self.let_go_of(stop)?;
        }
        let message = self.context.text(
            "`stop` in a clause ended the code of a `defer`, which always has to run to \
             its end",
        )?;
        let message = self.local_value("message", Class::Object, Value::Static(message))?;
        if self.context.answers_requests() {
            return self.raise(message, position + 1);
        }
        // No line of the program panics here, only the `defer` around all of them.
        self.push(Statement::Panic(message, None));
        Ok(())
    }

    /// `panic message` where the first `around` exits are around it.
    fn raise(&mut self, message: LocalId, around: usize) -> Lowered<()> {
        let raised = self.local("raised", Class::Number)?;
        let value = Value::Runtime(RuntimeFunction::Panic, vec![message]);
        self.push(Statement::Let(raised, value));
        self.leave_after_panic(around)?;
        // It says to the passes after the lowering that the code goes no further.
        self.push(Statement::Panic(message, self.at));
        Ok(())
    }

    /// After a value that only a panic stops: leaves the code if one did.
    fn leave_after_panic(&mut self, around: usize) -> Lowered<()> {
        let value = self.local("stopped", Class::Number)?;
        let signal = self.local("signal", Class::Number)?;
        let stop = Stopping { value, signal };
        let (then, ()) = self.block(|this| this.leave_with_panic(around, stop))?;
        self.push(Statement::Stopped {
            value,
            signal,
            then,
        });
        Ok(())
    }

    /// Goes with a panic to the innermost deferred code of the first `around` exits, or out of the
    /// function. A panic of deferred code that ran for another stop goes on in its place.
    fn leave_with_panic(&mut self, around: usize, stop: Stopping) -> Lowered<()> {
        let exits: Vec<Exit> = self.exits.iter().take(around).cloned().collect();
        for exit in exits.iter().rev() {
            match exit {
                Exit::Barrier(Some(replaced)) => self.let_go_of(*replaced)?,
                Exit::Deferred(deferred) => {
                    if let Some(landing) = deferred.last().and_then(|one| one.landing) {
                        self.push(Statement::Set(landing.message, stop.value));
                        self.push(Statement::Break(landing.label));
                        return Ok(());
                    }
                }
                Exit::Barrier(None)
                | Exit::GoesOn { .. }
                | Exit::Handle(_)
                | Exit::Loop(_)
                | Exit::Leave(_)
                | Exit::Ends(_) => {}
            }
        }
        self.give_turn()?;
        self.push(Statement::Unwind {
            value: stop.value,
            signal: stop.signal,
        });
        Ok(())
    }

    /// Lets go of the value of a stop that another one goes on in place of.
    pub(super) fn let_go_of(&mut self, Stopping { value, signal }: Stopping) -> Lowered<()> {
        self.runtime(RuntimeFunction::StopReplaced, vec![value, signal])
    }

    /// Calls a function of the runtime library that gives back nothing.
    fn runtime(&mut self, function: RuntimeFunction, arguments: Vec<LocalId>) -> Lowered<()> {
        self.local_value("done", Class::Number, Value::Runtime(function, arguments))?;
        Ok(())
    }

    /// Whether a panic from here runs deferred code, or leaves some that runs for a stop.
    fn has_deferred(&self) -> bool {
        self.exits.iter().any(|exit| match exit {
            Exit::Deferred(deferred) => !deferred.is_empty(),
            Exit::Barrier(replaced) => replaced.is_some(),
            Exit::GoesOn { .. }
            | Exit::Handle(_)
            | Exit::Loop(_)
            | Exit::Leave(_)
            | Exit::Ends(_) => false,
        })
    }

    fn keep_problem(&mut self, checked: Lowered<()>) {
        if let Err(problem) = checked {
            self.problem.get_or_insert(problem);
        }
    }
}

/// Whether a statement belongs to the call before it, whose check comes after it.
fn is_part_of_call(statement: &Statement) -> bool {
    use RuntimeFunction::{FiberFree, RestsFree, TurnTake};
    matches!(
        statement,
        Statement::Let(_, Value::Runtime(TurnTake | FiberFree | RestsFree, _))
    )
}
