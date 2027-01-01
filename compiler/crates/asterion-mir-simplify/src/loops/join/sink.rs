//! Moves an array and the loop that fills it into the block that reads it.
//!
//! `find` leaves its loop with a result, so its code is in a block with a label. The block begins right after the array is
//! there, so the array can begin in it just as well. Then both loops are in the same block, where `region.rs` looks for
//! them:
//!
//! ```text
//! empty = array []                     declare found
//! array = copy empty                   block '1 {
//! loop '0 { .. push(array, ..) .. }      empty = array []
//! declare found                          array = copy empty
//! block '1 {                             loop '0 { .. push(array, ..) .. }
//!   loop '2 { .. element array .. }      loop '2 { .. element array .. }
//!   ..                                   ..
//! }                                    }
//! ```

use std::slice;

use asterion_mir::{Block, LocalId, Statement, Static, Value};

use crate::loops::counted::{self, START};
use crate::loops::join::region;
use crate::loops::join::scan::Scan;
use crate::loops::join::stage;

/// Changes a block, for each of its arrays that only a block after it reads.
pub(super) fn sink(code: &mut Vec<Statement>, statics: &[Static]) {
    let mut start = 0;
    while start < code.len() {
        if let Some(array) = counted::empty_array(code, start, statics)
            && let Some(sunk) = sunk(code, start, array)
        {
            *code = sunk;
        } else {
            start += 1;
        }
    }
}

fn sunk(code: &[Statement], start: usize, array: LocalId) -> Option<Vec<Statement>> {
    let names = |at: usize| {
        code.get(at..=at)
            .is_some_and(|statement| stage::mentions(statement, array) > 0)
    };
    let filling = (start + START..code.len()).find(|at| names(*at))?;
    if !matches!(code.get(filling), Some(Statement::Loop(..))) {
        return None;
    }
    let mut same = vec![array];
    let mut moved: Vec<Statement> = code.get(start..start + START)?.to_vec();
    moved.push(code.get(filling)?.clone());
    let mut stays: Vec<Statement> = code.get(start + START..filling)?.to_vec();
    let mut between = Vec::new();
    for (at, statement) in code.iter().enumerate().skip(filling + 1) {
        if let Statement::Let(local, Value::Copy(from)) = statement
            && same.contains(from)
        {
            same.push(*local);
            moved.push(statement.clone());
            continue;
        }
        let here = slice::from_ref(statement);
        if same.iter().all(|local| stage::mentions(here, *local) == 0) {
            between.push(statement.clone());
            continue;
        }
        let Statement::Labeled(label, Block(body)) = statement else {
            return None;
        };
        let after = code.get(at + 1..)?;
        let is_read_after = same.iter().any(|local| stage::mentions(after, *local) > 0);
        if is_read_after || !can_come_first(&between, code.get(filling)?) {
            return None;
        }
        moved.extend(body.iter().cloned());
        let mut sunk = code.get(..start)?.to_vec();
        sunk.append(&mut stays);
        sunk.append(&mut between);
        sunk.push(Statement::Labeled(*label, Block(moved)));
        sunk.extend(after.iter().cloned());
        return Some(sunk);
    }
    None
}

/// Whether statements can run before a loop that comes before them.
fn can_come_first(statements: &[Statement], filling: &Statement) -> bool {
    let [first, others] = [slice::from_ref(filling), statements].map(Scan::of);
    region::can_move(statements) && first.is_apart_from(&others)
}
