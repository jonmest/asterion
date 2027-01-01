//! Reads everything else of a step before it takes an array out of its place.
//!
//! ```text
//! rows[at].items = rows[at].items.push(item)
//! ```
//!
//! The new row gets its other fields from the old one after `items` has changed. So `rows` was read again behind
//! `ast_empty_place`, by a name that then needed a reference of its own. With two references, nobody can take the array
//! out of its place, and the step copied it. These reads change nothing, and what they look at stays as it is until the
//! step ends, so they can come first. What the step does afterwards works with the variable itself again, and not with
//! another name for it. An object that the step changes itself stays where it is read. A check of a position can come first as well: it cannot fail, because the pass of
//! Core that planned the step (`in_place`) allows no failure after the change.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_abi::Returns;
use asterion_mir::ownership;
use asterion_mir::{Block, Function, LabelId, LocalId, Statement, Value};
use asterion_mir::{blocks, change};

/// Changes a function.
pub(crate) fn read_before(function: &mut Function) {
    let body = mem::take(&mut function.body);
    function.body = block(body);
}

/// A step after it took the first array out of its place.
struct Step {
    /// The variable with the place.
    object: LocalId,
    /// Where the next read can stand.
    place: usize,
    /// What the step has calculated since, which cannot come first.
    late: BTreeSet<LocalId>,
}

fn block(Block(statements): Block) -> Block {
    let changed = changed(&statements);
    let mut output: Vec<Statement> = Vec::new();
    let mut step: Option<Step> = None;
    // Other names of each variable, as long as that has the same value.
    let mut names: BTreeMap<LocalId, BTreeSet<LocalId>> = BTreeMap::new();
    for mut statement in statements {
        for inner in change::inner_blocks(&mut statement) {
            *inner = block(mem::take(inner));
        }
        if let Some(open) = &mut step {
            if can_come_first(&statement, &open.late) && !gives(&statement, &changed) {
                output.insert(open.place, statement);
                open.place += 1;
                continue;
            }
            let used = change::locals_used(&mut statement).into_iter();
            let others = names.get(&open.object);
            let other = used.filter(|used| others.is_some_and(|names| names.contains(used)));
            for local in other {
                *local = open.object;
            }
            if let Statement::Let(local, value) = &statement
                && !ownership::gives_signal(value)
                && !ownership::runs_code(value)
            {
                open.late.insert(*local);
                // It looks different before. No other code runs while a place is empty, but nothing here relies on it.
                open.late.extend(ownership::changes_argument(value));
            } else if !is_calm_branch(&statement, &mut open.late, &mut Vec::new()) {
                step = None;
            }
        } else if let Statement::Let(local, value) = &statement
            && let Some([object, _, _]) = ownership::emptied_place(value)
        {
            step = Some(Step {
                object,
                place: output.len(),
                late: BTreeSet::from([*local]),
            });
        }
        if let Statement::Let(name, Value::Copy(variable)) = &statement {
            names.entry(*variable).or_default().insert(*name);
        }
        forget_changed(&mut names, &statement);
        output.push(statement);
    }
    Block(output)
}

/// Whether a branch runs no other code, and every way through it goes on after it. Then `late` gets what it calculates.
/// `began` are the blocks around it that are a part of the branch.
fn is_calm_branch(
    statement: &Statement,
    late: &mut BTreeSet<LocalId>,
    began: &mut Vec<LabelId>,
) -> bool {
    let label = if let Statement::Labeled(label, _) = statement {
        Some(*label)
    } else if matches!(statement, Statement::If { .. } | Statement::Switch { .. }) {
        None
    } else {
        return false;
    };
    began.extend(label);
    let inner = blocks::inner_blocks(statement).into_iter();
    let mut inner = inner.flat_map(|Block(inner)| inner);
    let is_calm = inner.all(|statement| match statement {
        Statement::Let(local, value) => {
            late.insert(*local);
            late.extend(ownership::changes_argument(value));
            !ownership::gives_signal(value) && !ownership::runs_code(value)
        }
        Statement::TrySet {
            changed, result, ..
        }
        | Statement::TryPush {
            changed, result, ..
        } => {
            late.extend([*changed, *result]);
            false
        }
        Statement::Set(local, _) | Statement::Declare(local) => {
            late.insert(*local);
            true
        }
        Statement::Break(label) => began.contains(label),
        // Only the one after the last arm of a `match` can stand here, which no program comes to.
        Statement::Panic(..) => true,
        Statement::If { .. }
        | Statement::Switch { .. }
        | Statement::Labeled(..)
        | Statement::SetGlobal(..)
        | Statement::SetField { .. }
        | Statement::Loop(..)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::Further(_)
        | Statement::Stopped { .. }
        | Statement::Unwind { .. }
        | Statement::Dup(_)
        | Statement::Drop(_) => is_calm_branch(statement, late, began),
    });
    if label.is_some() {
        began.pop();
    }
    is_calm
}

