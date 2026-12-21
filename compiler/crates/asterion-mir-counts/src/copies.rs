//! Removes the copy of a mutable variable when the copy only reads the value before the variable
//! changes (ARC-14).
//!
//! Reading a mutable variable in Core makes a temporary local with `copy`, so that the value stays
//! the same if the variable changes later. The counts then `Dup` the temporary and `Drop` it on
//! every way out. Where the temporary is only read before the variable changes, the temporary need
//! not own a reference at all: its uses read the variable itself. This removes a count change and
//! two statements from every round of a loop that walks a mutable value, such as a tree descent.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use crate::flow;
use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, Function, LocalId, Program, Statement};

/// Removes copies of mutable variables that are only read before the variable changes.
#[must_use]
pub fn remove_copies(mut program: Program) -> Program {
    for function in &mut program.functions {
        remove_in_function(function);
    }
    program
}

/// What a scan finds about one copy local.
#[derive(Default)]
struct Uses {
    /// The local it copies.
    source: Option<LocalId>,
    /// Where its `Let` is.
    let_at: Option<u32>,
    /// Where its one `Dup` is.
    dup_at: Option<u32>,
    /// Whether its value is taken over elsewhere, or it is changed itself.
    bad: bool,
}

fn remove_in_function(function: &mut Function) {
    let copies = scan(function);
    let safe: BTreeMap<LocalId, LocalId> = copies
        .iter()
        .filter_map(|(local, uses)| {
            can_remove(function, *local, uses).map(|source| (*local, source))
        })
        .collect();
    let removable: BTreeSet<LocalId> = safe
        .iter()
        .filter_map(|(local, source)| (!safe.contains_key(source)).then_some(*local))
        .collect();
    if removable.is_empty() {
        return;
    }
    let mut names = BTreeMap::new();
    for local in &removable {
        if let Some(source) = safe.get(local) {
            names.insert(*local, *source);
        }
    }
    let body = mem::take(&mut function.body);
    function.body = rewrite(body, &names);
}

/// The local that a copy can be replaced by, if any.
fn can_remove(function: &Function, local: LocalId, uses: &Uses) -> Option<LocalId> {
    let source = uses.source?;
    let (Some(let_at), Some(dup_at)) = (uses.let_at, uses.dup_at) else {
        return None;
    };
    if uses.bad || dup_at != let_at.saturating_add(1) {
        return None;
    }
    if function.parameters.contains(&local) {
        return None;
    }
    let position = usize::try_from(local.0).ok()?;
    let class = function.locals.get(position)?.class;
    if !class.is_counted() {
        return None;
    }
    if flow::changes_before_read(&function.body, &function.parameters, local, source) {
        return None;
    }
    Some(source)
}

/// Scans a function for its copy locals.
fn scan(function: &Function) -> BTreeMap<LocalId, Uses> {
    let mut copies: BTreeMap<LocalId, Uses> = BTreeMap::new();
    for statement in statements_in(&function.body) {
        if let Statement::Let(local, Value::Copy(source)) = statement {
            copies.entry(*local).or_default().source = Some(*source);
        }
    }
    let mut scanner = Scanner {
        copies: &mut copies,
        next: 0,
    };
    scanner.block(&function.body);
    copies
}

/// All statements of a block and the blocks inside it, in their order.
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
    copies: &'scan mut BTreeMap<LocalId, Uses>,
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
        if let Some(uses) = self.copies.get_mut(&local) {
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
                if matches!(value, Value::Copy(_))
                    && let Some(uses) = self.copies.get_mut(local)
                {
                    uses.let_at = Some(position);
                }
                self.value(value);
            }
            Statement::Dup(local) => {
                if let Some(uses) = self.copies.get_mut(local) {
                    if uses.dup_at.is_some() {
                        uses.bad = true;
                    }
                    uses.dup_at = Some(position);
                }
            }
            Statement::Set(target, value) => {
                self.note_taken(*value);
                if let Some(uses) = self.copies.get_mut(target) {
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

/// Removes the copies and replaces their reads by the locals that they copied.
fn rewrite(block: Block, names: &BTreeMap<LocalId, LocalId>) -> Block {
    let mut output = Vec::new();
    let mut statements = block.0.into_iter().peekable();
    while let Some(mut statement) = statements.next() {
        if let Statement::Let(local, Value::Copy(_)) = &statement
            && names.contains_key(local)
        {
            if matches!(statements.peek(), Some(Statement::Dup(next)) if next == local) {
                statements.next();
            }
            continue;
        }
        if let Statement::Drop(local) = &statement
            && names.contains_key(local)
        {
            continue;
        }
        rename_statement(&mut statement, names);
        output.push(statement);
    }
    Block(output)
}

fn rename_statement(statement: &mut Statement, names: &BTreeMap<LocalId, LocalId>) {
    match statement {
        Statement::Let(_, value) => rename_value(value, names),
        Statement::Set(_, value)
        | Statement::SetGlobal(_, value)
        | Statement::Unwind { value, .. }
        | Statement::Return(value)
        | Statement::Panic(value)
        | Statement::Dup(value) => rename_value_local(value, names),
        Statement::SetField { object, value, .. } => {
            rename_value_local(object, names);
            rename_value_local(value, names);
        }
        Statement::If {
            condition,
            then,
            otherwise,
        } => {
            rename_value_local(condition, names);
            *then = rewrite(mem::take(then), names);
            *otherwise = rewrite(mem::take(otherwise), names);
        }
        Statement::Switch { value, cases } => {
            rename_value_local(value, names);
            for case in cases {
                *case = rewrite(mem::take(case), names);
            }
        }
        Statement::Loop(_, body)
        | Statement::Labeled(_, body)
        | Statement::Stopped { then: body, .. } => {
            *body = rewrite(mem::take(body), names);
        }
        Statement::TailCall(_, arguments) => {
            for argument in arguments {
                rename_value_local(argument, names);
            }
        }
        Statement::Declare(_)
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Drop(_) => {}
    }
}

fn rename_value_local(local: &mut LocalId, names: &BTreeMap<LocalId, LocalId>) {
    if let Some(source) = names.get(local) {
        *local = *source;
    }
}

fn rename_value(value: &mut Value, names: &BTreeMap<LocalId, LocalId>) {
    match value {
        Value::Copy(local)
        | Value::Not(local)
        | Value::Negate { operand: local, .. }
        | Value::Convert { operand: local, .. }
        | Value::Float { operand: local, .. }
        | Value::Field(local, _)
        | Value::Tag(local)
        | Value::Length(local) => rename_value_local(local, names),
        Value::Arithmetic { left, right, .. }
        | Value::Compare { left, right, .. }
        | Value::Wrapping { left, right, .. }
        | Value::Bits { left, right, .. }
        | Value::Element(left, right) => {
            rename_value_local(left, names);
            rename_value_local(right, names);
        }
        Value::Call(_, arguments)
        | Value::Runtime(_, arguments)
        | Value::New {
            fields: arguments, ..
        }
        | Value::Closure(_, arguments)
        | Value::Array(arguments) => {
            for argument in arguments {
                rename_value_local(argument, names);
            }
        }
        Value::CallClosure(closure, arguments) => {
            rename_value_local(closure, names);
            for argument in arguments {
                rename_value_local(argument, names);
            }
        }
        Value::Reusable { object, fields, .. } => {
            rename_value_local(object, names);
            for field in fields {
                rename_value_local(field, names);
            }
        }
        Value::Number(_)
        | Value::Static(_)
        | Value::Global(_)
        | Value::Types(_)
        | Value::Token(_) => {}
    }
}
