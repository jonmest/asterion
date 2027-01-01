//! Makes the two functions of a clause that goes on after `resume`.

use std::collections::BTreeSet;
use std::mem;

use asterion_abi::RuntimeFunction;
use asterion_mir::change;
use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, Holds, LabelId, Local, LocalId, Statement,
    Taken, Value,
};

use super::needs::Needs;
use crate::context::Context;
use crate::problem::{Feature, Lowered, Problem};

/// Defines the clause `id` and its rests. `rests` is the local with the list of its `handle`.
pub(crate) fn define(
    context: &mut Context<'_>,
    id: FunctionId,
    clause: Function,
    rests: LocalId,
) -> Lowered<()> {
    let mut locals = clause.locals;
    let value = new_local(&mut locals, "value", Class::Number)?;
    let signal = new_local(&mut locals, "signal", Class::Number)?;
    let mut apart = Apart {
        context,
        name: format!("rest of {}", clause.name),
        locals,
        rests,
        gave: [value, signal],
    };
    let body = apart.block(clause.body, &After::Nothing)?;
    let locals = apart.locals;
    let clause = Function {
        locals,
        body,
        ..clause
    };
    context.define(id, clause)
}

/// What comes after a block of the clause.
enum After<'code> {
    /// The end of the function.
    Nothing,
    /// Another round of a loop.
    Round,
    /// The statements after the one that the block is in, and what comes after those.
    Statements {
        /// The label of that statement, if it is a block that a `Break` leaves.
        label: Option<LabelId>,
        statements: &'code [Statement],
        after: &'code After<'code>,
    },
}

impl After<'_> {
    /// The code from the end of `block` on.
    fn with(&self, mut block: Block) -> Lowered<Block> {
        let mut around = self;
        loop {
            match around {
                After::Nothing => return Ok(block),
                After::Round => return Err(Problem::Broken("`resume` in a loop")),
                After::Statements {
                    label,
                    statements,
                    after,
                } => {
                    if let Some(label) = label {
                        block = Block(vec![Statement::Labeled(*label, block)]);
                    }
                    if !ends(&block) {
                        block.0.extend(statements.iter().cloned());
                    }
                    around = after;
                }
            }
        }
    }
}

/// Whether nothing comes to the end of a block.
fn ends(Block(statements): &Block) -> bool {
    matches!(
        statements.last(),
        Some(
            Statement::Break(_)
                | Statement::Continue(_)
                | Statement::Return(_)
                | Statement::Unwind { .. }
                | Statement::Panic(..)
        )
    )
}

struct Apart<'context, 'core> {
    context: &'context mut Context<'core>,
    /// The name of the rests.
    name: String,
    /// The locals of the clause.
    locals: Vec<Local>,
    rests: LocalId,
    /// What every rest gets: the value and the stop signal that the code of the `handle` gave.
    gave: [LocalId; 2],
}

impl Apart<'_, '_> {
    /// The part of a block that runs where the operation happens.
    fn block(&mut self, Block(statements): Block, after: &After<'_>) -> Lowered<Block> {
        let mut first = Vec::new();
        // Where the rest goes into the list, and the answer of the clause.
        let mut added = None;
        let mut left = statements.into_iter();
        while let Some(mut statement) = left.next() {
            if let Some(call) = added_in(&statement) {
                added = Some((first.len(), call));
            } else if let Statement::Let(resumed, Value::Runtime(RuntimeFunction::Rested, _)) =
                statement
                && let Some((at, call)) = added
            {
                let given = Value::Runtime(RuntimeFunction::Rested, self.gave.to_vec());
                let mut rest = vec![Statement::Let(resumed, given)];
                rest.extend(left);
                let adds = self.rest(after.with(Block(rest))?, call)?;
                first.splice(at..=at, adds);
                first.push(Statement::Return(call.answer));
                return Ok(Block(first));
            } else if let Statement::Return(value) = statement {
                // It did not call `resume`, so this is the result of the `handle`.
                let signal = self.rests;
                statement = Statement::Unwind { value, signal };
            } else {
                self.inside(&mut statement, left.as_slice(), after)?;
            }
            first.push(statement);
        }
        Ok(Block(first))
    }

    /// The same for the blocks in a statement, which `following` comes after.
    fn inside(
        &mut self,
        statement: &mut Statement,
        following: &[Statement],
        after: &After<'_>,
    ) -> Lowered<()> {
        let is_loop = matches!(statement, Statement::Loop(..));
        let label = if let Statement::Labeled(label, _) = statement {
            Some(*label)
        } else {
            None
        };
        for block in change::inner_blocks(statement) {
            let next = if is_loop {
                After::Round
            } else {
                After::Statements {
                    label,
                    statements: following,
                    after,
                }
            };
            let taken = mem::take(block);
            *block = self.block(taken, &next)?;
        }
        Ok(())
    }

