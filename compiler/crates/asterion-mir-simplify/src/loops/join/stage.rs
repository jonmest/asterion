//! Finds an array that one loop fills and the next one reads from its first element to its last.
//!
//! ```text
//! empty = array []                                 `start`
//! array = copy empty
//! loop '1 { .. longer = push(array, item) .. }     `filling`
//! same = copy array
//! end = length same
//! at = copy zero
//! loop '2 { .. item = element same[at] .. }        `reading`
//! ```

use std::collections::BTreeSet;
use std::slice;

use asterion_abi::RuntimeFunction;
use asterion_mir::blocks;
use asterion_mir::{Block, LocalId, Statement, Value};

use crate::loops::counted::{self, Counted, Fixed, Rounds, START};

/// An array that need not be there.
#[derive(Debug)]
pub(super) struct Stage {
    /// The variable with the array.
    pub(super) array: LocalId,
    /// Where the statements begin that make it empty.
    pub(super) start: usize,
    /// The statement that adds the elements.
    pub(super) filling: usize,
    pub(super) added: Added,
    /// The loop that reads them.
    pub(super) reading: usize,
    pub(super) reader: Reader,
    /// The statements between both that only the array needs.
    pub(super) gone: BTreeSet<usize>,
}

/// The one place where a loop adds an element.
#[derive(Debug, Clone, Copy)]
pub(super) struct Added {
    /// The new element.
    pub(super) item: LocalId,
    /// Whether the round ends right after it.
    pub(super) is_last: bool,
    /// How many loops are around it.
    pub(super) loops: usize,
}

/// How a loop reads an array.
#[derive(Debug)]
pub(super) struct Reader {
    pub(super) counted: Counted,
    /// The locals that get an element.
    pub(super) items: BTreeSet<LocalId>,
    /// The locals that only say which element is next. Empty if somebody needs the position for something else.
    pub(super) counting: BTreeSet<LocalId>,
}

/// The first array of a block whose statements begin at `start`, if it need not be there.
pub(super) fn find(code: &[Statement], start: usize, fixed: &Fixed<'_>) -> Option<Stage> {
    let array = counted::empty_array(code, start)?;
    let is_only_first =
        matches!(code.get(start), Some(Statement::Let(empty, _)) if mentions(code, *empty) == 2);
    if !is_only_first {
        return None;
    }
    let filling = (start + START..code.len()).find(|at| {
        let statement = code.get(*at);
        statement.is_some_and(|statement| mentions(slice::from_ref(statement), array) > 0)
    })?;
    let added = added(slice::from_ref(code.get(filling)?), array)?;
    let mut same = BTreeSet::from([array]);
    let mut lengths = BTreeSet::new();
    let mut gone = BTreeSet::new();
    for (at, statement) in code.iter().enumerate().skip(filling + 1) {
        if let Statement::Let(local, Value::Copy(from)) = statement
            && same.contains(from)
        {
            same.insert(*local);
            gone.insert(at);
        } else if let Statement::Let(local, Value::Length(from)) = statement
            && same.contains(from)
        {
            lengths.insert(*local);
            gone.insert(at);
        } else if matches!(statement, Statement::Loop(..)) {
            let counted = counted::counted(statement, fixed)?;
            let Rounds::UpTo { at: position, end } = counted.rounds else {
                return None;
            };
            let is_length = lengths.contains(&end) && lengths.len() == 1;
            let reading = Reading {
                code,
                between: code.get(filling + 1..at)?,
                statement,
                counted,
                at: position,
            };
            let reader = reading.reader(&same, fixed)?;
            // The start and the two statements that add name the variable three times.
            let known = 3 + 2 * (same.len() - 1) + lengths.len() + reader.items.len();
            let all: usize = same.iter().map(|local| mentions(code, *local)).sum();
            let is_only_read = all == known && mentions(code, end) == 2;
            return (is_length && is_only_read).then_some(Stage {
                array,
                start,
                filling,
                added,
                reading: at,
                reader,
                gone,
            });
        }
    }
    None
}

