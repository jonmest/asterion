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

use std::collections::{BTreeMap, BTreeSet};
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
    /// Whether the array is used again after the reading loop, so it stays.
    pub(super) kept: bool,
}

/// The one place where a loop adds an element.
#[derive(Debug, Clone)]
pub(super) struct Added {
    /// The words of the new element.
    pub(super) items: Vec<LocalId>,
    /// Whether the round ends right after it.
    pub(super) is_last: bool,
    /// How many loops are around it.
    pub(super) loops: usize,
}

/// How a loop reads an array.
#[derive(Debug)]
pub(super) struct Reader {
    pub(super) counted: Counted,
    /// The locals that get a word of an element, and which word of it they get.
    pub(super) items: BTreeMap<LocalId, usize>,
    /// The locals that only say which element is next. Empty if somebody needs the position for something else.
    pub(super) counting: BTreeSet<LocalId>,
}

/// The first array of a block whose statements begin at `start`, if it need not be there.
pub(super) fn find(code: &[Statement], start: usize, fixed: &Fixed<'_>) -> Option<Stage> {
    find_stage(code, start, fixed, false)
}

/// An array that is used again after the loop that reads it, so that loop runs beside the one that fills it.
pub(super) fn find_kept(code: &[Statement], start: usize, fixed: &Fixed<'_>) -> Option<Stage> {
    find_stage(code, start, fixed, true)
}

fn find_stage(code: &[Statement], start: usize, fixed: &Fixed<'_>, kept: bool) -> Option<Stage> {
    let array = fixed.empty_array(code, start)?;
    only_first(code, start).then_some(())?;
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
            let (later, end_later) = if kept {
                after_mentions(code, at, &same, end)?
            } else {
                (0, 0)
            };
            let is_only_read = all == known + later && mentions(code, end) == 2 + end_later;
            let keeps_read = !kept || later > 0 || end_later > 0;
            return (is_length && is_only_read && keeps_read).then_some(Stage {
                array,
                start,
                filling,
                added,
                reading: at,
                reader,
                gone,
                kept,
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
        let here = if let Some(items) = pushed(statements.get(at..at + 2), array) {
            Some(Added {
                items,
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
pub(super) fn pushed(pair: Option<&[Statement]>, array: LocalId) -> Option<Vec<LocalId>> {
    let [
        Statement::Let(longer, Value::Runtime(function, arguments)),
        Statement::Set(set, from),
    ] = pair?
    else {
        return None;
    };
    if *set != array || from != longer {
        return None;
    }
    if matches!(function, RuntimeFunction::ArrayPushOwned) {
        let [old, item, _] = arguments.as_slice() else {
            return None;
        };
        return (*old == array && *item != array).then(|| vec![*item]);
    }
    if matches!(function, RuntimeFunction::ArrayPushOwnedWide) {
        let [old, first, second] = arguments.as_slice() else {
            return None;
        };
        return (*old == array && *first != array && *second != array)
            .then(|| vec![*first, *second]);
    }
    None
}

/// What a loop that reads an array remembers while its body is walked.
struct ReadState<'sets> {
    same: &'sets BTreeSet<LocalId>,
    at: LocalId,
    goes_on: usize,
    positions: &'sets BTreeSet<LocalId>,
    items: BTreeMap<LocalId, usize>,
}

impl ReadState<'_> {
    /// How many times the statement reads the array at the current position, and the word of the
    /// element that it gives its local, if it reads one.
    fn read(&mut self, statement: &Statement, place: usize) -> Option<usize> {
        let Statement::Let(local, value) = statement else {
            return Some(0);
        };
        let (position, word) = if let Value::Element(from, position) = value
            && self.same.contains(from)
        {
            (*position, 0)
        } else if let Value::ElementWide {
            array: from,
            position,
            words,
            word,
        } = value
            && self.same.contains(from)
        {
            if *words != 2 {
                return None;
            }
            (*position, usize::from(*word))
        } else {
            return Some(0);
        };
        let is_direct = position == self.at;
        if !self.positions.contains(&position) || is_direct && place >= self.goes_on {
            return None;
        }
        self.items.insert(*local, word);
        Some(usize::from(is_direct))
    }
}

/// Whether the empty array's local is only named where it is made and where it is copied.
fn only_first(code: &[Statement], start: usize) -> bool {
    matches!(code.get(start), Some(Statement::Let(empty, _)) if mentions(code, *empty) == 2)
}

/// How often the array and the end of its reading loop are named after that loop. `None` if there is no
/// loop or no code after it.
fn after_mentions(
    code: &[Statement],
    reading: usize,
    same: &BTreeSet<LocalId>,
    end: LocalId,
) -> Option<(usize, usize)> {
    let after = code.get(reading + 1..)?;
    let same = same.iter().map(|local| mentions(after, *local)).sum();
    Some((same, mentions(after, end)))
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
        let mut read = ReadState {
            same,
            at,
            goes_on: counted.goes_on,
            positions: &positions,
            items: BTreeMap::new(),
        };
        let mut read_directly = 0;
        let mut left: Vec<(usize, &Statement)> = (0..).zip(body).collect();
        while let Some((place, statement)) = left.pop() {
            read_directly += read.read(statement, place)?;
            for Block(inner) in blocks::inner_blocks(statement) {
                left.extend(inner.iter().map(|statement| (place, statement)));
            }
        }
        let items = read.items;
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
