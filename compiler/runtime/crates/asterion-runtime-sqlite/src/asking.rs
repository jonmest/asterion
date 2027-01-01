//! Statements with their values, whose rows come all at once or in parts, and many rows for a table.

use std::mem::ManuallyDrop;
use std::sync::Arc;

use asterion_runtime_database::{Added, Answer, Column, MOST_BYTES, Problem, Statement, Value};
use rusqlite::{Connection, Error, Rows};

use crate::failures;
use crate::problems;
use crate::settings::Settings;
use crate::tables;
use crate::values;

/// How many values one statement can have.
const MOST_VALUES: usize = 32_766;

/// How many rows are in the first part, and about how many bytes in the largest one.
const FIRST: usize = 100;
const PART: usize = 1024 * 1024;

/// Refuses a statement that would end the transaction around it, that would be cut, or that has too many values.
pub(crate) fn check(text: &str, statement: &Statement) -> Result<(), Problem> {
    let first = tables::first_word(text);
    if tables::is_one_of(first, &tables::ENDS) {
        let first = first.to_ascii_lowercase();
        return Err(problems::refused(&format!(
            "`{first}` cannot be sent as a statement: write `database.transaction {{ ... }}`, \
             which begins a transaction and ends it"
        )));
    }
    if let Some(what) = tables::of_one_connection(text) {
        return Err(problems::refused(&format!(
            "{what} cannot be sent as a statement: it would change only one of the connections of \
             the program"
        )));
    }
    if text.contains('\0') {
        return Err(Problem::BadValue(
            "the statement has a character with the number 0, where SQLite would stop reading it"
                .to_owned(),
        ));
    }
    let count = statement.values.len();
    if count > MOST_VALUES {
        return Err(Problem::BadValue(format!(
            "the statement has {count} values, and one statement of SQLite can have {MOST_VALUES}: \
             write `database.insert_all` to add any number of rows, or `Query.array` to send an \
             array as one value"
        )));
    }
    Ok(())
}

/// Gives a statement its values.
fn bind(
    prepared: &mut rusqlite::Statement<'_>,
    given: &[Value],
    failed: impl Fn(&Error) -> Problem,
) -> Result<(), Problem> {
    let places = prepared.parameter_count();
    let is_whole = (1..=places).all(|place| prepared.parameter_name(place).is_some());
    if !is_whole || places != given.len() {
        let places = (1..=places).filter(|place| prepared.parameter_name(*place).is_some());
        return Err(Problem::places(places.count(), given.len()));
    }
    for (position, value) in given.iter().enumerate() {
        let what = || format!("the value ${}", position + 1);
        let bound = prepared.raw_bind_parameter(position + 1, values::parameter(what, value)?);
        bound.map_err(|error| failed(&error))?;
    }
    Ok(())
}

/// Rows that were read, and about how many bytes they take.
struct Found {
    rows: Vec<Vec<Value>>,
    bytes: usize,
    /// There are no more after them.
    are_all: bool,
    kinds: values::Kinds,
}

/// Reads rows until there are no more, or until `is_enough` with their number and their bytes.
fn read(
    found: &mut Rows<'_>,
    width: usize,
    is_enough: impl Fn(usize, usize) -> bool,
) -> rusqlite::Result<Found> {
    let mut read = Found {
        rows: Vec::new(),
        bytes: 0,
        are_all: false,
        kinds: values::Kinds::new(width),
    };
    while !is_enough(read.rows.len(), read.bytes) {
        let Some(row) = found.next()? else {
            read.are_all = true;
            break;
        };
        let values = (0..width).map(|position| row.get_ref(position).map(values::read));
        let values: Vec<Value> = values.collect::<rusqlite::Result<_>>()?;
        for (position, value) in values.iter().enumerate() {
            read.bytes += value.size();
            read.kinds.note(position, value);
        }
        read.rows.push(values);
    }
    Ok(read)
}

fn answer(names: &[Arc<str>], rows: Vec<Vec<Value>>, kinds: values::Kinds) -> Answer {
    let columns = names.iter().enumerate().map(|(position, name)| Column {
        name: Arc::clone(name),
        kind: kinds.kind(position).into(),
    });
    Answer {
        count: u64::try_from(rows.len()).unwrap_or(u64::MAX),
        columns: columns.collect(),
        rows,
        ..Answer::default()
    }
}

/// Runs a statement and gives its whole answer.
pub(crate) fn asked(
    connection: &Connection,
    text: &str,
    statement: &Statement,
    settings: &Settings,
) -> Result<Answer, Problem> {
    asked_maybe(connection, text, statement, settings, false)
        .map(|answer| answer.unwrap_or_default())
}

/// Runs a statement that reads on a connection that only reads. Gives `None` if it would change
/// something, after looking at the one prepared statement.
pub(crate) fn asked_read(
    connection: &Connection,
    text: &str,
    statement: &Statement,
    settings: &Settings,
) -> Result<Option<Answer>, Problem> {
    asked_maybe(connection, text, statement, settings, true)
}

