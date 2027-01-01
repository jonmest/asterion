//! Takes a value out of a map before a step gives it to code that changes it.
//!
//! ```text
//! state.groups = state.groups.update(key, fn(old) old.unwrap_or([]).push(item))
//! ```
//!
//! The step finds the place of the key, reads the value there, and puts another one there. The array in the map can grow
//! in place only if it leaves the map before that, and it leaves the map only if nothing else has the map. So the step
//! needs the map for itself between the two:
//!
//! - A map in a local of its own is held. If somebody can still need the local, such as the code after a failure, it keeps
//!   a reference, and then the value stays where it is and is copied, as before.
//! - A map in the place of an object, as in the cell of a variable that a closure shares, is taken out of that place at
//!   once and not only before the change. This is right only if no other code runs in between and nothing can stop there.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_abi::{PlaceStep, RuntimeFunction};
use asterion_mir::ownership;
use asterion_mir::{Block, Class, Function, Holds, LabelId, Local, LocalId, Statement, Value};
use asterion_mir::{Static, blocks, change, ends};

use crate::passes::first::emptied;

/// Changes a function.
pub(crate) fn take_first(function: &mut Function, statics: &[Static]) {
    let mut values = BTreeMap::new();
    note_values(&function.body, &mut values);
    let is_find = |value: &Value| matches!(value, Value::Runtime(RuntimeFunction::MapValue, _));
    if !values.values().any(is_find) {
        return;
    }
    let mut taker = Taker {
        locals: &mut function.locals,
        statics,
        values,
    };
    let body = mem::take(&mut function.body);
    function.body = taker.block(body);
}

/// The values that locals get with `Let`, which is once for each.
fn note_values(Block(statements): &Block, values: &mut BTreeMap<LocalId, Value>) {
    for statement in statements {
        if let Statement::Let(local, value) = statement {
            values.insert(*local, value.clone());
        }
        for inner in blocks::inner_blocks(statement) {
            note_values(inner, values);
        }
    }
}

/// Where a value is: a local, and the way from there.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Way {
    root: LocalId,
    steps: Vec<Part>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Field(u32),
    Element(LocalId),
}

impl Way {
    /// Whether the place of `self` is `other`, or inside of it.
    fn is_in(&self, other: &Self) -> bool {
        self.root == other.root && self.steps.starts_with(&other.steps)
    }
}

/// A step that changes the value at a place of a map. All positions are those of statements in one block.
struct Step {
    /// The local with the map, and with the place in it.
    map: LocalId,
    place: LocalId,
    way: Way,
    /// The local that gives the map away.
    held: LocalId,
    /// The first statement after the place was found.
    start: usize,
    /// Where the map is taken out of the place that it is in.
    empty: Option<usize>,
    /// Where the new value goes into the map.
    put: usize,
}

/// What the steps of a block change in the list of its statements. It is made anew once, and not for each step, as a
/// function can have thousands of them.
#[derive(Default)]
struct Moved {
    /// What comes before the statement at a position.
    before: BTreeMap<usize, Vec<Statement>>,
    /// The positions of the statements that are somewhere else now.
    gone: BTreeSet<usize>,
}

impl Moved {
    fn put_into(mut self, statements: Vec<Statement>) -> Vec<Statement> {
        if self.before.is_empty() {
            return statements;
        }
        let mut all = Vec::with_capacity(statements.len() + self.before.len() * 2);
        for (at, statement) in statements.into_iter().enumerate() {
            all.extend(self.before.remove(&at).unwrap_or_default());
            if !self.gone.contains(&at) {
                all.push(statement);
            }
        }
        all
    }
}

struct Taker<'function> {
    locals: &'function mut Vec<Local>,
    statics: &'function [Static],
    values: BTreeMap<LocalId, Value>,
}