    /// Makes a function of the code after `resume`, and gives back what puts it into the list.
    fn rest(&mut self, mut code: Block, call: Call) -> Lowered<Vec<Statement>> {
        let id = self.context.reserve()?;
        let mut rest = Rest {
            locals: self.locals.clone(),
            changed: BTreeSet::new(),
            start: Vec::new(),
        };
        let itself = rest.local("closure", Class::Object)?;
        let handlers = rest.local("handlers", Class::Number)?;
        let [value, signal] = self.gave;
        let needs = Needs::of(&code, &self.locals, &self.gave);
        rest.changed = needs.changed;
        for local in needs.declared {
            rest.start.push(Statement::Declare(local));
        }
        // The first two numbers go along as they are.
        let (numbers, others): (Vec<_>, Vec<_>) = needs
            .read
            .into_iter()
            .partition(|local| self.is_number(*local));
        let mut numbers = numbers.into_iter();
        let mut parameters = vec![itself, handlers, value, signal];
        let mut given = Vec::new();
        for _ in 0..2 {
            let parameter = rest.local("number", Class::Number)?;
            parameters.push(parameter);
            let number = numbers.next();
            if let Some(number) = number {
                rest.read(number, Value::Copy(parameter))?;
            }
            given.push(number);
        }
        let kept: Vec<LocalId> = numbers.chain(others).collect();
        for (field, local) in (1..).zip(&kept) {
            rest.read(*local, Value::Field(itself, field))?;
        }
        rest.start.append(&mut code.0);
        let function = Function {
            name: self.name.clone(),
            convention: Convention::Code,
            parameters,
            taken: Taken::NOTHING,
            further: Vec::new(),
            locals: rest.locals,
            body: Block(rest.start),
        };
        self.context.define(id, function)?;
        self.adds(id, kept, given, call)
    }

    /// Puts a rest into the list, with what it needs. The place of `resume` stays with the local of the call, for the calls
    /// that a panic lists.
    fn adds(
        &mut self,
        id: FunctionId,
        kept: Vec<LocalId>,
        given: Vec<Option<LocalId>>,
        call: Call,
    ) -> Lowered<Vec<Statement>> {
        let closure = new_local(&mut self.locals, "rest", Class::Object)?;
        let value = if kept.is_empty() {
            Value::Static(self.context.static_closure(id)?)
        } else {
            Value::Closure(id, kept)
        };
        let mut statements = vec![Statement::Let(closure, value)];
        let mut arguments = vec![self.rests, closure];
        for number in given {
            let number = if let Some(number) = number {
                number
            } else {
                let none = new_local(&mut self.locals, "none", Class::Number)?;
                statements.push(Statement::Let(none, Value::Number(0)));
                none
            };
            arguments.push(number);
        }
        arguments.push(call.operation);
        let value = Value::Runtime(RuntimeFunction::RestsAdd, arguments);
        statements.push(Statement::Let(call.local, value));
        Ok(statements)
    }

    /// Whether a local holds a number and nothing else, so that it needs no count.
    fn is_number(&self, LocalId(local): LocalId) -> bool {
        let place = usize::try_from(local).ok();
        let local = place.and_then(|place| self.locals.get(place));
        local.is_some_and(|local| local.class == Class::Number && local.holds == Holds::Value)
    }
}

/// The function of a rest, as far as it is there.
struct Rest {
    locals: Vec<Local>,
    /// The locals of the clause that it gives other values.
    changed: BTreeSet<LocalId>,
    /// What it does before the code after `resume`.
    start: Vec<Statement>,
}

impl Rest {
    fn local(&mut self, name: &str, class: Class) -> Lowered<LocalId> {
        new_local(&mut self.locals, name, class)
    }

    /// Gives a local of the clause the value that `value` reads.
    fn read(&mut self, local: LocalId, value: Value) -> Lowered<()> {
        if !self.changed.contains(&local) {
            self.start.push(Statement::Let(local, value));
            return Ok(());
        }
        let place = usize::try_from(local.0).ok();
        let before = place.and_then(|place| self.locals.get(place)).cloned();
        let before = before.ok_or(Problem::Broken("a local that does not exist"))?;
        let read = self.local(&before.name, before.class)?;
        self.start.push(Statement::Let(read, value));
        self.start.push(Statement::Declare(local));
        self.start.push(Statement::Set(local, read));
        Ok(())
    }
}

fn new_local(locals: &mut Vec<Local>, name: &str, class: Class) -> Lowered<LocalId> {
    let id = u32::try_from(locals.len()).map_err(|_| Problem::NotYet(Feature::LargeProgram))?;
    locals.push(Local {
        name: name.to_owned(),
        class,
        site: None,
        holds: Holds::Value,
    });
    Ok(LocalId(id))
}

/// The call that puts the rest of a clause into the list, as `later.rs` leaves it.
#[derive(Clone, Copy)]
struct Call {
    /// Its local, which has the place of `resume`.
    local: LocalId,
    /// The name of the operation.
    operation: LocalId,
    /// The answer of the clause.
    answer: LocalId,
}

fn added_in(statement: &Statement) -> Option<Call> {
    if let Statement::Let(local, Value::Runtime(RuntimeFunction::RestsAdd, arguments)) = statement
        && let [_, operation, answer] = arguments.as_slice()
    {
        Some(Call {
            local: *local,
            operation: *operation,
            answer: *answer,
        })
    } else {
        None
    }
}
