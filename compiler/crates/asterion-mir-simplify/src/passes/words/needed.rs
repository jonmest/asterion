//! The paths of the locals whose values are followed.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::{Block, Function, LocalId, Statement, Value, blocks};

pub(super) type Path = Vec<u32>;

const MAX_DEPTH: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Node {
    pub(super) local: LocalId,
    pub(super) path: Path,
}

impl Node {
    pub(super) fn local(local: LocalId) -> Self {
        Self {
            local,
            path: Path::new(),
        }
    }

    pub(super) fn inside(local: LocalId, field: u32, rest: &[u32]) -> Option<Self> {
        if rest.len() >= MAX_DEPTH {
            return None;
        }
        let mut path = Vec::with_capacity(rest.len() + 1);
        path.push(field);
        path.extend_from_slice(rest);
        Some(Self { local, path })
    }
}

/// The paths of the locals whose values are followed.
pub(super) struct Needed {
    paths: BTreeMap<LocalId, BTreeSet<Path>>,
}

impl Needed {
    pub(super) fn of(function: &Function) -> Self {
        let paths = (0..function.locals.len())
            .filter_map(|position| u32::try_from(position).ok().map(LocalId))
            .map(|local| (local, BTreeSet::from([Path::new()])))
            .collect();
        let mut needed = Self { paths };
        for _ in 0..64 {
            if !needed.scan(&function.body) {
                break;
            }
        }
        needed
    }

    pub(super) fn paths_of(&self, local: LocalId) -> Vec<Path> {
        self.paths
            .get(&local)
            .map(|paths| paths.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn add(&mut self, local: LocalId, path: Path) -> bool {
        if path.len() > MAX_DEPTH {
            return false;
        }
        self.paths.entry(local).or_default().insert(path)
    }

    fn scan(&mut self, Block(statements): &Block) -> bool {
        let mut changed = false;
        for statement in statements {
            changed |= self.note(statement);
            for inner in blocks::inner_blocks(statement) {
                changed |= self.scan(inner);
            }
        }
        changed
    }

    fn note(&mut self, statement: &Statement) -> bool {
        match statement {
            Statement::Let(local, value) => self.note_value(*local, value),
            Statement::Set(local, from) => self.copy(*local, *from),
            Statement::SetField {
                object,
                field,
                value,
            } => self.note_field(*object, *field, *value),
            Statement::Declare(_)
            | Statement::SetGlobal(..)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Further(_)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => false,
        }
    }

    fn copy(&mut self, local: LocalId, from: LocalId) -> bool {
        let paths = self.paths_of(local);
        let mut changed = false;
        for path in paths {
            changed |= self.add(from, path);
        }
        changed
    }

    fn note_value(&mut self, local: LocalId, value: &Value) -> bool {
        let paths = self.paths_of(local);
        let mut changed = false;
        for path in paths {
            changed |= match value {
                Value::Copy(from) => self.add(*from, path),
                Value::Field(object, field) => self.prepend(*object, *field, &path),
                Value::Closure(_, captures) => self.inside_captures(captures, &path),
                Value::New { fields, .. } => self.inside_fields(fields, &path),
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
                | Value::Call(..)
                | Value::Further(..)
                | Value::CallClosure(..)
                | Value::Runtime(..)
                | Value::Array(_)
                | Value::ArrayWide { .. }
                | Value::Tag(_)
                | Value::Length(_)
                | Value::Element(..)
                | Value::ElementWide { .. }
                | Value::Types(_)
                | Value::Token(_) => false,
            };
        }
        changed
    }

    fn prepend(&mut self, object: LocalId, field: u32, path: &[u32]) -> bool {
        let mut next = Vec::with_capacity(path.len() + 1);
        next.push(field);
        next.extend_from_slice(path);
        self.add(object, next)
    }

    fn inside_captures(&mut self, captures: &[LocalId], path: &[u32]) -> bool {
        let Some((first, rest)) = path.split_first() else {
            return false;
        };
        let Some(position) = usize::try_from(first.saturating_sub(1)).ok() else {
            return false;
        };
        if *first == 0 {
            return false;
        }
        let Some(capture) = captures.get(position).copied() else {
            return false;
        };
        self.add(capture, rest.to_vec())
    }

    fn inside_fields(&mut self, fields: &[LocalId], path: &[u32]) -> bool {
        let Some((first, rest)) = path.split_first() else {
            return false;
        };
        let Some(position) = usize::try_from(*first).ok() else {
            return false;
        };
        let Some(field) = fields.get(position).copied() else {
            return false;
        };
        self.add(field, rest.to_vec())
    }

    fn note_field(&mut self, object: LocalId, field: u32, value: LocalId) -> bool {
        let paths = self.paths_of(object);
        let mut changed = false;
        for path in paths {
            let Some((first, rest)) = path.split_first() else {
                continue;
            };
            if *first == field {
                changed |= self.add(value, rest.to_vec());
            }
        }
        changed
    }
}
