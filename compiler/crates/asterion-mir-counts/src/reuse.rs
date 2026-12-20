//! Reuses the memory of an object that a function matches and then replaces (ARC-14).
//!
//! When a function takes an owned local apart, reads its fields, and builds a new object of the same
//! tag and size, the old object is often freed right after the new one is made. If its reference
//! count is one, the new object can take its memory instead: the fields are written in place, and
//! the old object is not freed and allocated again. The pass only changes code where the old local
//! is replaced by the new one before anything else reads it, so the old value can never be seen.
//!
//! The runtime check is `Value::Reusable`: it reads the count, shape, and mask of the old object.
//! If the count is not one, or the shape or mask differs, the new object is made the usual way. The
//! check is added by the pass, and both the check of MIR and the object check of the runtime library
//! prove the result.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::{Block, Class, Function, Local, LocalId, Program, Statement};

/// Reuses objects in place where a function replaces them with an object of the same size.
#[must_use]
pub fn reuse_in_place(mut program: Program) -> Program {
    for function in &mut program.functions {
        let body = mem::take(&mut function.body);
        let definitions = definitions(&body);
        let parameters: BTreeSet<LocalId> = function.parameters.iter().copied().collect();
        let mut set_targets = BTreeSet::new();
        collect_set_targets(&body, &mut set_targets);
        let mut reuser = Reuser {
            function,
            definitions,
            parameters,
            set_targets,
            defined: BTreeSet::new(),
            released: BTreeSet::new(),
        };
        function.body = reuser.block(body);
    }
    program
}

/// How a local was read from another local, for finding the object that a new value comes from.
#[derive(Debug, Clone, Copy)]
enum Definition {
    /// `local = field base.position`
    Field { base: LocalId },
    /// `local = copy source`
    Copy(LocalId),
}

/// The definitions of the locals of a function that read another local.
fn definitions(body: &Block) -> BTreeMap<LocalId, Definition> {
    let mut definitions = BTreeMap::new();
    collect_definitions(body, &mut definitions);
    definitions
}

fn collect_definitions(Block(statements): &Block, definitions: &mut BTreeMap<LocalId, Definition>) {
    for statement in statements {
        if let Statement::Let(local, value) = statement {
            match value {
                Value::Field(base, _) => {
                    definitions.insert(*local, Definition::Field { base: *base });
                }
                Value::Copy(source) => {
                    definitions.insert(*local, Definition::Copy(*source));
                }
                Value::Number(_)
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
                | Value::Call(..)
                | Value::CallClosure(..)
                | Value::Runtime(..)
                | Value::New { .. }
                | Value::Reusable { .. }
                | Value::Closure(..)
                | Value::Array(_)
                | Value::Tag(_)
                | Value::Length(_)
                | Value::Element(..)
                | Value::Types(_)
                | Value::Token(_) => {}
            }
        }
        for inner in blocks::inner_blocks(statement) {
            collect_definitions(inner, definitions);
        }
    }
}

/// The locals that a `Set` gives a new value to.
fn collect_set_targets(Block(statements): &Block, targets: &mut BTreeSet<LocalId>) {
    for statement in statements {
        if let Statement::Set(local, _) = statement {
            targets.insert(*local);
        }
        for inner in blocks::inner_blocks(statement) {
            collect_set_targets(inner, targets);
        }
    }
}

/// The state of the pass in one function.
struct Reuser<'function> {
    /// The function, whose locals the pass adds to.
    function: &'function mut Function,
    /// How locals read other locals.
    definitions: BTreeMap<LocalId, Definition>,
    /// The parameters, which are borrowed and never changed.
    parameters: BTreeSet<LocalId>,
    /// The locals that a `Set` gives a new value to.
    set_targets: BTreeSet<LocalId>,
    /// The locals that have a value so far in this traversal.
    defined: BTreeSet<LocalId>,
    /// The locals that may have been let go of so far in this traversal.
    released: BTreeSet<LocalId>,
}