/// The objects that these statements change. One that is read from the cell of a variable has a reference of its own from
/// there on, and with that, nobody could take an array out of it.
fn changed(statements: &[Statement]) -> BTreeSet<LocalId> {
    let changed = statements.iter().filter_map(|statement| {
        if let Statement::Let(_, value) = statement {
            ownership::changes_argument(value)
        } else {
            None
        }
    });
    changed.collect()
}

fn gives(statement: &Statement, locals: &BTreeSet<LocalId>) -> bool {
    matches!(statement, Statement::Let(local, _) if locals.contains(local))
}

/// A variable that gets another value has no other names any more.
fn forget_changed(names: &mut BTreeMap<LocalId, BTreeSet<LocalId>>, statement: &Statement) {
    if let Statement::Set(changed, _) | Statement::Declare(changed) = statement {
        names.remove(changed);
    }
    if let Statement::TrySet {
        changed, result, ..
    }
    | Statement::TryPush {
        changed, result, ..
    } = statement
    {
        names.remove(changed);
        names.remove(result);
    }
    for Block(inner) in blocks::inner_blocks(statement) {
        for statement in inner {
            forget_changed(names, statement);
        }
    }
}

fn can_come_first(statement: &Statement, late: &BTreeSet<LocalId>) -> bool {
    let is_known = blocks::locals_of(statement)
        .iter()
        .all(|local| !late.contains(local));
    match statement {
        Statement::Let(_, value) => is_known && is_read(value),
        Statement::If { .. } => {
            let inner = blocks::inner_blocks(statement).into_iter();
            is_known && inner.into_iter().all(|inner| only_fails(inner, late))
        }
        Statement::Set(..)
        | Statement::Declare(_)
        | Statement::SetGlobal(..)
        | Statement::Further(_)
        | Statement::SetField { .. }
        | Statement::TrySet { .. }
        | Statement::TryPush { .. }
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

/// Whether a value only looks at something, or is always the same.
fn is_read(value: &Value) -> bool {
    matches!(
        value,
        Value::Copy(_)
            | Value::Number(_)
            | Value::Absent
            | Value::Static(_)
            | Value::Compare { .. }
            | Value::Field(..)
            | Value::Element(..)
            | Value::Length(_)
            | Value::Tag(_)
            | Value::Types(_)
    )
}

/// Whether a statement only checks something: a branch that does nothing or panics.
pub(crate) fn only_checks(statement: &Statement) -> bool {
    let inner = blocks::inner_blocks(statement).into_iter();
    let nothing = BTreeSet::new();
    matches!(statement, Statement::If { .. })
        && inner.into_iter().all(|inner| only_fails(inner, &nothing))
}

/// Whether a branch does nothing, or panics.
fn only_fails(Block(statements): &Block, late: &BTreeSet<LocalId>) -> bool {
    statements.iter().all(|statement| {
        let fails = matches!(
            statement,
            Statement::Let(_, Value::Runtime(function, _)) if function.returns() == Returns::Panic
        );
        let named = blocks::locals_of(statement);
        fails && named.iter().all(|local| !late.contains(local))
    })
}
