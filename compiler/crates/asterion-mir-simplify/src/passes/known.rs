//! Replaces what is known: a copy by what it copies, a field of an object that the function made by the value that
//! went into it, the variant of such an object by its number, a call of a closure that the function made by a call
//! of its function, a handler that it made by that handler, and an `if` whose condition is known by the block that
//! runs.
//!
//! All of this holds because values never change. What can change is left alone: a local that gets several values,
//! and the field of a cell.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::change;
use asterion_mir::ownership;
use asterion_mir::{
    Block, Class, Compared, Comparison, Function, Holds, Local, LocalId, Statement, Static,
    StaticId, TypeBit, Value,
};

use crate::fresh;
use crate::passes::tidy;
use crate::uses::{self, Uses};

/// Something that is read from an object, or from a variable that can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Read {
    Copy,
    Field(u32),
    Tag,
    Length,
}

/// Changes a function, and says whether it did.
pub(crate) fn replace(function: &mut Function, statics: &[Static]) -> bool {
    let uses = Uses::of(function);
    let conditions = uses::conditions(function, &uses);
    let body = mem::take(&mut function.body);
    let mut known = Known {
        statics,
        uses,
        stopped: BTreeSet::new(),
        conditions,
        values: vec![None; function.locals.len()],
        same: vec![None; function.locals.len()],
        locals: &mut function.locals,
        read: BTreeMap::new(),
        learned: Vec::new(),
        facts: Vec::new(),
        has_changed: false,
    };
    let Block(body) = known.block(body);
    let classes = known.classes();
    let has_changed = known.has_changed || classes;
    function.body = Block(body);
    has_changed
}

/// What is known of the locals of a function at some place in it.
pub(crate) struct Known<'function> {
    statics: &'function [Static],
    pub(crate) uses: Uses,
    /// The values that stops carry. Each has the one reference to it, which goes on only once.
    stopped: BTreeSet<LocalId>,
    /// The variables that are 0 or 1 whenever they have a value.
    pub(crate) conditions: BTreeSet<LocalId>,
    /// The values of the locals that have one, so far.
    values: Vec<Option<Value>>,
    /// The local that stands for each one that is gone.
    same: Vec<Option<LocalId>>,
    locals: &'function mut [Local],
    /// The locals that hold what was read already, on every way that comes here.
    read: BTreeMap<(LocalId, Read), LocalId>,
    /// The locals of which a branch taught a number, with what was known before.
    learned: Vec<(LocalId, Option<Value>)>,
    /// What a branch that goes on taught about a comparison.
    facts: Vec<(Value, u64)>,
    has_changed: bool,
}

fn position(LocalId(local): LocalId) -> usize {
    usize::try_from(local).unwrap_or(usize::MAX)
}