impl Taker<'_> {
    fn block(&mut self, Block(mut statements): Block) -> Block {
        for statement in &mut statements {
            for inner in change::inner_blocks(statement) {
                *inner = self.block(mem::take(inner));
            }
        }
        // Most places are only looked at. Those of a change have it soon after.
        let changed: BTreeSet<LocalId> = statements.iter().filter_map(changed_place).collect();
        let mut moved = Moved::default();
        for at in 0..statements.len() {
            if let Some(step) = self.step(&statements, at, &changed) {
                let before = self.take(&mut statements, &step);
                moved.before.insert(step.start, before);
                moved.gone.extend(step.empty);
            }
        }
        Block(moved.put_into(statements))
    }

    /// The step that begins with the statement at a position, if a value can leave its map.
    fn step(
        &self,
        statements: &[Statement],
        at: usize,
        changed: &BTreeSet<LocalId>,
    ) -> Option<Step> {
        let Statement::Let(place, Value::Runtime(RuntimeFunction::MapFind, arguments)) =
            statements.get(at)?
        else {
            return None;
        };
        if !changed.contains(place) {
            return None;
        }
        let map = *arguments.first()?;
        let way = self.way(map);
        let has_check = matches!(statements.get(at + 1), Some(Statement::Stopped { .. }));
        let start = at + 1 + usize::from(has_check);
        let after = statements.get(start..)?;
        let is_put = |statement: &Statement| changed_place(statement) == Some(*place);
        let put = start + after.iter().position(is_put)?;
        if !self.changes_map(statements.get(put)?, &way) {
            return None;
        }
        let between = statements.get(start..put)?;
        let empties = |statement: &Statement| matches!(statement, Statement::Let(_, value) if self.emptied(value).as_ref() == Some(&way));
        let empty = between.iter().position(empties).map(|at| start + at);
        let step = Step {
            map,
            held: if empty.is_none() && self.is_name_of(map, way.root, statements.get(..at)?) {
                way.root
            } else {
                map
            },
            place: *place,
            way,
            start,
            empty,
            put,
        };
        self.is_right(&step, statements).then_some(step)
    }

    /// Whether the step can have the map for itself, and takes an object out of it.
    fn is_right(&self, step: &Step, statements: &[Statement]) -> bool {
        let between = statements.get(step.start..step.put).unwrap_or_default();
        if !between
            .iter()
            .any(|statement| self.reads_value(step, statement))
        {
            return false;
        }
        let Some(empty) = step.empty else {
            let is_cell = self
                .local(step.way.root)
                .is_none_or(|local| local.holds == Holds::Cell);
            return step.way.steps.is_empty()
                && !is_cell
                && !between
                    .iter()
                    .any(|statement| sets(statement, step.way.root));
        };
        let before = statements.get(step.start..empty).unwrap_or_default();
        let mut quiet = Quiet {
            taker: self,
            step,
            labels: Vec::new(),
        };
        before.iter().all(|statement| quiet.is_quiet(statement))
    }

    /// Whether a statement, or one inside of it, reads the value at the place of the step, which is an object.
    fn reads_value(&self, step: &Step, statement: &Statement) -> bool {
        let is_read = matches!(statement, Statement::Let(local, value)
            if self.is_value(step, value)
                && self.local(*local).is_some_and(|local| local.class != Class::Number));
        let inner = blocks::inner_blocks(statement).into_iter();
        is_read
            || inner
                .flat_map(|Block(inner)| inner)
                .any(|statement| self.reads_value(step, statement))
    }

    /// Whether a local is another name of a variable that still has the same value after these statements. It would be one
    /// more reference to the map, so the variable itself has to give the map away.
    fn is_name_of(&self, name: LocalId, variable: LocalId, before: &[Statement]) -> bool {
        let is_copy =
            matches!(self.values.get(&name), Some(Value::Copy(from)) if *from == variable);
        let gives =
            |statement: &Statement| matches!(statement, Statement::Let(local, _) if *local == name);
        let Some(at) = before.iter().rposition(gives) else {
            return false;
        };
        let since = before.get(at..).unwrap_or_default();
        is_copy && !since.iter().any(|statement| sets(statement, variable))
    }

    /// Whether a statement changes the map that is there.
    fn changes_map(&self, statement: &Statement, way: &Way) -> bool {
        matches!(statement, Statement::Let(_, value)
            if ownership::changes_argument(value).is_some_and(|map| self.way(map) == *way))
    }

    fn is_value(&self, step: &Step, value: &Value) -> bool {
        matches!(value, Value::Runtime(RuntimeFunction::MapValue, arguments)
            if arguments.get(1) == Some(&step.place)
                && arguments.first().is_some_and(|map| self.way(*map) == step.way))
    }

    fn local(&self, LocalId(local): LocalId) -> Option<&Local> {
        self.locals.get(usize::try_from(local).ok()?)
    }

    /// Where the value of a local is read from.
    fn way(&self, mut local: LocalId) -> Way {
        let mut steps = Vec::new();
        while let Some(value) = self.values.get(&local) {
            if let Value::Copy(from) = value {
                local = *from;
            } else if let Value::Field(from, field) = value {
                steps.push(Part::Field(*field));
                local = *from;
            } else if let Value::Element(from, position) = value {
                steps.push(Part::Element(*position));
                local = *from;
            } else {
                break;
            }
        }
        steps.reverse();
        Way { root: local, steps }
    }

    /// The place that a value empties.
    fn emptied(&self, value: &Value) -> Option<Way> {
        let [object, path, position] = ownership::emptied_place(value)?;
        let Some(Value::Number(path)) = self.values.get(&path) else {
            return None;
        };
        let mut way = self.way(object);
        let steps = ownership::way(*path).into_iter().map(|step| match step {
            // The one field of the cell.
            PlaceStep::Cell => Part::Field(0),
            PlaceStep::Field(field) => Part::Field(field),
            PlaceStep::Element => Part::Element(position),
        });
        way.steps.extend(steps);
        Some(way)
    }

    /// Lets the value leave the map: takes the map out of its place, holds it, and works with what is held.
    fn take(&mut self, statements: &mut [Statement], step: &Step) -> Vec<Statement> {
        let mut before = Vec::new();
        if let Some(emptied) = step.empty.and_then(|empty| statements.get_mut(empty)) {
            // A number that nobody reads is there until all steps are done, so no other one finds the same place.
            let nothing = Statement::Let(self.beside(step.place), Value::Number(0));
            let mut emptied = mem::replace(emptied, nothing);
            before.extend(self.numbers_of(&mut emptied));
            before.push(emptied);
            // Other names of the map were read from its place, which is empty now.
            for statement in statements.iter_mut().take(step.put).skip(step.start) {
                self.name_map(step, statement);
            }
        }
        let own = self.beside(step.map);
        let held = Value::Runtime(RuntimeFunction::MapHold, vec![step.held]);
        self.values.insert(own, held.clone());
        before.push(Statement::Let(own, held));
        for statement in statements.iter_mut().take(step.put + 1).skip(step.start) {
            self.work_with(step, own, statement);
        }
        before
    }

    /// The numbers that the statement which empties a place needs, once more for its new place.
    fn numbers_of(&mut self, emptied: &mut Statement) -> Vec<Statement> {
        let mut numbers = Vec::new();
        for local in change::locals_used(emptied) {
            if let Some(number @ Value::Number(_)) = self.values.get(local).cloned() {
                let own = self.beside(*local);
                self.values.insert(own, number.clone());
                numbers.push(Statement::Let(own, number));
                *local = own;
            }
        }
        numbers
    }

    /// A new local like another one.
    fn beside(&mut self, local: LocalId) -> LocalId {
        let id = LocalId(u32::try_from(self.locals.len()).unwrap_or(u32::MAX));
        let like = self.local(local).cloned();
        self.locals.extend(like.map(|like| Local {
            holds: Holds::Value,
            ..like
        }));
        id
    }

    /// Lets each local that got the map from its place get it from the first one.
    fn name_map(&self, step: &Step, statement: &mut Statement) {
        if let Statement::Let(local, value) = statement
            && *local != step.map
            && self.way(*local) == step.way
        {
            *value = Value::Copy(step.map);
        }
        for Block(inner) in change::inner_blocks(statement) {
            for statement in inner {
                self.name_map(step, statement);
            }
        }
    }

    /// Lets the parts of a step work with one local for the map, and take the value out of it.
    fn work_with(&self, step: &Step, map: LocalId, statement: &mut Statement) {
        if let Statement::Let(_, value) = statement {
            let is_value = self.is_value(step, value);
            if let Value::Runtime(function, arguments) = value
                && (is_value || *function == RuntimeFunction::MapPutOwned)
                && arguments.get(1) == Some(&step.place)
                && let Some(first) = arguments.first_mut()
            {
                *first = map;
                if is_value {
                    *function = RuntimeFunction::MapTake;
                }
            }
        }
        for Block(inner) in change::inner_blocks(statement) {
            for statement in inner {
                self.work_with(step, map, statement);
            }
        }
    }
}

