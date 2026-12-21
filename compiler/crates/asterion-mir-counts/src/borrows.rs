//! Removes the reference count a borrowed field read gets when it is only read before
//! its object changes (ARC-14).
//!
//! The counts make every local own its value, so a `Field` read that an object owns
//! gets a `Dup`, and a `Drop` on every way out. When the value is only read, and the object it
//! came from does not change while it is read, the read can stay borrowed: it needs no count at
//! all. This removes a count change and a run-time check on a type parameter from each step of a
//! tree or list walk.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use crate::flow;
use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, Function, LocalId, Program, Statement};

/// What a scan finds about a local read from another local.
#[derive(Default)]
struct Uses {
    /// The local that owns the object it was read from.
    base: Option<LocalId>,
    /// Where its `Let` is.
    let_at: Option<u32>,
    /// Where its one `Dup` is.
    dup_at: Option<u32>,
    /// Whether its value is taken over elsewhere, or it is changed itself.
    bad: bool,
}

/// Removes the counts of borrowed field and element reads that only read their value.
#[must_use]
pub fn remove_borrowed_counts(mut program: Program) -> Program {
    for function in &mut program.functions {
        remove_in_function(function);
    }
    program
}

fn remove_in_function(function: &mut Function) {
    let reads = scan(function);
    let volatile = volatile_locals(function);
    let safe: BTreeSet<LocalId> = reads
        .iter()
        .filter_map(|(local, uses)| can_remove(function, &volatile, *local, uses).then_some(*local))
        .collect();
    let removable: BTreeSet<LocalId> = safe
        .iter()
        .filter(|local| {
            reads
                .get(local)
                .and_then(|uses| uses.base)
                .is_some_and(|base| !safe.contains(&base))
        })
        .copied()
        .collect();
    if removable.is_empty() {
        return;
    }
    let body = mem::take(&mut function.body);
    function.body = rewrite(body, &removable);
}

fn can_remove(
    function: &Function,
    volatile: &BTreeSet<LocalId>,
    local: LocalId,
    uses: &Uses,
) -> bool {
    let (Some(base), Some(let_at), Some(dup_at)) = (uses.base, uses.let_at, uses.dup_at) else {
        return false;
    };
    if uses.bad || dup_at != let_at.saturating_add(1) || function.parameters.contains(&local) {
        return false;
    }
    if volatile.contains(&base) {
        return false;
    }
    let Some(position) = usize::try_from(local.0).ok() else {
        return false;
    };
    if !function
        .locals
        .get(position)
        .is_some_and(|local| local.class.is_counted())
    {
        return false;
    }
    !flow::changes_before_read(&function.body, &function.parameters, local, base)
}

fn scan(function: &Function) -> BTreeMap<LocalId, Uses> {
    let mut reads: BTreeMap<LocalId, Uses> = BTreeMap::new();
    for statement in statements_in(&function.body) {
        if let Statement::Let(local, value) = statement
            && let Some(base) = read_base(value)
        {
            reads.entry(*local).or_default().base = Some(base);
        }
    }
    let mut scanner = Scanner {
        reads: &mut reads,
        next: 0,
    };
    scanner.block(&function.body);
    reads
}

/// The locals whose object something can change without a visible `Set` in this function, and
/// locals read from them: captured cells, cells in a closure's environment, and objects that a
/// `SetField` changes.
fn volatile_locals(function: &Function) -> BTreeSet<LocalId> {
    let mut volatile = BTreeSet::new();
    for parameter in &function.parameters {
        if class_of(function, *parameter) == Some(asterion_mir::Class::Object) {
            volatile.insert(*parameter);
        }
    }
    for statement in statements_in(&function.body) {
        match statement {
            Statement::Let(_, Value::Closure(_, captured)) => {
                volatile.extend(captured.iter().copied());
            }
            Statement::Let(
                _,
                Value::Call(_, arguments)
                | Value::CallClosure(_, arguments)
                | Value::Runtime(_, arguments),
            ) => {
                volatile.extend(arguments.iter().copied());
            }
            Statement::SetField { object, .. } => {
                volatile.insert(*object);
            }
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::TailCall(..)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for statement in statements_in(&function.body) {
            if let Statement::Let(local, value) = statement
                && let Some(base) = read_from(value)
                && volatile.contains(&base)
                && volatile.insert(*local)
            {
                changed = true;
            }
        }
    }
    volatile
}

fn class_of(function: &Function, local: LocalId) -> Option<asterion_mir::Class> {
    usize::try_from(local.0)
        .ok()
        .and_then(|position| function.locals.get(position))
        .map(|local| local.class)
}

/// The local whose field or element a value reads, or that it copies.
fn read_from(value: &Value) -> Option<LocalId> {
    match value {
        Value::Field(base, _) | Value::Element(base, _) | Value::Copy(base) => Some(*base),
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
        | Value::Types(_)
        | Value::Token(_) => None,
    }
}

/// The local whose field a value reads.
fn read_base(value: &Value) -> Option<LocalId> {
    match value {
        Value::Field(base, _) => Some(*base),
        Value::Copy(_)
        | Value::Number(_)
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
        | Value::Token(_) => None,
    }
}

fn statements_in(block: &Block) -> Vec<&Statement> {
    let mut all = Vec::new();
    collect_statements(block, &mut all);
    all
}

fn collect_statements<'code>(block: &'code Block, all: &mut Vec<&'code Statement>) {
    for statement in &block.0 {
        all.push(statement);
        for inner in blocks::inner_blocks(statement) {
            collect_statements(inner, all);
        }
    }
}

