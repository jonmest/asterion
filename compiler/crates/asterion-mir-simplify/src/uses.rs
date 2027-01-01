//! How often a function gives each of its locals a value, and what it does with the value.

use std::collections::BTreeSet;

use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, Function, LocalId, Statement, Value};

/// What a function does with one local.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Use {
    /// How many `Let`s and `Stopped`s give it a value, and the caller if it is a parameter.
    pub(crate) lets: u32,
    /// How many `Declare`s it has.
    pub(crate) declares: u32,
    /// How many `Set`s give it a value.
    pub(crate) sets: u32,
    /// How often something reads it.
    pub(crate) reads: u32,
    /// How many of these are the value of a `Set` or of an `Unwind`.
    pub(crate) passed: u32,
    /// Whether something hands its value over, which for a local without counts passes on a reference.
    pub(crate) is_handed_over: bool,
}

/// The uses of all locals of a function.
#[derive(Debug, Default)]
pub(crate) struct Uses(Vec<Use>);

impl Uses {
    pub(crate) fn of(function: &Function) -> Self {
        let mut uses = Self(vec![Use::default(); function.locals.len()]);
        for parameter in &function.parameters {
            uses.change(*parameter, |found| found.lets += 1);
        }
        uses.scan(&function.body);
        uses
    }

    pub(crate) fn of_local(&self, LocalId(local): LocalId) -> Use {
        let position = usize::try_from(local).ok();
        let found = position.and_then(|position| self.0.get(position));
        found.copied().unwrap_or_default()
    }

    /// Whether a local has one value for as long as it is there: then another one with the same value can stand
    /// for it.
    pub(crate) fn is_fixed(&self, local: LocalId) -> bool {
        let found = self.of_local(local);
        found.lets == 1 && found.declares == 0 && found.sets == 0
    }

    fn change(&mut self, LocalId(local): LocalId, change: impl FnOnce(&mut Use)) {
        let position = usize::try_from(local).ok();
        if let Some(found) = position.and_then(|position| self.0.get_mut(position)) {
            change(found);
        }
    }

    fn scan(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.note(statement);
            for inner in blocks::inner_blocks(statement) {
                self.scan(inner);
            }
        }
    }

    fn note(&mut self, statement: &Statement) {
        match statement {
            Statement::Let(local, value) => {
                self.change(*local, |found| found.lets += 1);
                for read in blocks::locals_read(value) {
                    self.change(read, |found| found.reads += 1);
                }
                self.note_kept(value);
            }
            Statement::Declare(local) => self.change(*local, |found| found.declares += 1),
            Statement::Set(local, value) => {
                self.change(*local, |found| found.sets += 1);
                self.change(*value, |found| {
                    found.reads += 1;
                    found.passed += 1;
                    found.is_handed_over = true;
                });
            }
            Statement::Unwind { value, signal } => {
                self.change(*value, |found| {
                    found.reads += 1;
                    found.passed += 1;
                    found.is_handed_over = true;
                });
                self.change(*signal, |found| found.reads += 1);
            }
            Statement::SetGlobal(_, value) | Statement::Return(value) => self.hand_over(*value),
            Statement::Further(values) => {
                for value in values {
                    self.hand_over(*value);
                }
            }
            Statement::SetField { object, value, .. } => {
                self.change(*object, |found| found.reads += 1);
                self.hand_over(*value);
            }
            Statement::Panic(message, _) => self.hand_over(*message),
            Statement::If {
                condition: local, ..
            }
            | Statement::Switch { value: local, .. }
            | Statement::Dup(local)
            | Statement::Drop(local) => self.change(*local, |found| found.reads += 1),
            Statement::Stopped { value, signal, .. } => {
                self.change(*value, |found| found.lets += 1);
                self.change(*signal, |found| found.lets += 1);
            }
            Statement::TrySet { .. } | Statement::TryPush { .. } => {
                self.try_array(statement);
            }
            Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_) => {}
        }
    }

    fn try_array(&mut self, statement: &Statement) {
        let (changed, result, operands) = if let Statement::TrySet {
            changed,
            result,
            array,
            position,
            first,
            second,
        } = statement
        {
            let mut operands = vec![*array, *position, *first];
            operands.extend(second);
            (*changed, *result, operands)
        } else if let Statement::TryPush {
            changed,
            result,
            array,
            first,
            second,
            objects,
        } = statement
        {
            let mut operands = vec![*array, *first];
            operands.extend(second);
            operands.extend(objects);
            (*changed, *result, operands)
        } else {
            return;
        };
        self.change(changed, |found| found.lets += 1);
        self.change(result, |found| found.lets += 1);
        for local in operands.iter().copied() {
            self.change(local, |found| found.reads += 1);
        }
        if let Some(array) = operands.first() {
            self.change(*array, |found| {
                found.passed += 1;
                found.is_handed_over = true;
            });
        }
    }

    fn hand_over(&mut self, local: LocalId) {
        self.change(local, |found| {
            found.reads += 1;
            found.is_handed_over = true;
        });
    }

    /// Two functions of the runtime library take over the value of a stop, which is in a local without counts.
    fn note_kept(&mut self, value: &Value) {
        if let Value::Runtime(function, arguments) = value
            && ownership::takes_stop(*function)
            && let Some(stop) = arguments.first()
        {
            self.change(*stop, |found| found.is_handed_over = true);
        }
    }
}

/// The variables that a function only sets to 0 or 1: to the answer of a comparison, or to one of these numbers.
pub(crate) fn conditions(function: &Function, uses: &Uses) -> BTreeSet<LocalId> {
    let mut answers = BTreeSet::new();
    let mut sets = Vec::new();
    let mut left = vec![&function.body];
    while let Some(Block(statements)) = left.pop() {
        for statement in statements {
            if let Statement::Set(local, value) = statement {
                sets.push((*local, *value));
            }
            if let Statement::Let(
                local,
                Value::Compare { .. } | Value::Not(_) | Value::Number(0 | 1),
            ) = statement
                && uses.is_fixed(*local)
            {
                answers.insert(*local);
            }
            left.extend(blocks::inner_blocks(statement));
        }
    }
    let mut found: BTreeSet<LocalId> = sets.iter().map(|(local, _)| *local).collect();
    found.retain(|local| uses.of_local(*local).lets == 0);
    for (local, value) in sets {
        if !answers.contains(&value) {
            found.remove(&local);
        }
    }
    found
}
