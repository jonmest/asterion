//! Where the calls of the program are in the JavaScript, so that a panic can list those that have
//! not ended with their places in the code of the program (MODE-42).
//!
//! While code is written, a mark stands before the `(` of each call that has a place, and before
//! each value in a text, which can get too long there. At the end,
//! the marks are taken out, and a table for `$.calls` says at which line and column each one was.
//! The table is text, which costs nothing before a panic reads it. Calls of the standard library
//! have no mark, and neither have those that only JavaScript needs, so they are not listed.

use std::cell::RefCell;
use std::hash::Hash;

use asterion_core::{Listed, Place};
use asterion_span::UnorderedMap;

use crate::values;

/// What a mark starts and ends with. No JavaScript that is written here contains them: text of the
/// program has escapes for them.
const START: char = '\u{1}';
const END: char = '\u{2}';

/// The digits of the numbers in the table. Each has five bits of the number, the lowest first, and
/// one that says whether more follow.
const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The places of the calls that the code has marks for.
#[derive(Default)]
pub(crate) struct Marks {
    places: RefCell<Vec<Place>>,
}

impl Marks {
    /// The mark for a call at this place, to be written before its `(`.
    pub(crate) fn mark(&self, place: Option<Place>) -> String {
        let Some(place) = place else {
            return String::new();
        };
        let mut places = self.places.borrow_mut();
        places.push(place);
        format!("{START}{}{END}", places.len() - 1)
    }

    /// The code without its marks, and where they were.
    pub(crate) fn take_out(&self, code: &str) -> Marked {
        let places = self.places.borrow();
        let mut output = Text::default();
        let mut table = Table::default();
        let mut parts = code.split(START);
        output.add(parts.next().unwrap_or_default());
        for part in parts {
            let (number, after) = part.split_once(END).unwrap_or(("", part));
            let place = number.parse().ok();
            if let Some(place) = place.and_then(|number: usize| places.get(number)) {
                table.add_all(output.line, output.column_of_call(), place);
            }
            output.add(after);
        }
        Marked {
            code: output.code,
            table,
        }
    }
}

/// Code without its marks, and where they were.
pub(crate) struct Marked {
    pub(crate) code: String,
    table: Table,
}

impl Marked {
    /// The call that gives the table to the runtime. `line` is the line of the module that the code
    /// starts at.
    pub(crate) fn table(&self, line: usize) -> String {
        if self.table.calls.is_empty() {
            return String::new();
        }
        let files = self
            .table
            .files
            .names
            .iter()
            .map(|file| values::string(file));
        let files: Vec<_> = files.collect();
        let functions = self.table.functions.names.iter();
        let functions = functions.map(|(name, file)| format!("{}, {file}", values::string(name)));
        let functions: Vec<_> = functions.collect();
        format!(
            "$.calls({line}, [{}], [{}], \"{}\");\n",
            files.join(", "),
            functions.join(", "),
            self.table.calls
        )
    }
}

/// Code while the marks are taken out.
#[derive(Default)]
struct Text {
    code: String,
    /// How many lines came before the last one.
    line: usize,
    /// Where the last line starts.
    start: usize,
}

impl Text {
    fn add(&mut self, code: &str) {
        self.line += code.matches('\n').count();
        if let Some(end) = code.rfind('\n') {
            self.start = self.code.len() + end + 1;
        }
        self.code.push_str(code);
    }

    /// The column that JavaScript gives for the call whose `(` comes next: that of the name before
    /// it, as `b` in `a.b(c)`, or that of the `(` itself if there is none, as in `a[b](c)`.
    fn column_of_call(&self) -> usize {
        let line = self.code.get(self.start..).unwrap_or_default();
        let is_name = |character: char| character.is_alphanumeric() || "_$".contains(character);
        line.trim_end_matches(is_name).encode_utf16().count() + 1
    }
}

