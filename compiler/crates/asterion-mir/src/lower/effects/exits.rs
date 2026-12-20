//! The ways out of code that a stop signal takes (ARC-26).
//!
//! A call that can be stopped gives back a stop signal besides its value. The signal is zero, or
//! the token of the `handle` that stops the code, and the value is then the result of that
//! `handle`. After such a call, the code checks the signal: it ends the `handle` in this function
//! whose token it is, or passes it on to the caller. Deferred code runs on the way (EXP-33).

use asterion_core::{ExprId, Ty};

use crate::lower::effects::deferred::Stopping;
use crate::lower::effects::later::Left;
use crate::lower::function::Lowering;
use crate::problem::Lowered;
use crate::tree::{Block, Class, LabelId, LocalId, Statement};
use crate::values::{Compared, Comparison, Value};

/// Something around the current code that a way out of it passes.
#[derive(Debug, Clone)]
pub(crate) enum Exit {
    /// A `handle` or `try` in this function, whose code a stop with its token ends.
    Handle(Handled),
    /// A loop, which `break` and `continue` leave.
    Loop(LabelId),
    /// A block with deferred code, in the order of the code (EXP-33).
    Deferred(Vec<ExprId>),
    /// The start of deferred code, which no handler further out can stop (EXP-36).
    Barrier,
    /// A `handle` whose code ran on a fiber, and left it with one of these signals.
    Leave(Vec<Left>),
}

/// A `handle` or `try` in the function that is lowered.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Handled {
    /// Its token, the stop signal that ends it.
    pub(crate) token: LocalId,
    /// The local for its result, which `Declare` made.
    pub(crate) result: LocalId,
    /// The label of the block of its code.
    pub(crate) label: LabelId,
}

/// After the `Let` of a call that can be stopped: passes its stop signal on to the caller.
pub(crate) fn passed_on(value: LocalId, signal: LocalId) -> Statement {
    Statement::Stopped {
        value,
        signal,
        then: Block(vec![Statement::Unwind { value, signal }]),
    }
}

impl Lowering<'_, '_> {
    /// After the `Let` of a call that can be stopped: what happens if it was.
    pub(crate) fn check_stop(&mut self) -> Lowered<()> {
        let value = self.local("stopped", Class::Number)?;
        let signal = self.local("signal", Class::Number)?;
        let (then, ()) = self.block(|this| this.unwind(value, signal))?;
        self.emit(Statement::Stopped {
            value,
            signal,
            then,
        });
        Ok(())
    }

    /// Leaves the code with a stop signal: ends the innermost `handle` of this function whose token
    /// it is, or the function.
    pub(crate) fn unwind(&mut self, value: LocalId, signal: LocalId) -> Lowered<()> {
        let exits = self.exits.clone();
        for (position, exit) in exits.iter().enumerate().rev() {
            match exit {
                Exit::Handle(handled) => self.catch(value, signal, *handled)?,
                Exit::Deferred(_) => {
                    self.run_deferred(position, Some(Stopping { value, signal }))?;
                }
                Exit::Barrier => return self.stopped_deferred_code(),
                Exit::Leave(leaving) => self.leave_through(value, signal, leaving)?,
                Exit::Loop(_) => {}
            }
        }
        self.give_turn()?;
        self.emit(Statement::Unwind { value, signal });
        Ok(())
    }

    /// Ends the code of a `handle` with the value, if the signal is its token.
    fn catch(&mut self, value: LocalId, signal: LocalId, handled: Handled) -> Lowered<()> {
        let Handled {
            token,
            result,
            label,
        } = handled;
        let compared = Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Word,
            left: signal,
            right: token,
        };
        let caught = self.assign("caught", Ty::Bool, compared)?;
        let then = Block(vec![Statement::Set(result, value), Statement::Break(label)]);
        self.emit(Statement::If {
            condition: caught.local,
            then,
            otherwise: Block::default(),
        });
        Ok(())
    }
}
