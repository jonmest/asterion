//! Checks that each local that can have a cell is marked as one (ARC-19).
//!
//! Other code can change what is read from a cell, and only the mark says that a local has one. So a cell may go
//! only from one marked local to another: with `Copy` and `Set`, as an argument, or through a closure, which has it
//! in a field until its code reads it. Everything else that has a cell only reads it, changes it, or counts it.

use std::collections::BTreeMap;

use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, Function, FunctionId, Holds, LocalId, Program, Statement, Value};

use crate::check::Reporter;
use crate::mistake::{Place, What};
use crate::rules::numbers::Numbers;

/// The fields of the closure of each function that its code reads, with what the locals that get one hold.
#[derive(Debug, Default)]
pub(crate) struct Captured(Vec<BTreeMap<u32, Vec<Holds>>>);

impl Captured {
    pub(crate) fn of(program: &Program, numbers: &Numbers<'_>) -> Self {
        let functions = (0..).map(FunctionId).zip(&program.functions);
        let functions = functions.map(|(id, _)| {
            let mut found: BTreeMap<u32, Vec<Holds>> = BTreeMap::new();
            for read in numbers.read_of_closure(id) {
                let marks = found.entry(read.number).or_default();
                marks.push(held_by(read.code, read.local));
            }
            found
        });
        Self(functions.collect())
    }

    /// Whether the code of a function reads a field in a way that does not fit.
    fn is_wrong(&self, FunctionId(function): FunctionId, field: u32, holds: Holds) -> bool {
        let function = usize::try_from(function).ok();
        let fields = function.and_then(|function| self.0.get(function));
        let read = fields.and_then(|fields| fields.get(&field));
        read.is_some_and(|marks| marks.iter().any(|other| *other != holds))
    }
}

/// Whether a local holds a cell. What else it says about its value is for `handlers.rs`.
fn held_by(function: &Function, LocalId(local): LocalId) -> Holds {
    let position = usize::try_from(local).ok();
    let local = position.and_then(|position| function.locals.get(position));
    match local.map(|local| local.holds) {
        Some(Holds::Cell) => Holds::Cell,
        Some(Holds::Value | Holds::Handler(_) | Holds::Member(_) | Holds::Kept) | None => {
            Holds::Value
        }
    }
}

/// Checks the marks in a function.
pub(crate) fn check(reporter: &mut Reporter<'_>, captured: &Captured) {
    let mut marks = Marks {
        reporter,
        captured,
        next: 0,
    };
    let code = marks.reporter.code;
    marks.block(&code.body);
}

struct Marks<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    captured: &'reporter Captured,
    /// The number of the next statement.
    next: u32,
}

impl Marks<'_, '_> {
    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            self.statement(statement, place);
            for inner in blocks::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }

    fn held_by(&self, local: LocalId) -> Holds {
        held_by(self.reporter.code, local)
    }

    fn wrong(&mut self, local: LocalId, place: Place) {
        let what = What::CellUnmarked;
        self.reporter.about(Some(local), Some(place), what);
    }

    /// Two locals that have the same value.
    fn same(&mut self, one: LocalId, other: LocalId, place: Place) {
        if self.held_by(one) != self.held_by(other) {
            self.wrong(one, place);
        }
    }

    /// Something that no cell may go to.
    fn none(&mut self, locals: &[LocalId], place: Place) {
        for local in locals {
            if self.held_by(*local) == Holds::Cell {
                self.wrong(*local, place);
            }
        }
    }

    fn statement(&mut self, statement: &Statement, place: Place) {
        match statement {
            Statement::Let(local, value) => self.value(*local, value, place),
            Statement::Set(local, value) => self.same(*local, *value, place),
            Statement::SetGlobal(_, value)
            | Statement::SetField { value, .. }
            | Statement::Return(value)
            | Statement::Unwind { value, .. }
            | Statement::Panic(value, _) => self.none(&[*value], place),
            Statement::Further(values) => self.none(values, place),
            Statement::TrySet {
                array,
                position,
                first,
                second,
                ..
            } => {
                let mut inputs = vec![*array, *position, *first];
                inputs.extend(second);
                self.none(&inputs, place);
            }
            Statement::TryPush {
                array,
                first,
                second,
                objects,
                ..
            } => {
                let mut inputs = vec![*array, *first];
                inputs.extend(second);
                inputs.extend(objects);
                self.none(&inputs, place);
            }
            Statement::Declare(_)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Stopped { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    fn value(&mut self, local: LocalId, value: &Value, place: Place) {
        match value {
            Value::Copy(from) => self.same(local, *from, place),
            Value::Closure(function, captured) => {
                for (field, captured) in (1..).zip(captured) {
                    let holds = self.held_by(*captured);
                    if self.captured.is_wrong(*function, field, holds) {
                        self.wrong(*captured, place);
                    }
                }
            }
            Value::Call(function, arguments, _) => {
                let position = usize::try_from(function.0).ok();
                let called = position.and_then(|at| self.reporter.program.functions.get(at));
                let Some(called) = called else { return };
                for (argument, parameter) in arguments.iter().zip(&called.parameters) {
                    if self.held_by(*argument) != held_by(called, *parameter) {
                        self.wrong(*argument, place);
                    }
                }
            }
            Value::CallClosure(closure, arguments) => {
                self.none(&[*closure], place);
                self.none(arguments, place);
            }
            // Only the function that takes an array out of its place gets a cell.
            Value::Runtime(..) if ownership::empties_place(value) => {}
            Value::Runtime(_, arguments) => self.none(arguments, place),
            Value::New { fields, .. } | Value::Array(fields) => self.none(fields, place),
            Value::ArrayWide { elements, .. } => self.none(elements, place),
            Value::Number(_)
            | Value::Absent
            | Value::Static(_)
            | Value::Global(_)
            | Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::Count { .. }
            | Value::Field(..)
            | Value::Further(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::ElementWide { .. }
            | Value::Types(_)
            | Value::Token(_) => {}
        }
    }
}
