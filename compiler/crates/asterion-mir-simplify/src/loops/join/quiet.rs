//! Turns each panic of some code into a jump. Whoever jumps there runs the code again as it was, which then panics with
//! the right message, at the right place, and with the right calls.

use std::mem;

use asterion_mir::change;
use asterion_mir::{Block, Class, Holds, LabelId, Local, Statement, Unfit, Value};

use crate::fresh::Into;
use crate::loops::join::scan;

/// Changes some code, whose panics then leave the block with the label `again`. `None` if there are too many locals.
pub(super) fn quiet(
    statements: Vec<Statement>,
    again: LabelId,
    into: &mut Into<'_>,
) -> Option<Vec<Statement>> {
    if scan::always_fails(&statements) {
        return Some(vec![Statement::Break(again)]);
    }
    let mut output = Vec::new();
    let mut left = statements.into_iter().peekable();
    while let Some(mut statement) = left.next() {
        if let Statement::Let(_, value) = &mut statement
            && let Value::Arithmetic { number, unfit, .. } | Value::Negate { number, unfit, .. } =
                value
            && !number.is_float()
            && *unfit != Unfit::Stops
        {
            *unfit = Unfit::Stops;
            left.next_if(|next| matches!(next, Statement::Stopped { .. }));
            output.push(statement);
            output.push(jump(again, into)?);
            continue;
        }
        for Block(inner) in change::inner_blocks(&mut statement) {
            *inner = quiet(mem::take(inner), again, into)?;
        }
        output.push(statement);
    }
    Some(output)
}

/// What happens if the result of the calculation before it does not fit.
fn jump(again: LabelId, into: &mut Into<'_>) -> Option<Statement> {
    let mut number = |name: &str| {
        into.local(Local {
            name: name.to_owned(),
            class: Class::Number,
            site: None,
            holds: Holds::Value,
        })
    };
    Some(Statement::Stopped {
        value: number("nothing")?,
        signal: number("signal")?,
        then: Block(vec![Statement::Break(again)]),
    })
}