/// Looks at the statements between finding the place of a key and the change of the map. The map can be taken out of its
/// place before them only if nobody sees that: no other code runs, nothing stops, and nothing reads the place.
struct Quiet<'step, 'function> {
    taker: &'step Taker<'function>,
    step: &'step Step,
    /// The labels of the blocks around the statement that are inside of these statements.
    labels: Vec<LabelId>,
}

impl Quiet<'_, '_> {
    fn is_quiet(&mut self, statement: &Statement) -> bool {
        match statement {
            Statement::Let(local, value) => self.is_quiet_value(*local, value),
            Statement::Set(local, value) => {
                *local != self.step.way.root && !self.is_around(*value) && !self.is_inside(*value)
            }
            Statement::Declare(local) => *local != self.step.way.root,
            Statement::If { .. } | Statement::Switch { .. } => {
                emptied::only_checks(statement) || self.are_inner_quiet(statement)
            }
            Statement::Labeled(label, _) => {
                self.labels.push(*label);
                let is_quiet = self.are_inner_quiet(statement);
                self.labels.pop();
                is_quiet
            }
            Statement::Break(label) => self.labels.contains(label),
            Statement::Panic(message, _) => {
                let message = self.taker.values.get(message);
                message.is_some_and(|text| ends::is_never_shown(text, self.taker.statics))
            }
            Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Loop(..)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Further(_)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => false,
        }
    }

