//! Where the ends of a function lead whose code came to the place of a call.

use std::mem;

use asterion_mir::change;
use asterion_mir::ownership;
use asterion_mir::{Block, Class, Holds, LabelId, Local, LocalId, Statement};

use crate::fresh::Into;

/// Where the ends of the code go.
#[derive(Clone, Copy)]
pub(super) struct Ends {
    pub(super) result: LocalId,
    pub(super) exit: LabelId,
    pub(super) stop: Option<Stop>,
}

#[derive(Clone, Copy)]
pub(super) struct Stop {
    pub(super) value: LocalId,
    pub(super) signal: LocalId,
    pub(super) label: LabelId,
}

impl Ends {
    /// The code whose ends lead to where the call would. With `checks`, each value that can panic is checked, as
    /// the `Stopped` after the call checked the whole call.
    pub(super) fn lead(
        &mut self,
        Block(statements): Block,
        mut checks: Option<&mut Into<'_>>,
    ) -> Block {
        let mut output = Vec::new();
        let mut left = statements.into_iter().peekable();
        while let Some(mut statement) = left.next() {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.lead(mem::take(inner), checks.as_deref_mut());
            }
            match (&statement, self.stop) {
                (Statement::Return(value), _) => {
                    output.push(Statement::Set(self.result, *value));
                    output.push(Statement::Break(self.exit));
                }
                (Statement::Unwind { value, signal }, Some(stop)) => {
                    output.extend(stop.with(*value, *signal));
                }
                (Statement::Let(_, value), Some(stop)) if ownership::gives_signal(value) => {
                    output.push(statement);
                    let is_checked = matches!(left.peek(), Some(Statement::Stopped { .. }));
                    if !is_checked && let Some(into) = checks.as_deref_mut() {
                        output.extend(stop.check(into));
                    }
                }
                _ => output.push(statement),
            }
        }
        Block(output)
    }
}

impl Stop {
    fn with(self, value: LocalId, signal: LocalId) -> [Statement; 3] {
        [
            Statement::Set(self.value, value),
            Statement::Set(self.signal, signal),
            Statement::Break(self.label),
        ]
    }

    fn check(self, into: &mut Into<'_>) -> Option<Statement> {
        let mut number = |name: &str| {
            into.local(Local {
                name: name.to_owned(),
                class: Class::Number,
                site: None,
                holds: Holds::Value,
            })
        };
        let (value, signal) = (number("stopped")?, number("signal")?);
        Some(Statement::Stopped {
            value,
            signal,
            then: Block(self.with(value, signal).into()),
        })
    }
}
