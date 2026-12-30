//! Moves a `match` into the branches that make its value.
//!
//! ```text
//! if l1 { set tag = 1; set part = l2 } else { set tag = 0 }      if l1 { set r = l2 } else { set r = l3 }
//! l4 = copy tag
//! if l4 == 1 { set r = part } else { set r = l3 }
//! ```
//!
//! Each branch says which variant it gives, so it knows which arm runs after it. If no two branches give the same
//! one, each arm still is there once. If two do, only a short one is there twice.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::blocks;
use asterion_mir::change;
use asterion_mir::ownership;
use asterion_mir::{Block, Function, LocalId, Statement, Value};

use crate::fresh::{self, Into};
use crate::passes::tidy;

/// How many statements a `match` can have that comes to branches that give different variants.
const LARGE: usize = 400;

/// How many it can have if two of them give the same one.
const SMALL: usize = 10;

/// Changes a function, and says whether it did.
pub(crate) fn thread(function: &mut Function) -> bool {
    let mut next_label = fresh::next_label(function);
    let mut numbers = BTreeMap::new();
    numbers_in(&function.body, &mut numbers);
    let body = mem::take(&mut function.body);
    let mut threader = Threader {
        numbers,
        into: Into {
            locals: &mut function.locals,
            next_label: &mut next_label,
        },
        has_changed: false,
    };
    let body = threader.block(body);
    let has_changed = threader.has_changed;
    function.body = body;
    has_changed
}

/// The locals that are a number that is written out.
fn numbers_in(Block(statements): &Block, found: &mut BTreeMap<LocalId, u64>) {
    for statement in statements {
        if let Statement::Let(local, Value::Number(bits)) = statement {
            found.insert(*local, *bits);
        }
        for inner in blocks::inner_blocks(statement) {
            numbers_in(inner, found);
        }
    }
}

struct Threader<'function> {
    numbers: BTreeMap<LocalId, u64>,
    into: Into<'function>,
    has_changed: bool,
}

impl Threader<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let mut left = statements;
        let mut at = 0;
        while at < left.len() {
            self.move_next(&mut left, at);
            if let Some(statement) = left.get_mut(at) {
                for inner in change::inner_blocks(statement) {
                    *inner = self.block(mem::take(inner));
                }
            }
            at += 1;
        }
        Block(left)
    }

    /// Moves the `match` after the branches at `at` into them, if they decide it.
    fn move_next(&mut self, statements: &mut Vec<Statement>, at: usize) {
        let Some((branches, after)) = statements.split_at_checked(at + 1) else {
            return;
        };
        let Some(branches @ (Statement::If { .. } | Statement::Switch { .. })) = branches.last()
        else {
            return;
        };
        // What stands between the two only calculates.
        let between = after.iter().take_while(|statement| {
            matches!(statement, Statement::Let(_, value) if ownership::is_pure(value))
                || matches!(statement, Statement::Declare(_))
        });
        let count = between.count() + 1;
        let Some((moved, rest)) = after.split_at_checked(count) else {
            return;
        };
        let Some(decided) = decided_by(moved) else {
            return;
        };
        let mut given = BTreeSet::new();
        let mut is_once = true;
        for Block(branch) in blocks::inner_blocks(branches) {
            if !tidy::falls(branch) {
                continue;
            }
            let Some(number) = self.last_number(branch, decided) else {
                return;
            };
            is_once &= given.insert(number);
        }
        let most = if is_once { LARGE } else { SMALL };
        if given.is_empty() || fresh::size(moved, most) > most || !stays_inside(moved, rest) {
            return;
        }
        self.has_changed = true;
        let rest = statements.split_off(at + 1 + count);
        let moved = statements.split_off(at + 1);
        self.put(statements, moved);
        statements.extend(rest);
    }

    /// Puts code into each branch of the last statement that goes on. What the code after it needs is declared
    /// before the branches.
    fn put(&mut self, statements: &mut Vec<Statement>, mut moved: Vec<Statement>) {
        let is_declared = |statement: &Statement| matches!(statement, Statement::Declare(_));
        let declared: Vec<Statement> = moved
            .iter()
            .filter(|one| is_declared(one))
            .cloned()
            .collect();
        moved.retain(|statement| !is_declared(statement));
        let Some(mut branches) = statements.pop() else {
            return;
        };
        let mut is_first = true;
        for Block(branch) in change::inner_blocks(&mut branches) {
            if !tidy::falls(branch) {
                continue;
            }
            if mem::take(&mut is_first) {
                branch.extend(moved.iter().cloned());
            } else {
                branch.extend(fresh::copy(&moved, &mut self.into));
            }
        }
        statements.extend(declared);
        statements.push(branches);
    }

    /// The number that a branch gives a variable last, if it is written out.
    fn last_number(&self, branch: &[Statement], variable: LocalId) -> Option<u64> {
        for statement in branch.iter().rev() {
            if let Statement::Set(local, value) = statement
                && *local == variable
            {
                return self.numbers.get(value).copied();
            }
            let inner = blocks::inner_blocks(statement).into_iter();
            if inner.flat_map(fresh::set_in).any(|local| local == variable) {
                return None;
            }
        }
        None
    }
}

/// The variable whose value decides which way the branches at the end of some code go.
fn decided_by(code: &[Statement]) -> Option<LocalId> {
    let (last, before) = code.split_last()?;
    let (Statement::If {
        condition: local, ..
    }
    | Statement::Switch { value: local, .. }) = last
    else {
        return None;
    };
    let mut local = *local;
    let is_number = |local: LocalId| {
        before.iter().any(|statement| {
            matches!(statement, Statement::Let(other, Value::Number(_)) if *other == local)
        })
    };
    for statement in before.iter().rev() {
        let Statement::Let(given, value) = statement else {
            continue;
        };
        if *given != local {
            continue;
        }
        if let Value::Copy(from) = value {
            return Some(*from);
        }
        local = if let Value::Not(operand) = value {
            *operand
        } else if let Value::Compare { left, right, .. } = value {
            // One of the two is a number.
            if is_number(*right) { *left } else { *right }
        } else {
            return None;
        };
    }
    None
}

/// Whether the code after some code reads nothing that it defines, but for what is declared.
fn stays_inside(code: &[Statement], rest: &[Statement]) -> bool {
    let defined = code.iter().filter_map(|statement| {
        if let Statement::Let(local, _) = statement {
            Some(*local)
        } else {
            None
        }
    });
    let defined: BTreeSet<LocalId> = defined.collect();
    let mut left: Vec<&Statement> = rest.iter().collect();
    while let Some(statement) = left.pop() {
        let mut named = blocks::locals_of(statement).into_iter();
        if named.any(|local| defined.contains(&local)) {
            return false;
        }
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    true
}