fn asked_maybe(
    connection: &Connection,
    text: &str,
    statement: &Statement,
    settings: &Settings,
    must_read: bool,
) -> Result<Option<Answer>, Problem> {
    let failed = |error: &Error| failures::explained(connection, error, settings);
    let mut prepared = connection
        .prepare_cached(text)
        .map_err(|error| failed(&error))?;
    if must_read && !prepared.readonly() {
        return Ok(None);
    }
    bind(&mut prepared, &statement.values, failed)?;
    let names: Vec<Arc<str>> = prepared.column_names().map(Arc::from).collect();
    if names.is_empty() {
        let before = connection.total_changes();
        let count = prepared.raw_execute().map_err(|error| failed(&error))?;
        // A statement that changes no rows leaves the number of the one before it.
        let has_changed = connection.total_changes() != before;
        return Ok(Some(Answer {
            count: if has_changed {
                u64::try_from(count).unwrap_or(u64::MAX)
            } else {
                0
            },
            ..Answer::default()
        }));
    }
    let mut found = prepared.raw_query();
    let read = read(&mut found, names.len(), |_, bytes| bytes > MOST_BYTES);
    let Found {
        rows, bytes, kinds, ..
    } = read.map_err(|error| failed(&error))?;
    if bytes > MOST_BYTES {
        return Err(Problem::TooLarge {
            most_bytes: MOST_BYTES,
            message: "the answer is too large".to_owned(),
        });
    }
    Ok(Some(answer(&names, rows, kinds)))
}

/// A statement whose rows come in parts.
pub(crate) struct Reading<'link> {
    prepared: rusqlite::Statement<'link>,
    names: Vec<Arc<str>>,
    /// How many rows the next part has at most.
    rows: usize,
    stage: Stage,
}

/// How far a statement is whose rows come in parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    New,
    Begun,
    Ended,
}

impl<'link> Reading<'link> {
    pub(crate) fn begin(
        connection: &'link Connection,
        statement: &Statement,
        settings: &Settings,
    ) -> Result<Reading<'link>, Problem> {
        let failed = |error: &Error| failures::explained(connection, error, settings);
        let text = statement.text('?');
        check(&text, statement)?;
        let mut prepared = connection.prepare(&text).map_err(|error| failed(&error))?;
        bind(&mut prepared, &statement.values, failed)?;
        let names = prepared.column_names().map(Arc::from).collect();
        Ok(Reading {
            stage: if statement.adds_nothing {
                Stage::Ended
            } else {
                Stage::New
            },
            prepared,
            names,
            rows: FIRST,
        })
    }

    /// The next rows. The first part is there even without a row, because it has the columns.
    pub(crate) fn next(
        &mut self,
        connection: &Connection,
        settings: &Settings,
    ) -> Result<Option<Answer>, Problem> {
        if self.stage == Stage::Ended {
            return Ok(None);
        }
        let (most, width) = (self.rows, self.names.len());
        self.rows = self.rows.saturating_mul(4);
        // Dropping it would begin the statement from its first row again. At the end, and after an
        // error, it does that itself.
        let mut found = ManuallyDrop::new(self.prepared.raw_query());
        let read = read(&mut found, width, |rows, bytes| {
            rows >= most || bytes >= PART
        });
        let read = read.map_err(|error| failures::explained(connection, &error, settings))?;
        let is_first = self.stage == Stage::New;
        // After its last row, the statement would begin with its first one again.
        self.stage = if read.are_all {
            Stage::Ended
        } else {
            Stage::Begun
        };
        if read.rows.is_empty() && !is_first {
            return Ok(None);
        }
        Ok(Some(answer(&self.names, read.rows, read.kinds)))
    }
}

/// Adds rows to a table with one statement for all of them. A failure names the row.
pub(crate) fn add(
    connection: &Connection,
    added: &Added,
    settings: &Settings,
) -> Result<(), Problem> {
    let failed = |error: &Error| failures::explained(connection, error, settings);
    let places: Vec<String> = (1..=added.columns.len())
        .map(|place| format!("?{place}"))
        .collect();
    let columns: Vec<String> = added.columns.iter().map(|name| quoted(name)).collect();
    let table: Vec<String> = added.table.split('.').map(quoted).collect();
    let text = format!(
        "insert into {} ({}) values ({})",
        table.join("."),
        columns.join(", "),
        places.join(", ")
    );
    let mut prepared = connection
        .prepare_cached(&text)
        .map_err(|error| failed(&error))?;
    for (number, row) in added.rows.iter().enumerate() {
        for (position, value) in row.iter().enumerate() {
            let name = added.columns.get(position).map_or("", String::as_str);
            let what = || format!("the value for `{name}` in row {}", number + 1);
            let bound = prepared.raw_bind_parameter(position + 1, values::parameter(what, value)?);
            bound.map_err(|error| failed(&error))?;
        }
        if let Err(error) = prepared.raw_execute() {
            let row = format!(", in row {} of {}", number + 1, added.rows.len());
            return Err(problems::with(failed(&error), &row));
        }
    }
    Ok(())
}

/// A name in quotes.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