/// The place in some code where the array gets its elements, if there is only one.
pub(super) fn added(statements: &[Statement], array: LocalId) -> Option<Added> {
    let mut found = None;
    let last = statements.len().saturating_sub(1);
    for (at, statement) in statements.iter().enumerate() {
        let here = if let Some(item) = pushed(statements.get(at..at + 2), array) {
            Some(Added {
                item,
                is_last: at + 1 == last,
                loops: 0,
            })
        } else {
            inside(statement, array).map(|added| Added {
                is_last: added.is_last && at == last,
                ..added
            })
        };
        if here.is_some() && found.replace(here).is_some() {
            return None;
        }
    }
    found.flatten()
}

fn inside(statement: &Statement, array: LocalId) -> Option<Added> {
    let is_loop = matches!(statement, Statement::Loop(..));
    let mut found = None;
    for Block(inner) in blocks::inner_blocks(statement) {
        if let Some(added) = added(inner, array) {
            if found.is_some() {
                return None;
            }
            found = Some(Added {
                loops: added.loops + usize::from(is_loop),
                ..added
            });
        }
    }
    found
}

/// The element that two statements add to an array.
pub(super) fn pushed(pair: Option<&[Statement]>, array: LocalId) -> Option<LocalId> {
    let [
        Statement::Let(longer, Value::Runtime(RuntimeFunction::ArrayPushOwned, arguments)),
        Statement::Set(set, from),
    ] = pair?
    else {
        return None;
    };
    let [old, item, _] = arguments.as_slice() else {
        return None;
    };
    (*old == array && *set == array && from == longer && *item != array).then_some(*item)
}

/// How often some code names a local.
pub(super) fn mentions(statements: &[Statement], local: LocalId) -> usize {
    let mut count = 0;
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        let named = blocks::locals_of(statement).into_iter();
        count += named.filter(|named| *named == local).count();
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    count
}

/// A loop that may read an array which another one filled.
struct Reading<'code> {
    /// The block of both.
    code: &'code [Statement],
    /// The statements between them.
    between: &'code [Statement],
    statement: &'code Statement,
    counted: Counted,
    /// The variable that counts.
    at: LocalId,
}

impl Reading<'_> {
    /// How the loop reads the array in some locals. `None` if it does something else with it.
    fn reader(&self, same: &BTreeSet<LocalId>, fixed: &Fixed<'_>) -> Option<Reader> {
        let Self { counted, at, .. } = *self;
        let begins_at_zero = self.between.iter().any(|statement| {
            matches!(statement, Statement::Let(local, Value::Copy(first))
                if *local == at && fixed.is_number(*first, 0))
        });
        let Statement::Loop(_, Block(body)) = self.statement else {
            return None;
        };
        let before = body.get(..counted.goes_on)?;
        // The variable, and what has its value of this round.
        let mut positions = BTreeSet::from([at]);
        positions.extend(before.iter().filter_map(|statement| {
            if let Statement::Let(local, Value::Copy(from)) = statement
                && *from == at
            {
                Some(*local)
            } else {
                None
            }
        }));
        let mut items = BTreeSet::new();
        let mut read_directly = 0;
        let mut left: Vec<(bool, &Statement)> = (0..)
            .zip(body)
            .map(|(place, statement)| (place < counted.goes_on, statement))
            .collect();
        while let Some((is_before, statement)) = left.pop() {
            if let Statement::Let(local, Value::Element(from, position)) = statement
                && same.contains(from)
            {
                let is_direct = *position == at;
                if !positions.contains(position) || is_direct && !is_before {
                    return None;
                }
                read_directly += usize::from(is_direct);
                items.insert(*local);
            }
            for Block(inner) in blocks::inner_blocks(statement) {
                left.extend(inner.iter().map(|statement| (is_before, statement)));
            }
        }
        // The first value, the test, and the two statements that count name the variable four times.
        let copies = positions.len() - 1;
        let known = 4 + copies + read_directly;
        let of_copies = positions.iter().filter(|local| **local != at);
        let named: usize = of_copies.map(|local| mentions(body, *local)).sum();
        let only_counts =
            mentions(self.code, at) == known && named == copies + items.len() - read_directly;
        let counting = if only_counts {
            positions
        } else {
            BTreeSet::new()
        };
        begins_at_zero.then_some(Reader {
            counted,
            items,
            counting,
        })
    }
}
