//! The part of DWARF that says which line all code belongs to (`.debug_line`). Each function is a
//! part of its own.
//!
//! The code of the libraries is in one line of a file that does not exist, in which no statement
//! starts. So a step that comes back from the program into a library, as at the end of a function
//! that `map` called, goes on until it is in the program again. Without a line, it would end there.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::names::NamedFunction;

use super::bytes::Bytes;
use super::code::{Code, Does};
use crate::problem::{self, Made};

// The names in the standard are `DW_LNS_...` and `DW_LNE_...`.
const COPY: u8 = 1;
const ADVANCE_ADDRESS: u8 = 2;
const ADVANCE_LINE: u8 = 3;
const SET_FILE: u8 = 4;
const CHANGE_STATEMENT: u8 = 6;
const END_OF_PROLOGUE: u8 = 10;
const EXTENDED: u8 = 0;
const END: u8 = 1;
const SET_ADDRESS: u8 = 2;

/// How many operands each of the instructions 1 to 12 has.
const OPERANDS: [u8; 12] = [0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1];

/// The file that the code of the libraries is in.
pub(super) const LIBRARIES: &str = "the libraries";

/// The one row of code of the libraries.
pub(super) const IN_LIBRARIES: [Row; 1] = [Row {
    start: 0,
    line: 1,
    is_statement: false,
}];

/// The files of a program, whose numbers count from 1.
#[derive(Default)]
pub(super) struct Files<'program> {
    paths: Vec<&'program str>,
    known: BTreeMap<&'program str, u64>,
}

impl<'program> Files<'program> {
    /// The number of a file.
    pub(super) fn number(&mut self, path: &'program str) -> Made<u64> {
        if let Some(number) = self.known.get(path) {
            return Ok(*number);
        }
        self.paths.push(path);
        let number = u64::try_from(self.paths.len()).map_err(problem::too_large)?;
        self.known.insert(path, number);
        Ok(number)
    }
}

/// The table of the lines while it is written.
#[derive(Default)]
pub(super) struct Lines {
    program: Bytes,
}

/// Where a line starts in the code of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Row {
    pub(super) start: u32,
    pub(super) line: u32,
    /// Whether a breakpoint can be here, and a step can end here.
    pub(super) is_statement: bool,
}

impl Lines {
    /// Adds a function whose code starts at an address and has `size` bytes.
    pub(super) fn add(&mut self, address: u64, size: u64, file: u64, rows: &[Row]) {
        let program = &mut self.program;
        program.byte(EXTENDED);
        program.number(9);
        program.byte(SET_ADDRESS);
        program.long(address);
        program.byte(SET_FILE);
        program.number(file);
        // What a debugger starts each part with.
        let (mut at, mut line, mut is_statement) = (0, 1, true);
        for (position, row) in rows.iter().enumerate() {
            program.byte(ADVANCE_ADDRESS);
            program.number(u64::from(row.start.saturating_sub(at)));
            program.byte(ADVANCE_LINE);
            program.signed(i64::from(row.line) - i64::from(line));
            if row.is_statement != is_statement {
                program.byte(CHANGE_STATEMENT);
            }
            if position == 1 {
                program.byte(END_OF_PROLOGUE);
            }
            program.byte(COPY);
            (at, line, is_statement) = (row.start, row.line, row.is_statement);
        }
        program.byte(ADVANCE_ADDRESS);
        program.number(size.saturating_sub(u64::from(at)));
        program.byte(EXTENDED);
        program.number(1);
        program.byte(END);
    }

    /// The whole section.
    pub(super) fn finish(self, files: &Files<'_>) -> Made<Bytes> {
        let mut section = Bytes::default();
        let length = section.room()?;
        section.half(4);
        let header = section.room()?;
        // An instruction of a machine has at least one byte, and is one operation. A part starts
        // with code where a statement starts. The next two are for instructions that are not used.
        section.0.extend_from_slice(&[1, 1, 1, 0, 1]);
        section.byte(13);
        section.0.extend_from_slice(&OPERANDS);
        // No folders: all paths are whole.
        section.byte(0);
        for path in &files.paths {
            section.text(path);
            section.0.extend_from_slice(&[0, 0, 0]);
        }
        section.byte(0);
        section.fill_length(header)?;
        section.0.extend(self.program.0);
        section.fill_length(length)?;
        Ok(section)
    }
}

