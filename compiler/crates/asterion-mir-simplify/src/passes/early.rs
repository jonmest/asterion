//! Reads all fields of an object at once, before something takes one of them over.
//!
//! ```text
//! { ..bag, items: bag.items.push(item), count: bag.count + 1 }
//! ```
//!
//! In the order of the code, `bag` is still needed for `count` while the array changes, and so the array has two
//! owners. Reading a field changes nothing and cannot fail, so it can come first. Then nobody needs `bag` any more.

use std::collections::BTreeMap;
use std::{mem, slice};

use asterion_mir::ownership;
use asterion_mir::{Block, Function, Holds, LabelId, LocalId, Statement, Value};
use asterion_mir::{blocks, change};

use crate::fresh;
use crate::uses::Uses;

/// Changes a function.
pub(crate) fn read_first(function: &mut Function) {
    let cells = function
        .locals
        .iter()
        .map(|local| local.holds == Holds::Cell);
    let reader = Reader {
        cells: cells.collect(),
        uses: Uses::of(function),
    };
    let body = mem::take(&mut function.body);
    function.body = reader.block(body);
}

struct Reader {
    uses: Uses,
    /// Whether each local holds a cell.
    cells: Vec<bool>,
}

impl Reader {
    fn block(&self, Block(statements): Block) -> Block {
        let mut output: Vec<Statement> = Vec::new();
        // The place after the last read of each object, where the next one can stand.
        let mut places: BTreeMap<LocalId, usize> = BTreeMap::new();
        // The place after the last statement that can take something over.
        let mut taken = 0;
        for mut statement in statements {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            if let Statement::Let(_, Value::Field(object, _)) = statement
                && self.is_value(object)
            {
                let end = output.len();
                let place = places.get(&object).copied();
                let place = place.filter(|place| *place < taken).unwrap_or(end);
                output.insert(place, statement);
                for other in places.values_mut() {
                    *other += usize::from(*other > place);
                }
                taken += usize::from(place < taken);
                places.insert(object, place + 1);
                continue;
            }
            if leaves(&statement) {
                places.clear();
            }
            let is_owner = takes(&statement);
            output.push(statement);
            if is_owner {
                taken = output.len();
            }
        }
        Block(output)
    }

    /// Whether a local holds one object that never changes.
    fn is_value(&self, local: LocalId) -> bool {
        let position = usize::try_from(local.0).ok();
        let is_cell = position.and_then(|position| self.cells.get(position));
        self.uses.is_fixed(local) && is_cell == Some(&false)
    }
}

/// Whether a statement can take a value over.
fn takes(statement: &Statement) -> bool {
    if let Statement::Let(_, value) = statement {
        let calls = matches!(value, Value::Call(..) | Value::CallClosure(..));
        return calls || !ownership::taken_over(value).is_empty();
    }
    let changes = matches!(statement, Statement::Set(..) | Statement::SetField { .. });
    changes || !blocks::inner_blocks(statement).is_empty()
}

/// Whether some way through a branch leaves the block that it is in: then more is known after it about the variant
/// of an object, and so which fields it has. A call that is stopped says nothing about that.
fn leaves(statement: &Statement) -> bool {
    if blocks::inner_blocks(statement).is_empty() || matches!(statement, Statement::Stopped { .. })
    {
        return false;
    }
    let found = fresh::defined_in(slice::from_ref(statement));
    let is_outside = |label: &LabelId| !found.labels.contains(label);
    found.ends || found.left.iter().any(is_outside)
}
