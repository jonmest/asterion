//! Takes objects apart that never leave their function: instead of the object, the function keeps its variant and
//! each of its fields in a local.
//!
//! ```text
//! match half(n) { Some(m) => m, None => 1 }        let mut p = Point { x: 0, y: 0 }
//!                                                  for n in numbers { p = { ..p, x: p.x + n } }
//! ```
//!
//! After `half` came to its call, one way makes `Some` and the other one `None`, and the `match` opens it. Here, the
//! one way gives the number 1 for the variant and a value for the field, the other one the number 0. Nothing is made.
//! The same holds for a record in a variable: its fields are variables of their own then.
//!
//! For an object that leaves the function only after a loop that changes it, a new one is made there.

use std::collections::BTreeMap;
use std::mem;

use asterion_abi::RuntimeFunction;
use asterion_mir::change;
use asterion_mir::ownership;
use asterion_mir::{
    Block, Class, Function, FunctionId, Holds, Local, LocalId, Statement, Static, StaticId, Value,
};

use crate::passes::groups::{self, Apart, Emptied, Numbers, Part, Shape};

/// Changes a function, and says whether it did. `blank` is an object without fields, which stands where a field has
/// no value.
pub(crate) fn take_apart(function: &mut Function, statics: &[Static], blank: StaticId) -> bool {
    let apart = groups::find(function, statics, blank);
    if apart.is_empty() {
        return false;
    }
    let mut splitter = Splitter {
        locals: &mut function.locals,
        statics,
        blank,
        scalars: BTreeMap::new(),
        numbers: Numbers::default(),
    };
    for (local, apart) in apart {
        splitter.add(local, apart);
    }
    let body = mem::take(&mut function.body);
    function.body = splitter.block(body);
    true
}

/// The locals that a local with an object becomes. Those of all locals of a group are in the same order.
struct Scalars {
    tag: Option<LocalId>,
    parts: BTreeMap<Part, LocalId>,
    made_again: Option<Shape>,
    made_closure: Option<FunctionId>,
}

impl Scalars {
    fn all(&self) -> impl Iterator<Item = LocalId> {
        self.tag.into_iter().chain(self.parts.values().copied())
    }
}

struct Splitter<'function> {
    locals: &'function mut Vec<Local>,
    statics: &'function [Static],
    blank: StaticId,
    scalars: BTreeMap<LocalId, Scalars>,
    numbers: Numbers,
}

