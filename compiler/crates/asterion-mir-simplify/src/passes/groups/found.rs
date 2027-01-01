//! Finds the groups, and takes apart what can be.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_abi::Kind;
use asterion_mir::blocks;
use asterion_mir::{
    Block, Class, Function, FunctionId, Holds, Local, LocalId, Statement, Static, StaticId, Value,
};

use super::types::{Apart, Numbers, Part, Shape};

/// How many fields an object can have.
const FIELDS: usize = 32;

/// The locals that give each other their values, and what happens to them.
#[derive(Debug, Clone, Default)]
struct Group {
    marks: BTreeSet<Mark>,
    shapes: BTreeSet<Shape>,
    /// The fields that somebody reads.
    reads: BTreeSet<Part>,
    /// The functions whose closures the objects are.
    functions: BTreeSet<FunctionId>,
    /// How many statements make one, and how many loops are around the innermost of them.
    made: u32,
    made_in_loops: u32,
    /// How many locals it has.
    size: u32,
    /// How often one leaves the function or goes into another object, and how many loops are around that.
    leaves: u32,
    leaves_in_loops: u32,
}

/// Something that is true for a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    /// Something happens that needs the object, or one of them comes from somewhere else.
    Stays,
    /// Somebody asks for the variant.
    AsksForTag,
    /// One of them has a cell, or a field gets another value.
    Changes,
    /// One of them is a closure.
    IsClosure,
}

/// The groups of a function.
pub(crate) struct Groups<'program> {
    statics: &'program [Static],
    blank: StaticId,
    function: &'program Function,
    /// For each local, another one of its group, or itself.
    next: Vec<usize>,
    /// The group of each local that is itself in `next`.
    all: Vec<Group>,
    /// How many loops are around the current statement.
    loops: u32,
    numbers: Numbers,
}

/// What each local becomes whose objects can be taken apart.
pub(crate) fn find(
    function: &Function,
    statics: &[Static],
    blank: StaticId,
) -> BTreeMap<LocalId, Apart> {
    let of_local = |local: &Local| Group {
        size: 1,
        marks: (local.holds == Holds::Cell)
            .then_some(Mark::Changes)
            .into_iter()
            .collect(),
        ..Group::default()
    };
    let mut groups = Groups {
        statics,
        blank,
        function,
        next: (0..function.locals.len()).collect(),
        all: function.locals.iter().map(of_local).collect(),
        loops: 0,
        numbers: Numbers::default(),
    };
    for parameter in &function.parameters {
        groups.stay(*parameter);
    }
    groups.scan(&function.body);
    let locals = (0..function.locals.len()).filter_map(|at| u32::try_from(at).ok());
    let mut found = BTreeMap::new();
    for local in locals.map(LocalId) {
        let root = groups.root(local);
        if let Some(apart) = groups.all.get(root).and_then(Group::apart) {
            found.insert(local, apart);
        }
    }
    found
}

fn position(LocalId(local): LocalId) -> usize {
    usize::try_from(local).unwrap_or(usize::MAX)
}

