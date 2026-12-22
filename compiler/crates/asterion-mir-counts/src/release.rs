//! Lets go of a value after its last use, not at the end of its block (ARC-14).
//!
//! The counts pass lets each local go of its value at the end of the block that defined it, and
//! again on every way out of the function. A function with many ways out, as every function has
//! that can stop for a panic, then repeats the same long list of `Drop`s at each of them: the code
//! grows with the square of the length of the function. This pass moves the `Drop` of a local up
//! to right after the statement that uses it last, and takes the `Drop`s of that local out of
//! everything after that statement, where the local no longer holds a reference. The lists at the
//! ways out then hold only what is alive there, and the check of MIR proves the result as it
//! proves the counts.
//!
//! Only a local that one `Let` defines and that is an object is moved, and only when its `Drop`
//! is in the run of `Drop`s that ends its block (before `Return`, `Break`, and the like). Nothing
//! is put between a call and the `Stopped` that checks it, and nothing after a call that never
//! comes back.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::blocks;
use asterion_mir::ends::Ends;
use asterion_mir::ownership;
use asterion_mir::{Block, Class, Function, FunctionId, LocalId, Program, Statement};

/// Moves the `Drop`s of every function of a program with counts to where their locals are last
/// used. The variables that a debugger shows keep theirs until their blocks end (PRG-76).
#[must_use]
pub fn release_early(mut program: Program) -> Program {
    let ends = Ends::of(&program);
    let names = program.names.take();
    for (id, function) in (0..).map(FunctionId).zip(&mut program.functions) {
        let kept = names.as_ref().map(|names| names.variables_of(id));
        release_in_function(function, &ends, &kept.unwrap_or_default());
    }
    program.names = names;
    program
}

fn release_in_function(function: &mut Function, ends: &Ends, kept: &BTreeSet<LocalId>) {
    let mut body = mem::take(&mut function.body);
    let movable = &movable(function, &body) - kept;
    Mover { ends, movable }.block(&mut body);
    function.body = body;
}

/// The locals of class object that one `Let` defines, and that nothing else gives a value to.
fn movable(function: &Function, body: &Block) -> BTreeSet<LocalId> {
    let mut defined = BTreeMap::new();
    let mut fixed = BTreeSet::new();
    count_definitions(body, &mut defined, &mut fixed);
    let objects = |local: &LocalId| {
        let position = usize::try_from(local.0).ok();
        let class = position
            .and_then(|position| function.locals.get(position))
            .map(|local| local.class);
        class == Some(Class::Object)
    };
    defined
        .into_iter()
        .filter(|(local, count)| *count == 1 && !fixed.contains(local) && objects(local))
        .map(|(local, _)| local)
        .collect()
}

fn count_definitions(
    Block(statements): &Block,
    defined: &mut BTreeMap<LocalId, u32>,
    fixed: &mut BTreeSet<LocalId>,
) {
    for statement in statements {
        match statement {
            Statement::Let(local, _) => {
                let count = defined.entry(*local).or_insert(0);
                *count = count.saturating_add(1);
            }
            Statement::Declare(local) | Statement::Set(local, _) => {
                fixed.insert(*local);
            }
            Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
        for block in blocks_of(statement) {
            count_definitions(block, defined, fixed);
        }
    }
}

/// The blocks inside a statement.
fn blocks_of(statement: &Statement) -> Vec<&Block> {
    match statement {
        Statement::If {
            then, otherwise, ..
        } => vec![then, otherwise],
        Statement::Switch { cases, .. } => cases.iter().collect(),
        Statement::Loop(_, body) | Statement::Labeled(_, body) => vec![body],
        Statement::Stopped { then, .. } => vec![then],
        Statement::Let(..)
        | Statement::Declare(_)
        | Statement::Set(..)
        | Statement::SetGlobal(..)
        | Statement::SetField { .. }
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::Unwind { .. }
        | Statement::Panic(_)
        | Statement::Dup(_)
        | Statement::Drop(_) => Vec::new(),
    }
}

fn blocks_of_mut(statement: &mut Statement) -> Vec<&mut Block> {
    match statement {
        Statement::If {
            then, otherwise, ..
        } => vec![then, otherwise],
        Statement::Switch { cases, .. } => cases.iter_mut().collect(),
        Statement::Loop(_, body) | Statement::Labeled(_, body) => vec![body],
        Statement::Stopped { then, .. } => vec![then],
        Statement::Let(..)
        | Statement::Declare(_)
        | Statement::Set(..)
        | Statement::SetGlobal(..)
        | Statement::SetField { .. }
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::Unwind { .. }
        | Statement::Panic(_)
        | Statement::Dup(_)
        | Statement::Drop(_) => Vec::new(),
    }
}

struct Mover<'ends> {
    ends: &'ends Ends,
    movable: BTreeSet<LocalId>,
}

