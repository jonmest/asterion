//! Finds the `Reusable` checks and the cell objects of a function (ARC-14, ARC-19).

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::{Block, Function, LocalId, Statement};

/// A reuse check of an object with this shape and these fields.
#[derive(Debug, Clone)]
pub(crate) struct Guard {
    /// The old object.
    pub(crate) object: LocalId,
    /// The fields of the new object.
    pub(crate) fields: Vec<LocalId>,
}

/// The reuse checks and cells of a function.
pub(crate) struct Guards {
    /// The condition local of each `Let` of a `Reusable` check.
    pub(crate) conditions: BTreeMap<LocalId, Guard>,
    /// The locals that hold cells, whose one field may change at any time.
    pub(crate) cells: BTreeSet<LocalId>,
}

/// Finds the reuse checks and the cells of a function.
pub(crate) fn scan(function: &Function) -> Guards {
    let names: BTreeMap<LocalId, String> = function
        .locals
        .iter()
        .enumerate()
        .filter_map(|(position, local)| {
            Some((LocalId(u32::try_from(position).ok()?), local.name.clone()))
        })
        .collect();
    let mut conditions = BTreeMap::new();
    let mut cells = BTreeSet::new();
    let mut set_targets = BTreeSet::new();
    scan_block(
        &function.body,
        &names,
        &mut conditions,
        &mut cells,
        &mut set_targets,
    );
    for target in set_targets {
        conditions.remove(&target);
    }
    Guards { conditions, cells }
}

fn scan_block(
    Block(statements): &Block,
    names: &BTreeMap<LocalId, String>,
    conditions: &mut BTreeMap<LocalId, Guard>,
    cells: &mut BTreeSet<LocalId>,
    set_targets: &mut BTreeSet<LocalId>,
) {
    for statement in statements {
        if let Statement::Let(local, Value::Reusable { object, fields, .. }) = statement {
            conditions.insert(
                *local,
                Guard {
                    object: *object,
                    fields: fields.clone(),
                },
            );
        }
        if let Statement::Let(local, value) = statement
            && is_cell(names, *local, value)
        {
            cells.insert(*local);
        }
        if let Statement::Set(local, _) = statement {
            set_targets.insert(*local);
        }
        for inner in blocks::inner_blocks(statement) {
            scan_block(inner, names, conditions, cells, set_targets);
        }
    }
}

/// Whether a `Let` makes a cell.
fn is_cell(names: &BTreeMap<LocalId, String>, local: LocalId, value: &Value) -> bool {
    let name = names.get(&local).map(String::as_str);
    if name != Some("cell") {
        return false;
    }
    match value {
        Value::New { tag: 0, fields } if fields.len() == 1 => true,
        Value::Field(base, _) => names.get(base).map(String::as_str) == Some("closure"),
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
        | Value::Reusable { .. }
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::Types(_)
        | Value::Token(_) => false,
    }
}