    fn are_inner_quiet(&mut self, statement: &Statement) -> bool {
        let inner = blocks::inner_blocks(statement).into_iter();
        inner
            .flat_map(|Block(inner)| inner)
            .all(|statement| self.is_quiet(statement))
    }

    fn is_quiet_value(&self, local: LocalId, value: &Value) -> bool {
        if self.taker.is_value(self.step, value) {
            return true;
        }
        if ownership::gives_signal(value)
            || ownership::runs_code(value)
            || ownership::empties_place(value)
        {
            return false;
        }
        if matches!(
            value,
            Value::Copy(_) | Value::Field(..) | Value::Element(..)
        ) {
            // What is around the map can be read, and so can the map itself, which then gets its name from elsewhere.
            return !self.is_inside(local) || self.taker.way(local) == self.step.way;
        }
        let is_look = matches!(value, Value::Length(_) | Value::Tag(_));
        blocks::locals_read(value)
            .iter()
            .all(|read| !self.is_inside(*read) && (is_look || !self.is_around(*read)))
    }

    /// Whether a local has something with the map in it.
    fn is_around(&self, local: LocalId) -> bool {
        self.step.way.is_in(&self.taker.way(local))
    }

    /// Whether a local has the map or something in it.
    fn is_inside(&self, local: LocalId) -> bool {
        self.taker.way(local).is_in(&self.step.way)
    }
}

/// The place in a map where a statement puts a value.
fn changed_place(statement: &Statement) -> Option<LocalId> {
    if let Statement::Let(_, Value::Runtime(RuntimeFunction::MapPutOwned, arguments)) = statement {
        arguments.get(1).copied()
    } else {
        None
    }
}

/// Whether a statement gives a variable another value.
fn sets(statement: &Statement, variable: LocalId) -> bool {
    let is_set = matches!(statement, Statement::Set(local, _) | Statement::Declare(local) if *local == variable);
    let inner = blocks::inner_blocks(statement).into_iter();
    is_set
        || inner
            .flat_map(|Block(inner)| inner)
            .any(|statement| sets(statement, variable))
}
