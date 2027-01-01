//! Leads the ends of the code of a function to where they went before it came to a call.

use std::mem;

use asterion_abi::{Returns, RuntimeFunction};
use asterion_mir::{
    Block, Class, Holds, LabelId, Local, LocalId, SiteId, Statement, Value, change, ownership,
};

use super::calls::site_of;
use super::checks::PassedOn;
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
    /// What the check of the call does not have to know of.
    pub(super) passed_on: PassedOn,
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
        let unchecked: Vec<bool> = (0..statements.len())
            .map(|position| ownership::is_unchecked(&statements, position))
            .collect();
        for (mut statement, is_unchecked) in statements.into_iter().zip(unchecked) {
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
                (Statement::Let(_, value), Some(stop)) if is_unchecked => {
                    let is_led = stop.passed_on == PassedOn::Nothing || !only_panics(value);
                    output.push(statement);
                    if is_led && let Some(into) = checks.as_deref_mut() {
                        output.extend(stop.check(into));
                    }
                }
                (Statement::Panic(message, site), Some(stop)) => {
                    if stop.passed_on == PassedOn::Nothing
                        && !is_raised(&output)
                        && let Some(into) = checks.as_deref_mut()
                    {
                        output.extend(stop.raise(*message, *site, into).into_iter().flatten());
                    }
                    // It says that the code goes no further.
                    output.push(statement);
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

    /// A panic that leads to where the call would, as the lowering writes one with deferred code around it. The code after
    /// the check runs that.
    fn raise(
        self,
        message: LocalId,
        site: Option<SiteId>,
        into: &mut Into<'_>,
    ) -> Option<[Statement; 2]> {
        let raised = into.local(Local {
            name: "raised".to_owned(),
            class: Class::Number,
            site: site.or_else(|| site_of(into.locals, message)),
            holds: Holds::Value,
        })?;
        let panic = Value::Runtime(RuntimeFunction::Panic, vec![message]);
        Some([Statement::Let(raised, panic), self.check(into)?])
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

/// Whether nothing but a panic stops a value.
fn only_panics(value: &Value) -> bool {
    matches!(
        value,
        Value::Arithmetic { .. } | Value::Negate { .. } | Value::Bits { .. }
    ) || matches!(value, Value::Runtime(function, _) if function.returns() == Returns::Panic)
}

/// Whether the last statements are a panic that leads somewhere.
fn is_raised(statements: &[Statement]) -> bool {
    matches!(
        statements,
        [
            ..,
            Statement::Let(_, Value::Runtime(RuntimeFunction::Panic, _)),
            Statement::Stopped { .. },
        ]
    )
}