impl Known<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let read = self.read.clone();
        let learned = self.learned.len();
        let mut output = Vec::new();
        for statement in statements {
            self.statement(statement, &mut output);
        }
        self.read = read;
        self.forget_from(learned);
        Block(output)
    }

    fn statement(&mut self, mut statement: Statement, output: &mut Vec<Statement>) {
        for local in change::locals_used(&mut statement) {
            self.rename(local);
        }
        self.look_through(&mut statement);
        match statement {
            Statement::Let(local, value) => self.define(local, value, output),
            Statement::If {
                condition,
                then,
                otherwise,
            } => {
                self.branches(condition, then, otherwise, output);
            }
            Statement::Switch { value, cases } => self.switch(value, cases, output),
            Statement::Loop(label, body) => {
                // What a round changes is not known at the start of the next one.
                self.forget_set(&[&body]);
                let body = self.block(body);
                output.push(Statement::Loop(label, body));
            }
            Statement::Labeled(label, body) => {
                let body = self.block(body);
                self.forget_set(&[&body]);
                output.push(Statement::Labeled(label, body));
            }
            Statement::Stopped {
                value,
                signal,
                then,
            } => {
                self.stopped.insert(value);
                let then = self.block(then);
                self.forget_set(&[&then]);
                output.push(Statement::Stopped {
                    value,
                    signal,
                    then,
                });
            }
            Statement::Set(local, value) => {
                self.read.remove(&(local, Read::Copy));
                // The variable has the reference of a stop from here on, and the local has it no more.
                let stays = self.uses.is_fixed(value) && !self.stopped.contains(&value);
                if stays && self.class(local) == self.class(value) {
                    self.read.insert((local, Read::Copy), value);
                }
                output.push(statement);
            }
            s @ (Statement::TrySet { .. } | Statement::TryPush { .. }) => self.raw(&s, output),
            Statement::Declare(_)
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::SetField { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => output.push(statement),
        }
    }

    fn raw(&mut self, statement: &Statement, output: &mut Vec<Statement>) {
        if let Statement::TrySet {
            changed, result, ..
        }
        | Statement::TryPush {
            changed, result, ..
        } = statement
        {
            self.read.remove(&(*changed, Read::Copy));
            self.read.remove(&(*result, Read::Copy));
        }
        output.push(statement.clone());
    }

    /// Reads what a variable was set to in place of the variable, where it is only calculated with or asked for. What
    /// is handed over stays: a number can stand for the one reference that a stop signal brings.
    fn look_through(&mut self, statement: &mut Statement) {
        let only_reads = match statement {
            Statement::Let(_, value) => {
                !ownership::runs_code(value) && ownership::taken_over(value).is_empty()
            }
            Statement::If { .. } | Statement::Switch { .. } => true,
            Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Further(_)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => false,
        };
        if !only_reads {
            return;
        }
        for local in change::locals_used(statement) {
            let found = self.read.get(&(*local, Read::Copy)).copied();
            let is_number = |local| self.class(local) == Some(Class::Number);
            if let Some(found) = found.filter(|found| is_number(*local) && is_number(*found)) {
                *local = found;
                self.has_changed = true;
            }
        }
    }

    fn branches(
        &mut self,
        condition: LocalId,
        then: Block,
        otherwise: Block,
        output: &mut Vec<Statement>,
    ) {
        if let Some(number) = self.number(condition) {
            self.put(if number == 0 { otherwise } else { then }, output);
            return;
        }
        let then = self.block_if(condition, 1, then);
        let otherwise = self.block_if(condition, 0, otherwise);
        self.forget_set(&[&then, &otherwise]);
        // Only one way goes on.
        match (tidy::falls(&then.0), tidy::falls(&otherwise.0)) {
            (true, false) => self.learn(condition, 1),
            (false, true) => self.learn(condition, 0),
            (true, true) | (false, false) => {}
        }
        output.push(Statement::If {
            condition,
            then,
            otherwise,
        });
    }

    fn switch(&mut self, value: LocalId, mut cases: Vec<Block>, output: &mut Vec<Statement>) {
        // The last case stands for all other numbers.
        let last = cases.len().saturating_sub(1);
        if let Some(number) = self.number(value)
            && !cases.is_empty()
        {
            let chosen = usize::try_from(number).unwrap_or(last).min(last);
            self.put(cases.swap_remove(chosen), output);
            return;
        }
        let cases = (0..).zip(cases).map(|(number, case)| {
            if usize::try_from(number) == Ok(last) {
                self.block(case)
            } else {
                self.block_if(value, number, case)
            }
        });
        let cases: Vec<Block> = cases.collect();
        self.forget_set(&cases.iter().collect::<Vec<_>>());
        output.push(Statement::Switch { value, cases });
    }
    /// A block that runs only if a local is a number.
    fn block_if(&mut self, local: LocalId, number: u64, block: Block) -> Block {
        let learned = self.learned.len();
        let facts = self.facts.len();
        let fact = self
            .value(local)
            .filter(|value| self.fixed_comparison(value))
            .cloned();
        if let Some(value) = fact {
            self.facts.push((value, number));
        }
        self.learn(local, number);
        let block = self.block(block);
        self.forget_from(learned);
        self.facts.truncate(facts);
        block
    }
    /// Whether a value is a comparison of locals that never get another value.
    fn fixed_comparison(&self, value: &Value) -> bool {
        let Value::Compare { left, right, .. } = value else {
            return false;
        };
        self.uses.is_fixed(*left) && self.uses.is_fixed(*right)
    }
    /// What a branch that goes on said about a comparison, if it did.
    pub(crate) fn fact(&self, value: &Value) -> Option<u64> {
        self.facts
            .iter()
            .rev()
            .find_map(|(known, number)| (known == value).then_some(*number))
    }
    /// From here on, a local is a number, and so is what it says of others.
    fn learn(&mut self, local: LocalId, number: u64) {
        let mut left = vec![(local, number)];
        while let Some((local, number)) = left.pop() {
            match self.value(local) {
                Some(Value::Not(operand)) => left.push((*operand, u64::from(number == 0))),
                // Two floats can be equal and not the same: zero has two signs.
                Some(Value::Compare {
                    operator,
                    compared,
                    left: one,
                    right,
                }) if !matches!(compared, Compared::Number(number) if number.is_float()) => {
                    let is_equal = match operator {
                        Comparison::Equal => number != 0,
                        Comparison::NotEqual => number == 0,
                        Comparison::Less
                        | Comparison::LessOrEqual
                        | Comparison::Greater
                        | Comparison::GreaterOrEqual => false,
                    };
                    if let Some(other) = self.number(*right).filter(|_| is_equal) {
                        left.push((*one, other));
                    }
                }
                _ => {}
            }
            if self.uses.is_fixed(local)
                && self.number(local).is_none()
                && let Some(value) = self.values.get_mut(position(local))
            {
                let before = value.replace(Value::Number(number));
                self.learned.push((local, before));
            }
        }
    }
    /// Takes back what branches taught, but for the first `count`.
    fn forget_from(&mut self, count: usize) {
        for (local, value) in self.learned.drain(count..).rev() {
            if let Some(known) = self.values.get_mut(position(local)) {
                *known = value;
            }
        }
    }
    /// Puts the block that runs in the place of the statement that chose it.
    fn put(&mut self, Block(chosen): Block, output: &mut Vec<Statement>) {
        self.has_changed = true;
        for statement in chosen {
            self.statement(statement, output);
        }
    }

    /// Forgets the copies of the variables that get another value in some blocks.
    fn forget_set(&mut self, blocks: &[&Block]) {
        if self.read.keys().any(|(_, read)| *read == Read::Copy) {
            for block in blocks {
                for local in fresh::set_in(block) {
                    self.read.remove(&(local, Read::Copy));
                }
            }
        }
    }

    fn define(&mut self, local: LocalId, value: Value, output: &mut Vec<Statement>) {
        let simpler = self.simpler(local, &value);
        self.has_changed |= simpler.is_some();
        let value = simpler.unwrap_or(value);
        let is_fixed = self.uses.is_fixed(local);
        if is_fixed
            && let Value::Copy(from) = value
            && self.uses.is_fixed(from)
            && self.may_stand_for(from, local)
        {
            self.stand_for(from, local);
            return;
        }
        if is_fixed && let Some(read) = self.read_by(&value) {
            if let Some(found) = self.read.get(&read).copied()
                && self.may_stand_for(found, local)
            {
                self.stand_for(found, local);
                return;
            }
            self.read.insert(read, local);
        }
        if is_fixed && let Some(known) = self.values.get_mut(position(local)) {
            *known = Some(value.clone());
        }
        output.push(Statement::Let(local, value));
    }

    fn stand_for(&mut self, found: LocalId, local: LocalId) {
        if let Some(same) = self.same.get_mut(position(local)) {
            *same = Some(found);
        }
        self.has_changed = true;
    }

    /// What a value reads, if another read of it gives the same.
    fn read_by(&self, value: &Value) -> Option<(LocalId, Read)> {
        let (object, read) = if let Value::Copy(from) = value {
            return Some((*from, Read::Copy));
        } else if let Value::Field(object, field) = value {
            (*object, Read::Field(*field))
        } else if let Value::Tag(object) = value {
            (*object, Read::Tag)
        } else if let Value::Length(object) = value {
            (*object, Read::Length)
        } else {
            return None;
        };
        (self.uses.is_fixed(object) && !self.is_cell(object)).then_some((object, read))
    }

    /// Whether one local can be read in the place of another one that has the same value.
    pub(crate) fn may_stand_for(&self, found: LocalId, local: LocalId) -> bool {
        let (Some(own), Some(other)) = (self.class(local), self.class(found)) else {
            return false;
        };
        let used = self.uses.of_local(local);
        if self.is_cell(local) != self.is_cell(found) {
            return false;
        }
        // A handler lives longer than all code that has it, so it needs no count.
        if own == Class::Object && self.is_handler(local) && self.is_handler(found) {
            return true;
        }
        // The handlers of a function are in a local without counts, because its caller keeps them. So
        // is the value of a stop, which passes its one reference on; in its place, the object gets one for that.
        let is_passed_on = used.reads == used.passed || !used.is_handed_over;
        own == other || own == Class::Number && other.is_counted() && is_passed_on
    }

    fn rename(&self, local: &mut LocalId) {
        while let Some(found) = self.same.get(position(*local)).copied().flatten() {
            *local = found;
        }
    }

    pub(crate) fn class(&self, local: LocalId) -> Option<Class> {
        self.locals.get(position(local)).map(|local| local.class)
    }

    pub(crate) fn is_cell(&self, local: LocalId) -> bool {
        let local = self.locals.get(position(local));
        local.is_some_and(|local| local.holds == Holds::Cell)
    }

    fn is_handler(&self, local: LocalId) -> bool {
        let local = self.locals.get(position(local));
        local.is_some_and(|local| matches!(local.holds, Holds::Handler(_)))
    }

    pub(crate) fn value(&self, local: LocalId) -> Option<&Value> {
        self.values.get(position(local))?.as_ref()
    }

    pub(crate) fn number(&self, local: LocalId) -> Option<u64> {
        if let Value::Number(bits) = self.value(local)? {
            Some(*bits)
        } else {
            None
        }
    }

    pub(crate) fn static_of(&self, StaticId(id): StaticId) -> Option<&Static> {
        self.statics.get(usize::try_from(id).ok()?)
    }

    pub(crate) fn text(&self, local: LocalId) -> Option<&str> {
        let Value::Static(id) = self.value(local)? else {
            return None;
        };
        self.static_text(*id)
    }

    pub(crate) fn static_text(&self, id: StaticId) -> Option<&str> {
        match self.static_of(id)? {
            Static::Text(text) => Some(text),
            Static::Object { .. } | Static::Array { .. } => None,
        }
    }

    /// Gives each local whose class depends on a word that the function made the class that the word says.
    fn classes(&mut self) -> bool {
        let mut has_changed = false;
        for at in 0..self.locals.len() {
            let Some(Class::Unknown { mut types, bit }) =
                self.locals.get(at).map(|local| local.class)
            else {
                continue;
            };
            self.rename(&mut types);
            let class = match self.bit(TypeBit::From { types, bit }) {
                Some(TypeBit::Number) => Class::Number,
                Some(TypeBit::Object | TypeBit::Closing | TypeBit::Nullable) => Class::Object,
                Some(TypeBit::From { types, bit }) => Class::Unknown { types, bit },
                None => Class::Unknown { types, bit },
            };
            if let Some(local) = self.locals.get_mut(at)
                && local.class != class
            {
                local.class = class;
                has_changed = true;
            }
        }
        has_changed
    }
}