impl Groups<'_> {
    fn root(&mut self, local: LocalId) -> usize {
        let mut at = position(local);
        while let Some(next) = self.next.get(at).copied()
            && next != at
        {
            // The next search is shorter.
            let after = self.next.get(next).copied().unwrap_or(next);
            if let Some(own) = self.next.get_mut(at) {
                *own = after;
            }
            at = next;
        }
        at
    }

    fn change(&mut self, local: LocalId, change: impl FnOnce(&mut Group)) {
        let root = self.root(local);
        if let Some(group) = self.all.get_mut(root) {
            change(group);
        }
    }

    fn mark(&mut self, local: LocalId, mark: Mark) {
        self.change(local, |group| {
            group.marks.insert(mark);
        });
    }

    fn stay(&mut self, local: LocalId) {
        self.mark(local, Mark::Stays);
    }

    fn join(&mut self, one: LocalId, other: LocalId) {
        let (one, other) = (self.root(one), self.root(other));
        if one == other {
            return;
        }
        let moved = self.all.get_mut(other).map(mem::take);
        if let Some(next) = self.next.get_mut(other) {
            *next = one;
        }
        if let Some((group, moved)) = self.all.get_mut(one).zip(moved) {
            group.add(moved);
        }
    }

    fn scan(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.numbers.note(statement);
            self.note(statement);
            let is_loop = u32::from(matches!(statement, Statement::Loop(..)));
            self.loops += is_loop;
            for inner in blocks::inner_blocks(statement) {
                self.scan(inner);
            }
            self.loops -= is_loop;
        }
    }

    fn class(&self, local: LocalId) -> Class {
        let local = self.function.locals.get(position(local));
        local.map_or(Class::Number, |local| local.class)
    }

    fn note(&mut self, statement: &Statement) {
        match statement {
            Statement::Let(local, value) => self.define(*local, value),
            Statement::Set(local, from) => self.join(*local, *from),
            Statement::SetField {
                object,
                field,
                value,
            } => {
                let part = Part {
                    field: *field,
                    class: self.class(*value),
                };
                self.change(*object, |group| {
                    group.reads.insert(part);
                    group.marks.insert(Mark::Changes);
                });
                self.leave(*value);
            }
            Statement::Declare(_) => {}
            Statement::Stopped { value, signal, .. } => {
                self.stay(*value);
                self.stay(*signal);
            }
            Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => {
                for local in blocks::locals_of(statement) {
                    self.leave(local);
                }
            }
        }
    }

    fn define(&mut self, local: LocalId, value: &Value) {
        if let Value::Copy(from) = value {
            self.join(local, *from);
        } else if let Value::New { tag, fields } = value {
            let classes = fields.iter().map(|field| self.class(*field)).collect();
            self.make(local, *tag, classes);
            self.leave_all(fields);
        } else if let Value::Closure(function, captured) = value {
            // The first field is the address of the code.
            let code = [Class::Number].into_iter();
            let classes = captured.iter().map(|field| self.class(*field));
            let classes = code.chain(classes).collect();
            self.make(local, 0, classes);
            self.mark(local, Mark::IsClosure);
            self.change(local, |group| {
                group.functions.insert(*function);
            });
            self.leave_all(captured);
        } else if let Value::Static(id) = value
            && *id == self.blank
        {
            // The placeholder of a field that this variant does not have.
        } else if let Value::Static(id) = value
            && let Some(tag) = self.tag_of_empty(*id)
        {
            self.make(local, tag, Vec::new());
        } else {
            self.stay(local);
            self.read(local, value);
        }
    }

    /// The variant of a static object without fields.
    fn tag_of_empty(&self, StaticId(id): StaticId) -> Option<u16> {
        let object = usize::try_from(id).ok();
        let Static::Object {
            kind: Kind::Fields,
            tag,
            fields,
        } = object.and_then(|id| self.statics.get(id))?
        else {
            return None;
        };
        fields.is_empty().then_some(*tag)
    }

    /// `local` gets something that is read from others.
    fn read(&mut self, local: LocalId, value: &Value) {
        if let Value::Field(object, field) = value {
            let part = Part {
                field: *field,
                class: self.class(local),
            };
            self.change(*object, |group| {
                group.reads.insert(part);
            });
        } else if let Some(emptied) = self.numbers.emptied(value) {
            // Without the object, the array is in the local for the field, and nobody else has that.
            let part = Part {
                field: emptied.field,
                class: Class::Object,
            };
            self.change(emptied.object, |group| {
                group.reads.insert(part);
            });
        } else if let Value::Tag(object) = value {
            self.mark(*object, Mark::AsksForTag);
        } else {
            self.leave_all(&blocks::locals_read(value));
        }
    }

    fn leave_all(&mut self, locals: &[LocalId]) {
        for local in locals {
            self.leave(*local);
        }
    }

    fn make(&mut self, local: LocalId, tag: u16, classes: Vec<Class>) {
        let loops = self.loops;
        self.change(local, |group| {
            if classes.len() > FIELDS {
                group.marks.insert(Mark::Stays);
            }
            group.shapes.insert(Shape { tag, classes });
            group.made += 1;
            group.made_in_loops = group.made_in_loops.max(loops);
        });
    }

    fn leave(&mut self, local: LocalId) {
        let loops = self.loops;
        self.change(local, |group| {
            group.leaves += 1;
            group.leaves_in_loops = group.leaves_in_loops.max(loops);
        });
    }
}

