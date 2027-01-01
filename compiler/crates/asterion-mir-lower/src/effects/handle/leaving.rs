//! Leaving the code of a `handle` that runs on a fiber, with a stop signal (ARC-26): `return`, and
//! `break` or `continue` of a loop around the `handle`.

use asterion_core::{Body, Expr, ExprId, LoopId, Ty};

use crate::code::children;
use crate::code::function::{Lowering, Valued};
use crate::effects::Target;
use crate::problem::Lowered;
use asterion_mir::{Block, Class, LocalId, Statement};
use asterion_mir::{Compared, Comparison, Value};

/// A way out of the code of a `handle` on a fiber into the function around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeaveTarget {
    /// `return` from the function.
    Return,
    /// `break` out of a loop around the `handle`.
    Break(LoopId),
    /// `continue` with a loop around the `handle`.
    Continue(LoopId),
}

/// A way out of the code of a `handle` on a fiber, and the stop signal that takes it: the code
/// stops with the signal, and the function around the `handle` goes on that way.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Left {
    pub(super) target: LeaveTarget,
    pub(super) token: LocalId,
}

impl Lowering<'_, '_> {
    /// A new stop signal for each way out of the code of a `handle` on a fiber.
    pub(super) fn leaving_tokens(&mut self, targets: &[LeaveTarget]) -> Lowered<Vec<Left>> {
        let mut leaving = Vec::new();
        for target in targets {
            // Only the code of the `handle` stops with it, and never a task, whose code is a
            // closure that cannot leave the function around it.
            let token = self.local_value("token", Class::Number, Value::Token(Class::Number))?;
            leaving.push(Left {
                target: *target,
                token,
            });
        }
        Ok(leaving)
    }

    /// The signal that leaves the code of a `handle` on a fiber this way, if this is such code and
    /// the way leads out of it.
    pub(crate) fn leaving_token(&self, target: LeaveTarget) -> Option<LocalId> {
        let inside = match target {
            LeaveTarget::Return => false,
            LeaveTarget::Break(id) | LeaveTarget::Continue(id) => self.has_loop(id),
        };
        if inside {
            return None;
        }
        let found = self.leaving.iter().find(|left| left.target == target);
        found.map(|left| left.token)
    }

    /// Leaves the code of a `handle` on a fiber with a signal, and the value of `return`.
    pub(crate) fn leave_handle(
        &mut self,
        token: LocalId,
        value: Option<LocalId>,
    ) -> Lowered<Valued> {
        let value = match value {
            Some(value) => value,
            None => self.number(Ty::Unit, 0)?.local()?,
        };
        self.unwind(value, token)?;
        self.never()
    }

    /// Around a `handle` on a fiber: goes on the way out that the signal stands for, if it is one
    /// of those of its code.
    pub(crate) fn leave_through(
        &mut self,
        value: LocalId,
        signal: LocalId,
        leaving: &[Left],
    ) -> Lowered<()> {
        for left in leaving {
            let compared = Value::Compare {
                operator: Comparison::Equal,
                compared: Compared::Word,
                left: signal,
                right: left.token,
            };
            let taken = self.assign("taken", Ty::Bool, compared)?;
            let (then, ()) = self.block(|this| this.leave_to(left.target, value))?;
            self.emit(Statement::If {
                condition: taken.local()?,
                then,
                otherwise: Block::default(),
            });
        }
        Ok(())
    }

    /// Goes on a way out in the function around a `handle` on a fiber. If this is the code of another
    /// such `handle`, the way can lead out of it as well, with the signal of that one.
    fn leave_to(&mut self, target: LeaveTarget, value: LocalId) -> Lowered<()> {
        if let Some(token) = self.leaving_token(target) {
            let left = self.exits.pop();
            let unwound = self.unwind(value, token);
            self.exits.extend(left);
            return unwound;
        }
        let statement = match target {
            LeaveTarget::Return => {
                self.leave_deferred(Target::Function)?;
                Statement::Return(value)
            }
            LeaveTarget::Break(id) => {
                let label = self.loop_label(id);
                self.leave_deferred(Target::Loop(label))?;
                Statement::Break(label)
            }
            LeaveTarget::Continue(id) => {
                let label = self.loop_label(id);
                self.leave_deferred(Target::Loop(label))?;
                if let Some(block) = self.continue_block(id) {
                    Statement::Break(block)
                } else {
                    Statement::Continue(label)
                }
            }
        };
        self.emit(statement);
        Ok(())
    }
}

/// The ways out of code into the function around it: `return`, and `break` or `continue` of a
/// loop around the code.
pub(super) fn leaves(body: &Body, value: ExprId) -> Vec<LeaveTarget> {
    let mut loops = Vec::new();
    let mut leaving = Vec::new();
    let mut left = vec![value];
    while let Some(id) = left.pop() {
        let expression = &body.expressions[id];
        if let Expr::Closure { .. } = expression {
            continue;
        }
        if let Expr::Return(_) = expression {
            leaving.push(LeaveTarget::Return);
        }
        if let Expr::Loop { id, .. } = expression {
            loops.push(*id);
        }
        if let Expr::Break(id) = expression {
            leaving.push(LeaveTarget::Break(*id));
        }
        if let Expr::Continue(id) = expression {
            leaving.push(LeaveTarget::Continue(*id));
        }
        left.extend(children::children(expression));
    }
    let mut found: Vec<LeaveTarget> = Vec::new();
    for target in leaving {
        let inside = match target {
            LeaveTarget::Return => false,
            LeaveTarget::Break(id) | LeaveTarget::Continue(id) => loops.contains(&id),
        };
        if !inside && !found.contains(&target) {
            found.push(target);
        }
    }
    found
}