impl Splitter<'_> {
    fn add(&mut self, local: LocalId, apart: Apart) {
        let Apart {
            has_tag,
            parts,
            made_again,
            made_closure,
        } = apart;
        let scalars = Scalars {
            tag: has_tag.then(|| self.beside(local, Class::Number)),
            parts: (parts.into_iter())
                .map(|part| (part, self.beside(local, part.class)))
                .collect(),
            made_again,
            made_closure,
        };
        self.scalars.insert(local, scalars);
    }

    /// A new local with the name and the place of another one.
    fn beside(&mut self, local: LocalId, class: Class) -> LocalId {
        let like = usize::try_from(local.0).ok();
        let like = like.and_then(|like| self.locals.get(like));
        let id = LocalId(u32::try_from(self.locals.len()).unwrap_or(u32::MAX));
        self.locals.push(Local {
            name: like.map(|like| like.name.clone()).unwrap_or_default(),
            class,
            site: like.and_then(|like| like.site),
            holds: Holds::Value,
        });
        id
    }

    fn class(&self, LocalId(local): LocalId) -> Class {
        let position = usize::try_from(local).ok();
        let local = position.and_then(|position| self.locals.get(position));
        local.map_or(Class::Number, |local| local.class)
    }

    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::new();
        for mut statement in statements {
            self.numbers.note(&statement);
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            if !self.is_apart(&statement, &mut output) {
                self.leaving(statement, &mut output);
            }
        }
        Block(output)
    }

    /// Writes what a statement does with an object that is taken apart. Gives `false` if it is about no such object.
    fn is_apart(&mut self, statement: &Statement, output: &mut Vec<Statement>) -> bool {
        match statement {
            Statement::Declare(local) => {
                let Some(scalars) = self.scalars.get(local) else {
                    return false;
                };
                output.extend(scalars.all().map(Statement::Declare));
                true
            }
            Statement::Let(local, value) if self.scalars.contains_key(local) => {
                self.define(*local, value.clone(), output);
                true
            }
            Statement::Let(local, Value::Field(object, field)) => {
                let part = self.part(*object, *field, *local);
                output.extend(part.map(|part| Statement::Let(*local, Value::Copy(part))));
                self.scalars.contains_key(object)
            }
            Statement::Let(local, value) if ownership::empties_place(value) => {
                let emptied = self.numbers.emptied(value);
                emptied.is_some_and(|emptied| self.empty(*local, emptied, output))
            }
            Statement::Let(local, Value::Tag(object)) => {
                let tag = self.scalars.get(object).and_then(|scalars| scalars.tag);
                output.extend(tag.map(|tag| Statement::Let(*local, Value::Copy(tag))));
                tag.is_some()
            }
            Statement::Set(local, from) => self.set(*local, *from, output),
            Statement::SetField {
                object,
                field,
                value,
            } => {
                let part = self.part(*object, *field, *value);
                if let Some(part) = part {
                    self.leaving(Statement::Set(part, *value), output);
                }
                part.is_some()
            }
            Statement::Let(..)
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => false,
        }
    }

    fn set(&self, local: LocalId, from: LocalId, output: &mut Vec<Statement>) -> bool {
        let pair = self.scalars.get(&local).zip(self.scalars.get(&from));
        let Some((scalars, others)) = pair else {
            return false;
        };
        let pairs = scalars.all().zip(others.all());
        output.extend(pairs.map(|(own, other)| Statement::Set(own, other)));
        true
    }

    /// Takes an array out of what a field holds. If it is the array itself, nothing is left to do: the step gives the
    /// local for the field another value, and nobody needs the old one before.
    fn empty(&mut self, local: LocalId, emptied: Emptied, output: &mut Vec<Statement>) -> bool {
        let part = Part {
            field: emptied.field,
            class: Class::Object,
        };
        let scalars = self.scalars.get(&emptied.object);
        let Some(part) = scalars.and_then(|scalars| scalars.parts.get(&part).copied()) else {
            return false;
        };
        if emptied.rest == 0 {
            output.push(Statement::Let(local, Value::Number(0)));
            return true;
        }
        let path = self.beside(local, Class::Number);
        let place = vec![part, path, emptied.position];
        let value = Value::Runtime(RuntimeFunction::EmptyPlace, place);
        output.push(Statement::Let(path, Value::Number(emptied.rest)));
        output.push(Statement::Let(local, value));
        true
    }

    /// The local for a field with values of the class of `like`.
    fn part(&self, object: LocalId, field: u32, like: LocalId) -> Option<LocalId> {
        let class = self.class(like);
        let scalars = self.scalars.get(&object)?;
        scalars.parts.get(&Part { field, class }).copied()
    }

    /// The variant of an object that is a part of the program.
    fn tag_of(&self, StaticId(id): StaticId) -> u16 {
        let position = usize::try_from(id).ok();
        match position.and_then(|position| self.statics.get(position)) {
            Some(Static::Object { tag, .. }) => *tag,
            Some(Static::Text(_) | Static::Array { .. }) | None => 0,
        }
    }

    /// The parts of an object that is made or copied.
    fn define(&mut self, local: LocalId, mut value: Value, output: &mut Vec<Statement>) {
        if !matches!(value, Value::Copy(_)) {
            // What goes into it can be taken apart as well.
            self.make_again(change::locals_read(&mut value), output);
        }
        let Some(scalars) = self.scalars.get(&local) else {
            return;
        };
        if let Value::Copy(from) = &value {
            let others = self.scalars.get(from).into_iter().flat_map(Scalars::all);
            let pairs = scalars.all().zip(others);
            output.extend(pairs.map(|(own, other)| Statement::Let(own, Value::Copy(other))));
            return;
        }
        // The first field of a closure is the address of its code, which nobody reads.
        let (tag, first, fields) = match &value {
            Value::New { tag, fields } => (*tag, 0, fields.as_slice()),
            Value::Closure(_, captured) => (0, 1, captured.as_slice()),
            Value::Static(id) => (self.tag_of(*id), 0, &[][..]),
            Value::Copy(_)
            | Value::Number(_)
            | Value::Absent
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
            | Value::Call(..)
            | Value::CallClosure(..)
            | Value::Runtime(..)
            | Value::Array(_)
            | Value::ArrayWide { .. }
            | Value::Field(..)
            | Value::Further(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::ElementWide { .. }
            | Value::Types(_)
            | Value::Token(_) => (0, 0, &[][..]),
        };
        if let Some(own) = scalars.tag {
            output.push(Statement::Let(own, Value::Number(tag.into())));
        }
        let mut handlers = Vec::new();
        for (part, own) in &scalars.parts {
            let given = self.given(*part, first, fields);
            handlers.extend(given.map(|given| (*own, given)));
            let value = match given {
                Some(given) => Value::Copy(given),
                None if part.class == Class::Number => Value::Number(0),
                None => Value::Static(self.blank),
            };
            output.push(Statement::Let(*own, value));
        }
        self.mark_handlers(handlers);
    }

    /// What goes into a part of an object with these fields, the first of which is at `first`.
    fn given(&self, part: Part, first: u32, fields: &[LocalId]) -> Option<LocalId> {
        let position = usize::try_from(part.field.checked_sub(first)?).ok()?;
        let given = fields.get(position).copied();
        given.filter(|given| self.class(*given) == part.class)
    }

    /// The locals for fields say of which effect the handlers are that go into them, and of which trait the functions.
    fn mark_handlers(&mut self, given: Vec<(LocalId, LocalId)>) {
        let position = |LocalId(local): LocalId| usize::try_from(local).ok();
        for (own, given) in given {
            let given = position(given).and_then(|given| self.locals.get(given));
            let holds = given.map(|given| given.holds);
            let own = position(own).and_then(|own| self.locals.get_mut(own));
            if let Some((own, holds @ (Holds::Handler(_) | Holds::Member(_)))) = own.zip(holds) {
                own.holds = holds;
            }
        }
    }

    /// A statement that an object may leave the function with: it is made here.
    fn leaving(&mut self, mut statement: Statement, output: &mut Vec<Statement>) {
        self.make_again(change::locals_used(&mut statement), output);
        output.push(statement);
    }

    /// Makes a new object for each of these that is taken apart.
    fn make_again(&mut self, used: Vec<&mut LocalId>, output: &mut Vec<Statement>) {
        for local in used {
            let Some(scalars) = self.scalars.get(local) else {
                continue;
            };
            let Some(Shape { tag, classes }) = &scalars.made_again else {
                continue;
            };
            let value = if let Some(function) = scalars.made_closure {
                let fields = (1..)
                    .zip(classes.iter().skip(1))
                    .filter_map(|(field, class)| {
                        let class = *class;
                        scalars.parts.get(&Part { field, class }).copied()
                    });
                Value::Closure(function, fields.collect())
            } else {
                let fields = (0..).zip(classes).filter_map(|(field, class)| {
                    let class = *class;
                    scalars.parts.get(&Part { field, class }).copied()
                });
                Value::New {
                    tag: *tag,
                    fields: fields.collect(),
                }
            };
            let made = self.beside(*local, Class::Object);
            output.push(Statement::Let(made, value));
            *local = made;
        }
    }
}
