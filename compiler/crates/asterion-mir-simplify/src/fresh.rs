//! Copies code to another place, where its locals and labels need new numbers.

use std::collections::BTreeMap;

use asterion_mir::blocks;
use asterion_mir::change;
use asterion_mir::{Block, Class, Function, LabelId, Local, LocalId, Statement};

/// What the locals and labels of some code are called in a copy of it.
#[derive(Debug, Default)]
pub(crate) struct Names {
    locals: BTreeMap<LocalId, LocalId>,
    labels: BTreeMap<LabelId, LabelId>,
}

/// The locals and labels of the function that gets the copy.
pub(crate) struct Into<'function> {
    pub(crate) locals: &'function mut Vec<Local>,
    pub(crate) next_label: &'function mut u32,
}

impl Into<'_> {
    /// A new local. `None` if there are too many.
    pub(crate) fn local(&mut self, local: Local) -> Option<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).ok()?);
        self.locals.push(local);
        Some(id)
    }

    /// A new label.
    pub(crate) fn label(&mut self) -> LabelId {
        let label = LabelId(*self.next_label);
        *self.next_label = self.next_label.saturating_add(1);
        label
    }
}

impl Names {
    /// Calls `local` of the code `other` in the copy.
    pub(crate) fn call(&mut self, local: LocalId, other: LocalId) {
        self.locals.insert(local, other);
    }

    /// What a local is called in the copy. One without a name of its own stays what it is.
    pub(crate) fn local(&self, local: LocalId) -> LocalId {
        self.locals.get(&local).copied().unwrap_or(local)
    }

    /// The class of a local in the copy.
    pub(crate) fn class(&self, class: Class) -> Class {
        match class {
            Class::Number | Class::Object => class,
            Class::Unknown { types, bit } => Class::Unknown {
                types: self.local(types),
                bit,
            },
        }
    }

    /// The code with the names of the copy.
    pub(crate) fn block(&mut self, Block(statements): &Block, into: &mut Into<'_>) -> Block {
        let statements = statements.iter().map(|statement| {
            let mut copy = statement.clone();
            self.rename(&mut copy, into);
            for Block(inner) in change::inner_blocks(&mut copy) {
                for statement in inner {
                    self.inside(statement, into);
                }
            }
            copy
        });
        Block(statements.collect())
    }

    fn inside(&mut self, statement: &mut Statement, into: &mut Into<'_>) {
        self.rename(statement, into);
        for Block(inner) in change::inner_blocks(statement) {
            for statement in inner {
                self.inside(statement, into);
            }
        }
    }

    fn rename(&mut self, statement: &mut Statement, into: &mut Into<'_>) {
        for local in change::locals_used(statement) {
            *local = self.local(*local);
        }
        for local in change::locals_given(statement) {
            *local = self.local(*local);
        }
        if let Statement::Loop(label, _)
        | Statement::Labeled(label, _)
        | Statement::Break(label)
        | Statement::Continue(label) = statement
        {
            *label = *self.labels.entry(*label).or_insert_with(|| into.label());
        }
    }

    /// Keeps the labels of the code around it, which a copy inside of the same function leaves as well.
    pub(crate) fn keep_labels_except(&mut self, all: &[LabelId], own: &[LabelId]) {
        for label in all {
            if !own.contains(label) {
                self.labels.insert(*label, *label);
            }
        }
    }
}

/// The locals that a block gives a value with `Let`, `Declare`, or `Stopped`, and the labels that it has.
#[derive(Debug, Default)]
pub(crate) struct Defined {
    pub(crate) locals: Vec<LocalId>,
    pub(crate) labels: Vec<LabelId>,
    /// The labels that it leaves or goes on with.
    pub(crate) left: Vec<LabelId>,
    /// Whether it can end the function.
    pub(crate) ends: bool,
}

/// What a block defines.
pub(crate) fn defined_in(statements: &[Statement]) -> Defined {
    let mut found = Defined::default();
    let mut left: Vec<&Statement> = statements.iter().rev().collect();
    while let Some(statement) = left.pop() {
        match statement {
            Statement::Let(local, _) | Statement::Declare(local) => found.locals.push(*local),
            Statement::Stopped { value, signal, .. } => found.locals.extend([*value, *signal]),
            Statement::TrySet {
                changed, result, ..
            }
            | Statement::TryPush {
                changed, result, ..
            } => found.locals.extend([*changed, *result]),
            Statement::Loop(label, _) | Statement::Labeled(label, _) => found.labels.push(*label),
            Statement::Break(label) | Statement::Continue(label) => found.left.push(*label),
            Statement::Return(_) | Statement::Unwind { .. } | Statement::Panic(..) => {
                found.ends = true;
            }
            Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::SetField { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner.iter().rev());
        }
    }
    found
}

/// The number after that of every label of a function.
pub(crate) fn next_label(function: &Function) -> u32 {
    let labels = defined_in(&function.body.0).labels.into_iter();
    labels
        .map(|label| label.0.saturating_add(1))
        .max()
        .unwrap_or(0)
}

/// How many statements a block has, counting those inside of others, up to about `most`.
pub(crate) fn size(statements: &[Statement], most: usize) -> usize {
    let mut count = 0;
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        count += 1;
        if count > most {
            break;
        }
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    count
}

/// A copy of some code for another place in the same function, with locals and labels of its own.
pub(crate) fn copy(code: &[Statement], into: &mut Into<'_>) -> Vec<Statement> {
    copy_with_names(code, into).1
}

/// The same, and what the locals of the code are called in the copy.
pub(crate) fn copy_with_names(code: &[Statement], into: &mut Into<'_>) -> (Names, Vec<Statement>) {
    let defined = defined_in(code);
    let mut names = Names::default();
    names.keep_labels_except(&defined.left, &defined.labels);
    let first = into.locals.len();
    for local in defined.locals {
        let position = usize::try_from(local.0).ok();
        let original = position.and_then(|position| into.locals.get(position));
        if let Some(copy) = original.cloned().and_then(|original| into.local(original)) {
            names.call(local, copy);
        }
    }
    for copy in into.locals.iter_mut().skip(first) {
        copy.class = names.class(copy.class);
    }
    let Block(copy) = names.block(&Block(code.to_vec()), into);
    (names, copy)
}

/// The locals that a `Set` gives a value in a block, or in one inside of it.
pub(crate) fn set_in(Block(statements): &Block) -> Vec<LocalId> {
    let mut found = Vec::new();
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        if let Statement::Set(local, _) = statement {
            found.push(*local);
        }
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    found
}

/// How many `Set`s in some code give a local a value.
pub(crate) fn sets_in(statements: &[Statement], local: LocalId) -> usize {
    let mut count = 0;
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        count += usize::from(matches!(statement, Statement::Set(set, _) if *set == local));
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    count
}
