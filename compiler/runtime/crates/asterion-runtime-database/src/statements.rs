//! `Query` of `std/database`: a statement and its values, which go to the database apart from its
//! text. A program puts it together from pieces, and it is written once, when it is sent.

use std::borrow::Cow;
use std::fmt::Write;
use std::iter;

use asterion_runtime_objects::objects;
use asterion_runtime_values::{arrays, text};

use crate::problems::Problem;
use crate::values::{self, Value};

/// A statement and its values.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    /// The text without what stands for the values.
    written: String,
    /// Where each value stands in it.
    places: Vec<usize>,
    /// The values, in order.
    pub values: Vec<Value>,
    /// The program gave no rows where the statement adds some, so it adds none.
    pub adds_nothing: bool,
}

/// What stands for the rows that an `insert` adds, if there are none.
const NO_ROWS: &str = "select where false";

/// What a list without items is after `not in`. `std/database/query` says the same.
const NOT_IN_NOTHING: &str = "`not in` without items finds nothing, because `null` stands for \
                              them: leave the condition out if there are none";

/// What is wrong with a statement of which Postgres takes no notice, and `SQLite` says that it was used wrongly.
const NOTHING: &str = "the statement is empty: there is nothing in it but white space and comments";

/// Whether `text` has no statement. A comment that does not end is one up to the end of the text.
fn says_nothing(text: &str) -> bool {
    let mut rest = text;
    loop {
        rest = rest.trim_start_matches(|one: char| one.is_whitespace() || one == ';');
        if let Some(comment) = rest.strip_prefix("--") {
            rest = comment.split_once('\n').map_or("", |(_, after)| after);
        } else if let Some(comment) = rest.strip_prefix("/*") {
            rest = comment.split_once("*/").map_or("", |(_, after)| after);
        } else {
            return rest.is_empty();
        }
    }
}

/// Whether a text ends with `not in (`.
fn ends_with_not_in(text: &str) -> bool {
    let before = text.trim_end().strip_suffix('(').unwrap_or("");
    let mut words = before.split_whitespace().rev();
    let mut is_next = |wanted: &str| {
        let word = words.next().unwrap_or("");
        // A bracket or a comma can stand before `not`.
        let word = word.rsplit(['(', ',', ')']).next().unwrap_or("");
        word.eq_ignore_ascii_case(wanted)
    };
    is_next("in") && is_next("not")
}

/// Whether what comes after these pieces is an item of a list after `not in`, as in `not in (0, `. A question
/// in its place, such as `not in (select ..`, has no such list.
fn is_in_not_in<'a>(pieces: impl DoubleEndedIterator<Item = &'a str>) -> bool {
    let mut quote = None;
    let mut closed = 0_usize;
    for (from_end, piece) in pieces.rev().enumerate() {
        for (at, sign) in piece.char_indices().rev() {
            match (quote, sign) {
                (Some(open), _) if open == sign => quote = None,
                (None, '\'' | '"') => quote = Some(sign),
                (None, ')') => closed += 1,
                (None, '(') if closed > 0 => closed -= 1,
                (None, '(') => {
                    let (before, list) = piece.split_at(at + 1);
                    let is_question = list
                        .split(|sign: char| !sign.is_alphanumeric() && sign != '_')
                        .any(|word| {
                            ["select", "values", "with"]
                                .iter()
                                .any(|own| word.eq_ignore_ascii_case(own))
                        });
                    return !is_question && ends_with_not_in(before);
                }
                (Some(_) | None, _) => {}
            }
        }
        // A list with a thousand items before this one is not one that a person wrote.
        if from_end > 1000 {
            return false;
        }
    }
    false
}

/// A query that is written: an object of the program, and how many of its parts are done.
struct Written {
    texts: u64,
    parts: u64,
    done: u64,
}

impl Written {
    fn begin(query: u64) -> Written {
        Written {
            texts: objects::field(query, 0),
            parts: objects::field(query, 1),
            done: 0,
        }
    }

    fn text(&self, position: u64) -> &str {
        if position < arrays::length(self.texts) {
            text::as_str(arrays::element(self.texts, position))
        } else {
            ""
        }
    }