impl Group {
    fn add(&mut self, other: Self) {
        self.marks.extend(other.marks);
        self.shapes.extend(other.shapes);
        self.reads.extend(other.reads);
        self.functions.extend(other.functions);
        self.made += other.made;
        self.made_in_loops = self.made_in_loops.max(other.made_in_loops);
        self.size += other.size;
        self.leaves += other.leaves;
        self.leaves_in_loops = self.leaves_in_loops.max(other.leaves_in_loops);
    }

    fn has(&self, mark: Mark) -> bool {
        self.marks.contains(&mark)
    }

    /// The one shape that all of its objects have.
    fn only_shape(&self) -> Option<&Shape> {
        self.shapes.first().filter(|_| self.shapes.len() == 1)
    }

    /// What its objects become. `None` if they stay.
    fn apart(&self) -> Option<Apart> {
        if self.has(Mark::Stays) || self.made == 0 {
            return None;
        }
        // Who else has a cell would not see its new value.
        if self.has(Mark::Changes) && (self.size > 1 || self.made > 1) {
            return None;
        }
        let mut parts = self.reads.clone();
        let mut made_again = None;
        let mut made_closure = None;
        if self.leaves > 0 {
            // One new object where it leaves the function has to be less than one in each round of a loop. A closure
            // has several places that make one, of which one can leave in a loop, and it is still made less often.
            let nested = self.leaves_in_loops < self.made_in_loops;
            let several = self.has(Mark::IsClosure)
                && self.leaves_in_loops == self.made_in_loops
                && self.made > self.leaves;
            let is_less = self.leaves == 1 && (nested || several);
            let shape = self.only_shape().filter(|_| is_less)?;
            if self.has(Mark::IsClosure) {
                let mut functions = self.functions.iter();
                let function = *functions.next()?;
                if functions.next().is_some() {
                    return None;
                }
                let fields = (1..).zip(shape.classes.iter().skip(1));
                parts.extend(fields.map(|(field, class)| Part {
                    field,
                    class: *class,
                }));
                made_closure = Some(function);
            } else {
                let fields = (0..).zip(&shape.classes);
                parts.extend(fields.map(|(field, class)| Part {
                    field,
                    class: *class,
                }));
            }
            made_again = Some(shape.clone());
        }
        parts
            .iter()
            .all(|part| self.is_made(*part))
            .then_some(Apart {
                has_tag: self.has(Mark::AsksForTag),
                parts,
                made_again,
                made_closure,
            })
    }

    /// Whether a part is what is made. Two variants can have different classes at one position, and a field that is
    /// read on a way that no value of this group takes, as a match arm for a variant that it never makes, gets a
    /// placeholder. A word of type bits that does not say the class yet may be either at run time, so it stays.
    fn is_made(&self, part: Part) -> bool {
        let classes: Vec<Class> = self
            .shapes
            .iter()
            .filter_map(|shape| shape.class_of(part.field))
            .collect();
        if classes
            .iter()
            .any(|class| matches!(class, Class::Unknown { .. }))
            || matches!(part.class, Class::Unknown { .. })
        {
            return classes.iter().all(|class| *class == part.class);
        }
        self.shapes.len() == 1 || self.has_one_shape_each()
    }

    /// Whether each variant always has the same classes. The handlers that a function got are in a local without
    /// counts, and new ones are not, so one that is read could be either.
    fn has_one_shape_each(&self) -> bool {
        let tags: BTreeSet<u16> = self.shapes.iter().map(|shape| shape.tag).collect();
        tags.len() == self.shapes.len()
    }
}