impl Mover<'_> {
    /// Moves the `Drop`s of the locals that the statements of a block define, then does the same
    /// in the blocks inside.
    fn block(&self, block: &mut Block) {
        let cuts = self.cuts(block);
        if !cuts.is_empty() {
            apply(block, &cuts);
        }
        for statement in &mut block.0 {
            for inner in blocks_of_mut(statement) {
                self.block(inner);
            }
        }
    }

    /// For each local to move, the number of the statement after which it is let go of.
    fn cuts(&self, Block(statements): &Block) -> BTreeMap<LocalId, usize> {
        let (start, end) = tail(statements);
        let mut ending: BTreeMap<LocalId, u32> = BTreeMap::new();
        for statement in statements.get(start..end).unwrap_or_default() {
            if let Statement::Drop(local) = statement {
                let count = ending.entry(*local).or_insert(0);
                *count = count.saturating_add(1);
            }
        }
        let mut last = BTreeMap::new();
        let mut defined = BTreeSet::new();
        for (position, statement) in statements.iter().enumerate() {
            if let Statement::Let(local, _) = statement {
                defined.insert(*local);
            }
            mentions(statement, position, &mut last);
        }
        let mut cuts = BTreeMap::new();
        for (local, count) in ending {
            if count != 1 {
                continue;
            }
            let Some(after) = last.get(&local).copied() else {
                continue;
            };
            if !defined.contains(&local) || !self.movable.contains(&local) || after >= start {
                continue;
            }
            match self.settle(statements, after) {
                Some(after) if after + 1 < start => {
                    cuts.insert(local, after);
                }
                _ => {}
            }
        }
        cuts
    }

    /// The statement after which a `Drop` may go, for a local last used at `position`: not
    /// between a call and its `Stopped`, and not after a call that never comes back. `None` if
    /// there is no such place.
    fn settle(&self, statements: &[Statement], position: usize) -> Option<usize> {
        let mut at = position;
        let mut after = position;
        loop {
            match statements.get(at) {
                Some(Statement::Let(_, value)) => {
                    if self.ends.never_returns(value) {
                        return None;
                    }
                    if ownership::gives_signal(value) {
                        after = after.max(check_after(statements, at, position));
                    }
                }
                Some(Statement::Dup(_) | Statement::Drop(_) | Statement::Stopped { .. }) => {}
                _ => break,
            }
            let Some(before) = at.checked_sub(1) else {
                break;
            };
            at = before;
        }
        Some(keep_together(statements, after))
    }
}

/// The place after a borrowed value gets its own reference: the `Dup` that follows its `Let` is
/// part of it, and the local it was read from may be let go of only after that.
fn keep_together(statements: &[Statement], after: usize) -> usize {
    match (statements.get(after), statements.get(after + 1)) {
        (Some(Statement::Let(local, value)), Some(Statement::Dup(duplicated)))
            if local == duplicated && ownership::is_borrowed(value) =>
        {
            after + 1
        }
        _ => after,
    }
}

/// The statement of the `Stopped` that checks the call at `call`, if it is at `position` or after,
/// and `position` if there is none.
fn check_after(statements: &[Statement], call: usize, position: usize) -> usize {
    let stopped = (call + 1..)
        .map_while(|next| statements.get(next).map(|found| (next, found)))
        .find(|(_, found)| !is_between(found));
    match stopped {
        Some((next, Statement::Stopped { .. })) if next >= position => next,
        _ => position,
    }
}

/// Whether a statement can come between a call and the `Stopped` that checks it.
fn is_between(statement: &Statement) -> bool {
    matches!(
        statement,
        Statement::Let(..) | Statement::Dup(_) | Statement::Drop(_)
    )
}

/// Where the run of `Drop`s at the end of a block starts and ends: before the first statement that
/// ends the way, which nothing after it is reached from, such as after the `resume` of a clause.
fn tail(statements: &[Statement]) -> (usize, usize) {
    let ends = |statement: &Statement| {
        matches!(
            statement,
            Statement::Return(_)
                | Statement::Unwind { .. }
                | Statement::Panic(_)
                | Statement::Break(_)
                | Statement::Continue(_)
        )
    };
    let end = statements.iter().position(ends).unwrap_or(statements.len());
    let mut start = end;
    while start > 0 && matches!(statements.get(start - 1), Some(Statement::Drop(_))) {
        start -= 1;
    }
    (start, end)
}

/// Notes `position` as the last use of every local that a statement names, in the blocks inside
/// it too. `Drop`s are not uses.
fn mentions(statement: &Statement, position: usize, last: &mut BTreeMap<LocalId, usize>) {
    if !matches!(statement, Statement::Drop(_)) {
        for local in blocks::locals_of(statement) {
            last.insert(local, position);
        }
    }
    for Block(inner) in blocks_of(statement) {
        for statement in inner {
            mentions(statement, position, last);
        }
    }
}

/// Takes the `Drop`s of the moved locals out of what comes after their statements, and puts one
/// after each.
fn apply(Block(statements): &mut Block, cuts: &BTreeMap<LocalId, usize>) {
    let mut output = Vec::with_capacity(statements.len());
    let mut done: BTreeSet<LocalId> = BTreeSet::new();
    for (position, mut statement) in mem::take(statements).into_iter().enumerate() {
        let gone = matches!(&statement, Statement::Drop(local) if done.contains(local));
        if !gone {
            if !done.is_empty() {
                for inner in blocks_of_mut(&mut statement) {
                    strip(inner, &done);
                }
            }
            output.push(statement);
        }
        let here = cuts.iter().filter(|(_, after)| **after == position);
        for (local, _) in here.collect::<Vec<_>>().into_iter().rev() {
            output.push(Statement::Drop(*local));
            done.insert(*local);
        }
    }
    *statements = output;
}

/// Takes the `Drop`s of some locals out of a block and all blocks inside.
fn strip(Block(statements): &mut Block, gone: &BTreeSet<LocalId>) {
    statements
        .retain(|statement| !matches!(statement, Statement::Drop(local) if gone.contains(local)));
    for statement in statements {
        for inner in blocks_of_mut(statement) {
            strip(inner, gone);
        }
    }
}