    /// The next part, if there is one.
    fn next(&mut self) -> Option<u64> {
        if self.done >= arrays::length(self.parts) {
            return None;
        }
        let part = arrays::element(self.parts, self.done);
        self.done += 1;
        Some(part)
    }
}

impl Statement {
    /// A statement of its text and its values, which stand for `$1` and so on in it.
    #[must_use]
    pub fn new(pieces: &[&str], values: Vec<Value>) -> Statement {
        let mut statement = Statement {
            written: String::new(),
            places: Vec::new(),
            values,
            adds_nothing: false,
        };
        for (position, piece) in pieces.iter().enumerate() {
            if position > 0 {
                statement.places.push(statement.written.len());
            }
            statement.written.push_str(piece);
        }
        statement
    }

    /// The text between the values, with one piece more than there are values.
    fn pieces(&self) -> impl DoubleEndedIterator<Item = &str> {
        let starts = iter::once(0).chain(self.places.iter().copied());
        let ends = self.places.iter().copied();
        let ends = ends.chain(iter::once(self.written.len()));
        let ends: Vec<usize> = ends.collect();
        let starts: Vec<usize> = starts.collect();
        let pieces = starts.into_iter().zip(ends);
        pieces.map(|(start, end)| self.written.get(start..end).unwrap_or_default())
    }

    /// The statement in a `Query` of the program, whose pieces can be in each other as deep as the
    /// program made them.
    ///
    /// # Errors
    /// The query has a mistake that was seen when it was made.
    pub fn from_object(query: u64) -> Result<Statement, Problem> {
        let first = Written::begin(query);
        let mut statement = Statement::new(&[], Vec::new());
        statement.written.push_str(first.text(0));
        let mut open = vec![first];
        while let Some(query) = open.last_mut() {
            let Some(part) = query.next() else {
                open.pop();
                if let Some(around) = open.last() {
                    statement.written.push_str(around.text(around.done));
                }
                continue;
            };
            let after = query.text(query.done);
            match values::tag(part) {
                0 => {
                    let value = Value::from_object(objects::field(part, 0));
                    statement.values.push(value);
                    statement.places.push(statement.written.len());
                    statement.written.push_str(after);
                }
                1 => {
                    let piece = Written::begin(objects::field(part, 0));
                    statement.written.push_str(piece.text(0));
                    open.push(piece);
                }
                2 => return Err(Problem::BadValue(text::string(objects::field(part, 0)))),
                3 => {
                    statement.adds_nothing = true;
                    statement.written.push_str(NO_ROWS);
                    statement.written.push_str(after);
                }
                _ if is_in_not_in(statement.pieces()) => {
                    return Err(Problem::BadValue(NOT_IN_NOTHING.to_owned()));
                }
                _ => {
                    statement.written.push_str("null");
                    statement.written.push_str(after);
                }
            }
        }
        if statement.places.is_empty() && says_nothing(&statement.written) {
            return Err(Problem::BadValue(NOTHING.to_owned()));
        }
        Ok(statement)
    }