/// The lines of a function. The first row is its start, and the second one its first statement.
///
/// - A debugger stops at a line once for each scope that a statement of it is in. A loop counts at
///   the end of a round, where the variables of the round are there, but the line of the loop is
///   outside of them. So code inside of the scope of an earlier statement of its line starts none.
/// - Each further round of a loop starts a row, so that a step stops at the line of the loop again.
///   Where other code of that line comes later, no step stops.
/// - What the line of the function itself needs, such as the cells of its parameters, starts no
///   statement, unless all of the function is in that line.
/// - Code that starts no statement, as that which only cleans up, belongs to the row before it.
pub(super) fn rows(function: &NamedFunction, code: &Code) -> Vec<Row> {
    let row = |start, line| Row {
        start,
        line,
        is_statement: true,
    };
    let mut rows = vec![row(0, function.line)];
    let mut scopes: BTreeMap<u32, usize> = BTreeMap::new();
    let values = || {
        let values = code.parts.iter().filter(|part| part.does != Does::CleanUp);
        values.filter_map(|part| Some((part, part.line?)))
    };
    let is_one_line = values().all(|(_, line)| line == function.line);
    let mut loops = BTreeSet::new();
    for (part, line) in values() {
        if part.does == Does::StartRound {
            loops.insert(line);
        }
    }
    for (part, line) in values() {
        if line == function.line && !is_one_line {
            continue;
        }
        let is_round = part.does == Does::StartRound;
        let is_first = !scopes.contains_key(&line);
        let first = *scopes.entry(line).or_insert(part.scope);
        let is_inside = first != part.scope && code.is_inside(part.scope, first);
        let is_same = rows.len() > 1 && rows.last().is_some_and(|row| row.line == line);
        if !is_inside && (!is_same || is_round) {
            rows.push(Row {
                start: part.start,
                line,
                is_statement: is_first || is_round || !loops.contains(&line),
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use asterion_mir::names::NamedFunction;

    use super::{Row, rows};
    use crate::debug::code::{Code, CodePart, Does};
    use crate::debug::watch::Scope;

    /// Code in the function at line 1, whose parts have 4 bytes each: their lines, what they do, and
    /// their scopes. The scope 1 is inside of the scope 0.
    fn rows_of(parts: &[(u32, Does, usize)]) -> Vec<Row> {
        let function = NamedFunction {
            name: "f".to_owned(),
            path: "main.ast".to_owned(),
            line: 1,
            result: None,
            variables: Vec::new(),
        };
        let mut start = 0;
        let mut listed = Vec::new();
        for (line, does, scope) in parts.iter().copied() {
            listed.push(CodePart {
                start,
                end: start + 4,
                line: Some(line),
                does,
                scope,
            });
            start += 4;
        }
        let scope = |around| Scope {
            around,
            variable: None,
        };
        let code = Code {
            parts: listed,
            scopes: vec![scope(None), scope(Some(0))],
            offsets: BTreeMap::new(),
            frame: Vec::new(),
        };
        rows(&function, &code)
    }

    fn row(start: u32, line: u32) -> Row {
        Row {
            start,
            line,
            is_statement: true,
        }
    }

    /// A row at which no step stops.
    fn passed(start: u32, line: u32) -> Row {
        Row {
            is_statement: false,
            ..row(start, line)
        }
    }

    // [PRG-76]
    #[test]
    fn a_step_stops_once_at_each_line_and_not_where_code_only_cleans_up() {
        let parts = [
            (1, Does::Compute, 0),
            (2, Does::Compute, 0),
            (2, Does::Compute, 1),
            (1, Does::CleanUp, 0),
            (3, Does::Compute, 1),
            (1, Does::Compute, 0),
        ];
        let expected = [row(0, 1), row(4, 2), row(16, 3)];
        assert_eq!(rows_of(&parts), expected);
    }

    // [PRG-76]
    #[test]
    fn a_step_stops_at_the_line_of_a_loop_before_each_round() {
        let parts = [
            (2, Does::Compute, 0),
            // The code after the loop can be in the middle of it.
            (4, Does::Compute, 0),
            (2, Does::Compute, 0),
            (3, Does::Compute, 1),
            (2, Does::Compute, 1),
            (2, Does::StartRound, 0),
        ];
        let expected = [
            row(0, 1),
            row(0, 2),
            row(4, 4),
            passed(8, 2),
            row(12, 3),
            row(20, 2),
        ];
        assert_eq!(rows_of(&parts), expected);
    }

    // [PRG-76]
    #[test]
    fn a_function_in_one_line_has_a_place_to_stop() {
        let parts = [(1, Does::Compute, 0)];
        assert_eq!(rows_of(&parts), [row(0, 1), row(0, 1)]);
    }
}