/// The table for `$.calls`.
#[derive(Default)]
struct Table {
    files: Numbered<String>,
    /// The name of each function, and the number of its file.
    functions: Numbered<(String, usize)>,
    /// Four numbers for each call, in the order of the code: how many lines it is after the call
    /// before it, its column, or how many columns it is after that call if it is in the same line,
    /// the number of its function, and how many lines its place is after that of the call before it.
    /// If the first two are 0, it is the call that the code of the one before it is in the place of.
    calls: String,
    last: (usize, usize, u32),
}

impl Table {
    /// Adds a call, and then each one that its code is in the place of, which a panic lists as well.
    fn add_all(&mut self, line: usize, column: usize, place: &Place) {
        self.add(line, column, place);
        let mut place = place;
        while let Some(call) = &place.inside {
            place = &call.place;
            if call.listed == Listed::Yes {
                self.add(line, column, place);
            }
        }
    }

    fn add(&mut self, line: usize, column: usize, place: &Place) {
        let file = self.files.number(place.file.clone());
        let function = self.functions.number((place.function.clone(), file));
        let (last_line, last_column, last_place) = self.last;
        let before = if line == last_line { last_column } else { 0 };
        self.number(difference(line, last_line));
        self.number(difference(column, before));
        self.number(difference(function, 0));
        self.number(i64::from(place.line) - i64::from(last_place));
        self.last = (line, column, place.line);
    }

    /// Adds a number: its lowest bit says whether it is negative.
    fn number(&mut self, number: i64) {
        let mut left = (number.unsigned_abs() << 1) | u64::from(number < 0);
        loop {
            let more = if left > 31 { 32 } else { 0 };
            let digit = usize::try_from((left & 31) | more).unwrap_or_default();
            self.calls
                .extend(DIGITS.get(digit).copied().map(char::from));
            left >>= 5;
            if left == 0 {
                return;
            }
        }
    }
}

fn difference(number: usize, before: usize) -> i64 {
    let signed = |number| i64::try_from(number).unwrap_or_default();
    signed(number) - signed(before)
}

/// Names that are referred to by the order in which they came.
struct Numbered<T> {
    names: Vec<T>,
    known: UnorderedMap<T, usize>,
}

impl<T> Default for Numbered<T> {
    fn default() -> Self {
        Self {
            names: Vec::new(),
            known: UnorderedMap::default(),
        }
    }
}

impl<T: Clone + Eq + Hash> Numbered<T> {
    fn number(&mut self, name: T) -> usize {
        if let Some(number) = self.known.get(&name) {
            return *number;
        }
        let number = self.names.len();
        self.names.push(name.clone());
        self.known.insert(name, number);
        number
    }
}

#[cfg(test)]
mod tests {
    use asterion_core::Place;

    use super::Marks;

    // [MODE-42]
    #[test]
    fn the_table_has_the_column_that_javascript_gives_for_each_call() {
        let marks = Marks::default();
        let mark = |line| {
            marks.mark(Some(Place {
                function: "main".to_owned(),
                file: "src/main.ast".to_owned(),
                line,
                inside: None,
            }))
        };
        // The columns of `add`, of `(` after `]`, and of `$f` in the next line.
        let code = format!(
            "$.add{}(a[0]{}(1));\n  $f{}();\n",
            mark(3),
            mark(4),
            mark(20)
        );
        let marked = marks.take_out(&code);
        assert_eq!(marked.code, "$.add(a[0](1));\n  $f();\n");
        assert_eq!(
            marked.table(7),
            "$.calls(7, [\"src/main.ast\"], [\"main\", 0], \"AGAGAQACCGAgB\");\n"
        );
    }

    // [MODE-42]
    #[test]
    fn code_without_places_has_no_table() {
        let marks = Marks::default();
        let marked = marks.take_out(&format!("$f{}();\n", marks.mark(None)));
        assert_eq!(
            (marked.table(1), marked.code),
            (String::new(), "$f();\n".to_owned())
        );
    }
}