impl Reuser<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::new();
        for position in 0..statements.len() {
            let Some(first) = statements.get(position) else {
                continue;
            };
            let tail = statements.get(position + 1..).map_or(&[][..], |rest| rest);
            if let Some(replacement) = self.replacement(first, tail) {
                output.extend(replacement);
            } else {
                output.push(self.statement(first.clone()));
            }
            self.note(first);
        }
        Block(output)
    }

    /// The statement with its inner blocks changed.
    fn statement(&mut self, statement: Statement) -> Statement {
        match statement {
            Statement::If {
                condition,
                then,
                otherwise,
            } => Statement::If {
                condition,
                then: self.block(then),
                otherwise: self.block(otherwise),
            },
            Statement::Switch { value, cases } => Statement::Switch {
                value,
                cases: cases.into_iter().map(|case| self.block(case)).collect(),
            },
            Statement::Loop(label, body) => Statement::Loop(label, self.block(body)),
            Statement::Labeled(label, body) => Statement::Labeled(label, self.block(body)),
            Statement::Stopped {
                value,
                signal,
                then,
            } => Statement::Stopped {
                value,
                signal,
                then: self.block(then),
            },
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Unwind { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::TailCall(..)
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => statement,
        }
    }

    /// Records what an original statement does to the places that hold a value.
    fn note(&mut self, statement: &Statement) {
        match statement {
            Statement::Let(local, _) | Statement::Declare(local) => {
                self.defined.insert(*local);
                self.released.remove(local);
            }
            Statement::Set(local, _) => {
                self.released.remove(local);
            }
            Statement::Drop(local) => {
                self.released.insert(*local);
            }
            Statement::If {
                then, otherwise, ..
            } => {
                self.note_block(then);
                self.note_block(otherwise);
            }
            Statement::Switch { cases, .. } => {
                for case in cases {
                    self.note_block(case);
                }
            }
            Statement::Loop(_, body) | Statement::Labeled(_, body) => self.note_block(body),
            Statement::Stopped { then, .. } => self.note_block(then),
            Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Unwind { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::TailCall(..)
            | Statement::Panic(_)
            | Statement::Dup(_) => {}
        }
    }

    fn note_block(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.note(statement);
        }
    }

    /// Replaces `let fresh = new tag { fields }` with a reuse of the old object when it can.
    fn replacement(&mut self, statement: &Statement, tail: &[Statement]) -> Option<Vec<Statement>> {
        let Statement::Let(fresh, Value::New { tag, fields }) = statement else {
            return None;
        };
        if fields.is_empty() {
            return None;
        }
        let mut candidates = BTreeSet::new();
        for field in fields {
            if let Some(base) = self.field_base(*field) {
                candidates.insert(base);
            }
        }
        for old in candidates {
            if self.can_replace(old, *fresh, fields, tail) {
                return Some(self.build(old, *fresh, *tag, fields));
            }
        }
        None
    }

    /// Whether `old` may be changed in place for a new object `fresh`.
    fn can_replace(
        &self,
        old: LocalId,
        fresh: LocalId,
        fields: &[LocalId],
        tail: &[Statement],
    ) -> bool {
        if old == fresh || self.parameters.contains(&old) || !self.defined.contains(&old) {
            return false;
        }
        if self.released.contains(&old) || self.class(old) != Some(Class::Object) {
            return false;
        }
        if fields
            .iter()
            .any(|field| *field == old || self.copy_root(*field) == old)
        {
            return false;
        }
        moved_to(old, fresh, tail)
    }

    /// The object whose field a local reads, through copies of it or of the field.
    fn field_base(&self, local: LocalId) -> Option<LocalId> {
        let mut current = local;
        let mut seen = BTreeSet::new();
        while seen.insert(current) {
            match self.definitions.get(&current)? {
                Definition::Field { base } => return Some(self.copy_root(*base)),
                Definition::Copy(source) => current = *source,
            }
        }
        None
    }

    /// The local at the end of a chain of `copy`.
    fn copy_root(&self, local: LocalId) -> LocalId {
        let mut current = local;
        let mut seen = BTreeSet::new();
        while seen.insert(current) {
            if self.set_targets.contains(&current) {
                break;
            }
            match self.definitions.get(&current) {
                Some(Definition::Copy(source)) => current = *source,
                _ => break,
            }
        }
        current
    }

    fn class(&self, local: LocalId) -> Option<Class> {
        let position = usize::try_from(local.0).ok()?;
        self.function.locals.get(position).map(|local| local.class)
    }

    /// Adds a local of the function.
    fn add_local(&mut self, name: &str, class: Class) -> Option<LocalId> {
        let id = u32::try_from(self.function.locals.len()).ok()?;
        self.function.locals.push(Local {
            name: name.to_owned(),
            class,
        });
        Some(LocalId(id))
    }

    /// Builds the statements that reuse `old` or make a new object.
    fn build(
        &mut self,
        old: LocalId,
        fresh: LocalId,
        tag: u16,
        fields: &[LocalId],
    ) -> Vec<Statement> {
        let condition = self.add_local("reusable", Class::Number);
        let scratch = self.add_local("fresh", Class::Object);
        let (Some(condition), Some(scratch)) = (condition, scratch) else {
            return Vec::new();
        };
        let check = Value::Reusable {
            object: old,
            tag,
            fields: fields.to_vec(),
        };
        let mut reused = Vec::new();
        for (position, field) in fields.iter().enumerate() {
            let Ok(index) = u32::try_from(position) else {
                continue;
            };
            reused.push(Statement::SetField {
                object: old,
                field: index,
                value: *field,
            });
        }
        reused.push(Statement::Dup(old));
        reused.push(Statement::Set(fresh, old));
        let made = vec![
            Statement::Let(
                scratch,
                Value::New {
                    tag,
                    fields: fields.to_vec(),
                },
            ),
            Statement::Set(fresh, scratch),
        ];
        vec![
            Statement::Let(condition, check),
            Statement::Declare(fresh),
            Statement::If {
                condition,
                then: Block(reused),
                otherwise: Block(made),
            },
        ]
    }
}

/// Whether `old` is replaced by `fresh` before anything else reads it.
fn moved_to(old: LocalId, fresh: LocalId, tail: &[Statement]) -> bool {
    for statement in tail {
        if let Statement::Set(target, value) = statement
            && *target == old
            && *value == fresh
        {
            return true;
        }
        match statement {
            Statement::Dup(local) if *local == fresh => {}
            Statement::Drop(local) if *local == old || *local == fresh => {}
            Statement::Drop(_) => {}
            Statement::Set(target, value) => {
                if *target == old || *value == old {
                    return false;
                }
            }
            Statement::Let(local, value) => {
                if *local == old || blocks::locals_read(value).contains(&old) {
                    return false;
                }
            }
            Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Stopped { .. }
            | Statement::Declare(_)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Unwind { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::TailCall(..)
            | Statement::Panic(_)
            | Statement::Dup(_) => return false,
        }
    }
    false
}