struct Scanner<'scan> {
    reads: &'scan mut BTreeMap<LocalId, Uses>,
    next: u32,
}

impl Scanner<'_> {
    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            let position = self.next;
            self.next = self.next.saturating_add(1);
            self.statement(statement, position);
        }
    }

    fn note_taken(&mut self, local: LocalId) {
        if let Some(uses) = self.reads.get_mut(&local) {
            uses.bad = true;
        }
    }

    fn value(&mut self, value: &Value) {
        for local in ownership::taken_over(value) {
            self.note_taken(local);
        }
        if let Value::Runtime(_, arguments)
        | Value::Call(_, arguments)
        | Value::CallClosure(_, arguments) = value
        {
            for local in arguments {
                self.note_taken(*local);
            }
        }
    }

    fn statement(&mut self, statement: &Statement, position: u32) {
        match statement {
            Statement::Let(local, value) => {
                if read_base(value).is_some()
                    && let Some(uses) = self.reads.get_mut(local)
                {
                    uses.let_at = Some(position);
                }
                self.value(value);
            }
            Statement::Dup(local) => {
                if let Some(uses) = self.reads.get_mut(local) {
                    if uses.dup_at.is_some() {
                        uses.bad = true;
                    }
                    uses.dup_at = Some(position);
                }
            }
            Statement::Set(target, value) => {
                self.note_taken(*value);
                if let Some(uses) = self.reads.get_mut(target) {
                    uses.bad = true;
                }
            }
            Statement::SetGlobal(_, value) | Statement::Unwind { value, .. } => {
                self.note_taken(*value);
            }
            Statement::SetField { value, .. }
            | Statement::Return(value)
            | Statement::Panic(value) => self.note_taken(*value),
            Statement::TailCall(_, arguments) => {
                for argument in arguments {
                    self.note_taken(*argument);
                }
            }
            Statement::Stopped { then, .. } => self.block(then),
            Statement::If {
                then, otherwise, ..
            } => {
                self.block(then);
                self.block(otherwise);
            }
            Statement::Switch { cases, .. } => {
                for case in cases {
                    self.block(case);
                }
            }
            Statement::Loop(_, body) | Statement::Labeled(_, body) => self.block(body),
            Statement::Declare(_)
            | Statement::Drop(_)
            | Statement::Break(_)
            | Statement::Continue(_) => {}
        }
    }
}

/// Removes the `Dup` and `Drop` of the borrowed reads, and keeps their `Let`.
fn rewrite(block: Block, removable: &BTreeSet<LocalId>) -> Block {
    let mut output = Vec::new();
    let mut statements = block.0.into_iter().peekable();
    while let Some(mut statement) = statements.next() {
        let borrowed = match &statement {
            Statement::Let(local, _) if removable.contains(local) => Some(*local),
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::TailCall(..)
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => None,
        };
        if let Some(local) = borrowed {
            if matches!(statements.peek(), Some(Statement::Dup(next)) if *next == local) {
                statements.next();
            }
            output.push(statement);
            continue;
        }
        if let Statement::Drop(local) = &statement
            && removable.contains(local)
        {
            continue;
        }
        rewrite_statement(&mut statement, removable);
        output.push(statement);
    }
    Block(output)
}

fn rewrite_statement(statement: &mut Statement, removable: &BTreeSet<LocalId>) {
    match statement {
        Statement::If {
            then, otherwise, ..
        } => {
            *then = rewrite(mem::take(then), removable);
            *otherwise = rewrite(mem::take(otherwise), removable);
        }
        Statement::Switch { cases, .. } => {
            for case in cases {
                *case = rewrite(mem::take(case), removable);
            }
        }
        Statement::Loop(_, body)
        | Statement::Labeled(_, body)
        | Statement::Stopped { then: body, .. } => {
            *body = rewrite(mem::take(body), removable);
        }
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
        | Statement::Drop(_) => {}
    }
}