    /// Its text, with `mark` and 1 for its first value, as in `$1`.
    #[must_use]
    pub fn text(&self, mark: char) -> Cow<'_, str> {
        /// How long a mark and its number mostly are.
        const MARK: usize = 3;
        if self.places.is_empty() {
            return Cow::Borrowed(&self.written);
        }
        let mut text = String::with_capacity(self.written.len() + self.places.len() * MARK);
        let mut done = 0;
        for (number, place) in (1..).zip(&self.places) {
            text.push_str(self.written.get(done..*place).unwrap_or_default());
            // Writing to a `String` cannot fail.
            write!(text, "{mark}{number}").unwrap_or(());
            done = *place;
        }
        text.push_str(self.written.get(done..).unwrap_or_default());
        Cow::Owned(text)
    }
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::{text, values};

    use super::{Statement, ends_with_not_in, says_nothing};
    use crate::problems::Problem;
    use crate::values::Value;

    /// A `Query` of its texts and parts.
    fn query(texts: &[&str], parts: &[u64]) -> u64 {
        let texts: Vec<u64> = texts.iter().map(|piece| text::new(piece)).collect();
        let fields = [values::object_array(&texts), values::object_array(parts)];
        values::fields(0, &fields, 0b11)
    }

    fn value(number: i64) -> u64 {
        values::fields(0, &[Value::Whole(number).object()], 1)
    }

    fn piece(query: u64) -> u64 {
        values::fields(1, &[query], 1)
    }

    // [PRG-187]
    #[test]
    fn a_statement_without_anything_is_a_mistake() {
        for text in [
            "",
            " \n;; ",
            "-- nothing",
            "-- a\n/* b\n */ ; -- c",
            "/* open",
        ] {
            assert!(says_nothing(text), "{text}");
            let made = Statement::from_object(query(&[text], &[]));
            assert!(matches!(made, Err(Problem::BadValue(_))), "{text}");
        }
        for text in ["select 1", "-- a\nselect 1", "/* a */ select 1", "'--'"] {
            assert!(!says_nothing(text), "{text}");
        }
        assert!(Statement::from_object(query(&["", ""], &[value(1)])).is_ok());
    }

    // [PRG-215]
    #[test]
    fn a_query_is_written_from_pieces_in_each_other() {
        let inner = query(&["b = ", ""], &[value(2)]);
        let middle = query(&["(", ")"], &[piece(inner)]);
        let empty = query(&["now()"], &[]);
        let parts = [value(1), piece(middle), piece(empty), value(3)];
        let whole = query(&["a = ", " and ", " or c < ", " limit ", ";"], &parts);
        let statement = Statement::from_object(whole).unwrap();
        assert_eq!(
            statement.text('$'),
            "a = $1 and (b = $2) or c < now() limit $3;"
        );
        let numbers = [1, 2, 3].map(Value::Whole).to_vec();
        assert_eq!(statement.values, numbers);
        objects::release(whole);
    }

    // [PRG-215]
    #[test]
    fn a_query_can_be_as_deep_as_a_loop_makes_it() {
        let mut deep = query(&["0"], &[]);
        for number in 0..100_000 {
            deep = query(&["", " + ", ""], &[piece(deep), value(number)]);
        }
        let statement = Statement::from_object(deep).unwrap();
        assert_eq!(statement.values.len(), 100_000);
        assert!(statement.text('$').ends_with(" + $99999 + $100000"));
        objects::release(deep);
    }

    // [PRG-215]
    #[test]
    fn a_list_without_items_is_null_but_not_after_not_in() {
        assert!(ends_with_not_in("where (id\n NOT  in ("));
        assert!(ends_with_not_in("where (not in( "));
        assert!(!ends_with_not_in("where not id in ("));
        assert!(!ends_with_not_in("not in"));
        let nothing = || values::fields(4, &[], 0);
        let made = query(&["a in (", ")"], &[nothing()]);
        let statement = Statement::from_object(made).unwrap();
        assert_eq!(statement.text('$'), "a in (null)");
        objects::release(made);
        let made = query(&["a not in (", ")"], &[nothing()]);
        assert!(Statement::from_object(made).is_err());
        objects::release(made);
        for (first, is_wrong) in [
            ("a not in (0, ", true),
            ("a not in ('(', f(1, 2), ", true),
            ("a not in (select b from c where d = ", false),
            ("a not in (select b from c where d in (", false),
            ("f(a not in (1), ", false),
        ] {
            let made = query(&[first, ", ", ")"], &[value(7), nothing()]);
            assert_eq!(Statement::from_object(made).is_err(), is_wrong, "{first}");
            objects::release(made);
        }
    }

    // [PRG-215], [PRG-219]
    #[test]
    fn a_mistake_in_a_query_is_a_failure_and_no_rows_are_said() {
        let wrong = values::fields(2, &[text::new("too many")], 1);
        let made = query(&["a ", ""], &[wrong]);
        let problem = Problem::BadValue("too many".to_owned());
        assert_eq!(Statement::from_object(made), Err(problem));
        objects::release(made);
        let none = values::fields(3, &[], 0);
        let made = query(&["insert into a ", " on conflict do nothing"], &[none]);
        let statement = Statement::from_object(made).unwrap();
        assert!(statement.adds_nothing);
        assert_eq!(
            statement.text('?'),
            "insert into a select where false on conflict do nothing"
        );
        objects::release(made);
    }
}
