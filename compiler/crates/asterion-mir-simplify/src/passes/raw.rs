//! Replaces calls of the runtime library that change one element of an array with a raw statement that does the
//! common case in place, and keeps the call for every other case.
//!
//! ```text
//! changed = array_with_owned(array, at, item)
//! ```
//! becomes
//! ```text
//! (done, changed) = try set array[at] = item
//! if done {
//! } else {
//!   after = array_with_owned(changed, at, item)
//!   set changed = after
//! }
//! ```
//!
//! The raw statement asks the same question as `Own::at_once` of the runtime library: the count is one, the
//! array is not a part, and nobody took places behind its elements. It also checks the room or the position and
//! the kind of the array. If any of them does not hold, it changes nothing and gives zero, so the call does what
//! it did before. The statement takes the array over, so the reference counts give a borrowed array its own
//! reference first, and the raw statement then leaves the copy to the call. This pass runs after the simplifier,
//! so that the simplifier still sees the calls of `push` and `concat`, and it does not run for a debugger.

use std::mem;

use asterion_abi::RuntimeFunction;
use asterion_mir::change;
use asterion_mir::{Block, Class, Function, Holds, Local, LocalId, Program, Statement, Value};

/// Replaces the calls in a whole program.
#[must_use]
pub fn in_place(mut program: Program) -> Program {
    for function in &mut program.functions {
        replace(function);
    }
    program
}

/// Replaces the calls in one function.
fn replace(function: &mut Function) {
    let mut locals = mem::take(&mut function.locals);
    let body = mem::take(&mut function.body);
    let mut raw = Raw {
        locals: &mut locals,
    };
    function.body = raw.block(body);
    function.locals = locals;
}

struct Raw<'locals> {
    locals: &'locals mut Vec<Local>,
}

impl Raw<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let statements = statements.into_iter().flat_map(|mut statement| {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            self.statement(statement)
        });
        Block(statements.collect())
    }

    fn statement(&mut self, statement: Statement) -> Vec<Statement> {
        let Statement::Let(result, Value::Runtime(function, arguments)) = statement else {
            return vec![statement];
        };
        let unchanged = || Statement::Let(result, Value::Runtime(function, arguments.clone()));
        let Some(tried) = attempt(function, &arguments) else {
            return vec![unchanged()];
        };
        let Some((changed, after)) = self.beside(result) else {
            return vec![unchanged()];
        };
        let raw = match tried {
            Attempt::Set {
                array,
                position,
                first,
                second,
            } => Statement::TrySet {
                changed,
                result,
                array,
                position,
                first,
                second,
            },
            Attempt::Push {
                array,
                first,
                second,
                objects,
            } => Statement::TryPush {
                changed,
                result,
                array,
                first,
                second,
                objects,
            },
        };
        let mut fallback = arguments;
        if let Some(first) = fallback.first_mut() {
            *first = result;
        }
        let otherwise = Block(vec![
            Statement::Let(after, Value::Runtime(function, fallback)),
            Statement::Set(result, after),
        ]);
        vec![
            raw,
            Statement::If {
                condition: changed,
                then: Block::default(),
                otherwise,
            },
        ]
    }

    /// Two new locals: whether the change happened, and the array of the call that goes the rare way.
    fn beside(&mut self, result: LocalId) -> Option<(LocalId, LocalId)> {
        let template = usize::try_from(result.0).ok()?;
        let template = self.locals.get(template)?.clone();
        let changed = u32::try_from(self.locals.len()).ok()?;
        let after = changed.checked_add(1)?;
        self.locals.push(Local {
            name: "tried".to_owned(),
            class: Class::Number,
            site: template.site,
            holds: Holds::Value,
        });
        self.locals.push(Local {
            name: template.name,
            class: template.class,
            site: template.site,
            holds: template.holds,
        });
        Some((LocalId(changed), LocalId(after)))
    }
}

enum Attempt {
    Set {
        array: LocalId,
        position: LocalId,
        first: LocalId,
        second: Option<LocalId>,
    },
    Push {
        array: LocalId,
        first: LocalId,
        second: Option<LocalId>,
        objects: Option<LocalId>,
    },
}

fn attempt(function: RuntimeFunction, arguments: &[LocalId]) -> Option<Attempt> {
    use RuntimeFunction as Runtime;
    match (function, arguments) {
        (Runtime::ArrayPushOwned, &[array, first, objects]) => Some(Attempt::Push {
            array,
            first,
            second: None,
            objects: Some(objects),
        }),
        (Runtime::ArrayPushOwnedWide, &[array, first, second]) => Some(Attempt::Push {
            array,
            first,
            second: Some(second),
            objects: None,
        }),
        (Runtime::ArrayWithOwned, &[array, position, first]) => Some(Attempt::Set {
            array,
            position,
            first,
            second: None,
        }),
        (Runtime::ArrayWithOwnedWide, &[array, position, first, second]) => Some(Attempt::Set {
            array,
            position,
            first,
            second: Some(second),
        }),
        _ => None,
    }
}
