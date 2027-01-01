//! Many rows for one table, all or none, as fast as the server can take them: `copy`, or `insert`
//! where the server refuses `copy`, which are tables with rules for the rows that somebody can see,
//! and views.

use std::mem;
use std::sync::Arc;

use asterion_runtime_database::{Added, Answer, Problem, UNSUPPORTED, Value};

use super::ask::{self, Ask, Command};
use super::link::{Connection, Work};
use super::memory::{Known, Memory, Route};
use crate::problems::{self, Place, Stage, Trouble};
use crate::sql::{self, Manners};
use crate::value::Type;
use crate::value::encode;
use crate::wire::{Incoming, MOST_VALUES, ServerError, Unwritable};

/// How many bytes go in one message.
const PIECE: usize = 256 * 1024;

/// Whether a table does not take `copy`: one whose rows not everybody sees, or with rules that
/// change what an `insert` does, as a view has.
const IS_SLOW: &str = "select pg_catalog.row_security_active(c.oid) or c.relhasrules \
                       from pg_catalog.pg_class c where c.oid = $1::pg_catalog.regclass";

/// Rows for a table.
pub(crate) struct Copy<'work> {
    added: &'work Added,
    memory: &'work Memory,
    place: Place,
    /// `insert into .. values ($1, ..)` for one row.
    insert: String,
}

impl<'work> Copy<'work> {
    pub(crate) fn new(added: &'work Added, memory: &'work Memory, place: Place) -> Copy<'work> {
        Copy {
            added,
            memory,
            place,
            insert: insert(added, 1),
        }
    }

    /// The rows as an array of pieces, each a message. The failure of a value names its row.
    fn written(&self, places: &[Arc<Type>]) -> Result<Vec<String>, Problem> {
        let mut pieces = Vec::new();
        let mut piece = String::new();
        for (position, row) in self.added.rows.iter().enumerate() {
            if row.len() != places.len() {
                return Err(Problem::places(places.len(), row.len()));
            }
            for (column, (value, ty)) in row.iter().zip(places).enumerate() {
                if column > 0 {
                    piece.push('\t');
                }
                if *value == Value::Null {
                    piece.push_str("\\N");
                    continue;
                }
                let text = encode::text(value, ty)
                    .map_err(|unfit| unfit.of(&self.name_of(position, column)))?;
                escape(&text, &mut piece);
            }
            piece.push('\n');
            if piece.len() >= PIECE {
                pieces.push(mem::take(&mut piece));
            }
        }
        if !piece.is_empty() {
            pieces.push(piece);
        }
        Ok(pieces)
    }

    /// The name of a value for a message.
    fn name_of(&self, row: usize, column: usize) -> String {
        let name = self.added.columns.get(column).map_or("", String::as_str);
        format!("the value for `{name}` in row {}", row + 1)
    }

    /// The types of the columns, and whether the table does not take `copy`.
    async fn known(&self, connection: &mut Connection) -> Result<Arc<Known>, Trouble> {
        if let Some(known) = self.memory.statement(&self.insert) {
            return Ok(known);
        }
        self.asked(connection).await
    }

    /// The same, as the server says it now.
    async fn asked(&self, connection: &mut Connection) -> Result<Arc<Known>, Trouble> {
        sql::check_names(&self.insert).map_err(Trouble::Unsent)?;
        let table = Value::Text(quoted(&self.added.table).into());
        let mut is_slow = Ask {
            text: IS_SLOW,
            values: &[table],
            memory: self.memory,
        };
        let is_slow = is_slow.run(connection).await?;
        let insert = Ask {
            text: &self.insert,
            values: &[],
            memory: self.memory,
        };
        let described = insert.described(connection).await?;
        if !described.reparse {
            ask::finish(connection, self.memory).await?;
        }
        let known = Known {
            places: self.memory.types(&described.needs).unwrap_or_default(),
            route: if is_slow.rows.first().and_then(|row| row.first()) == Some(&Value::Flag(true)) {
                Route::Insert
            } else {
                Route::Copy
            },
            manners: Manners::Clean,
        };
        self.memory.remember(&self.insert, known.clone());
        connection.stage = Stage::Asked;
        Ok(Arc::new(known))
    }

    /// Sends all rows with `copy`.
    async fn copy(&self, connection: &mut Connection, pieces: Vec<String>) -> Result<(), Trouble> {
        let command = format!("copy {} from stdin", target(self.added));
        let mut statement = connection.statement();
        let written = statement
            .parse(&command)
            .and_then(|()| statement.bind("", &[], &[]))
            .and_then(|()| statement.execute("", 0));
        if let Err(Unwritable) = written {
            connection.out().clear();
            let message = "the name of a table or a column has a character with the number 0";
            return Err(Trouble::Unsent(Problem::BadValue(message.to_owned())));
        }
        connection.stage = Stage::Running;
        connection.statement().flush();
        connection.send().await?;
        let refused = match connection.next().await? {
            Incoming::WantsRows => self.send_rows(connection, pieces).await?,
            Incoming::Failed(error) => Some(error),
            Incoming::Asks(_)
            | Incoming::Key { .. }
            | Incoming::Setting { .. }
            | Incoming::Places(_)
            | Incoming::Columns(_)
            | Incoming::NoColumns
            | Incoming::Row(_)
            | Incoming::Paused
            | Incoming::Completed(_)
            | Incoming::Notified(_)
            | Incoming::Ready(_)
            | Incoming::Nothing => return Err(connection.foreign()),
        };
        // After a failure, the server ignores everything until it gets this.
        let ended = ask::finish(connection, self.memory).await;
        match (refused, ended) {
            (Some(error), Ok(())) | (_, Err(Trouble::Refused(error))) => {
                Err(Trouble::Refused(self.in_row(error)))
            }
            (_, ended) => ended,
        }
    }

    /// Sends the rows until their end or until the server refuses one.
    async fn send_rows(
        &self,
        connection: &mut Connection,
        pieces: Vec<String>,
    ) -> Result<Option<Box<ServerError>>, Trouble> {
        for piece in pieces {
            if connection.statement().rows(piece.as_bytes()).is_err() {
                return Err(connection.foreign());
            }
            connection.send().await?;
            match connection.take()? {
                None => {}
                Some(Incoming::Failed(error)) => return Ok(Some(error)),
                Some(_) => return Err(connection.foreign()),
            }
        }
        connection.statement().end_rows();
        Ok(None)
    }

    /// A failure of the server that says which row it was, and does not show its values.
    fn in_row(&self, mut error: Box<ServerError>) -> Box<ServerError> {
        // The server counts the lines, as in `COPY orders, line 2, column id: "x"`.
        let context = error.context.take().unwrap_or_default();
        let after = context.split_once(", ").map_or("", |(_, after)| after);
        let mut digits = after.split(|character: char| !character.is_ascii_digit());
        let line = digits.find_map(|digits| digits.parse::<usize>().ok());
        let row = line.and_then(|line| self.added.rows.get(line.checked_sub(1)?));
        if let (Some(line), Some(row)) = (line, row) {
            let message = problems::without_values(&error.message, row);
            error.message = format!("{message}, in row {line} of {}", self.added.rows.len());
        }
        error
    }

    /// Sends all rows as statements with as many values as one can have.
    async fn insert(&self, connection: &mut Connection) -> Result<(), Trouble> {
        let width = self.added.columns.len().max(1);
        for rows in self.added.rows.chunks((MOST_VALUES / width).max(1)) {
            let part = Added {
                table: self.added.table.clone(),
                columns: self.added.columns.clone(),
                rows: Vec::new(),
            };
            let text = insert(&part, rows.len());
            let values: Vec<Value> = rows.iter().flatten().cloned().collect();
            let mut ask = Ask {
                text: &text,
                values: &values,
                memory: self.memory,
            };
            let done: Result<Answer, Trouble> = ask.run(connection).await;
            done.map_err(|trouble| match trouble {
                Trouble::Refused(mut error) => {
                    error.message = problems::without_values(&error.message, &values);
                    Trouble::Refused(error)
                }
                Trouble::Unsent(_) | Trouble::Gone(_) | Trouble::TooLarge(_) => trouble,
            })?;
        }
        Ok(())
    }

    /// The same as one transaction, if there is none around it.
    async fn insert_all(&self, connection: &mut Connection) -> Result<(), Trouble> {
        if self.place == Place::Inside {
            return self.insert(connection).await;
        }
        self.command(connection, "begin").await?;
        let end = match self.insert(connection).await {
            Ok(()) => return self.command(connection, "commit").await,
            Err(trouble) => trouble,
        };
        connection.start();
        if !matches!(end, Trouble::Gone(_)) {
            self.command(connection, "rollback").await?;
        }
        Err(end)
    }

    async fn command(&self, connection: &mut Connection, text: &str) -> Result<(), Trouble> {
        let mut command = Command {
            text,
            memory: self.memory,
        };
        let done = command.run(connection).await;
        connection.start();
        // What was lost before the commit was sent is not kept.
        if text == "commit" {
            connection.stage = Stage::Done;
        }
        done
    }
}

impl Work for Copy<'_> {
    type Output = ();

    async fn run(&mut self, connection: &mut Connection) -> Result<(), Trouble> {
        connection.settle(self.memory).await?;
        if self.added.rows.is_empty() {
            return Ok(());
        }
        if self.added.columns.is_empty() {
            let message = "rows without a column cannot be added to a table";
            return Err(Trouble::Unsent(Problem::BadValue(message.to_owned())));
        }
        let mut known = self.known(connection).await?;
        let mut written = self.written(&known.places);
        if written.is_err() {
            // The table can be another one than the one that was remembered.
            known = self.asked(connection).await?;
            written = self.written(&known.places);
        }
        let pieces = written.map_err(Trouble::Unsent)?;
        if known.route == Route::Insert {
            return self.insert_all(connection).await;
        }
        connection.start();
        let done = self.copy(connection, pieces).await;
        if let Err(Trouble::Refused(error)) = &done {
            self.memory.forget(&self.insert);
            // Somebody has given the table rules since it was asked for.
            if error.code == UNSUPPORTED && self.place == Place::Alone {
                connection.start();
                if self.asked(connection).await?.route == Route::Insert {
                    return self.insert_all(connection).await;
                }
            }
        }
        done
    }

    fn text(&self) -> &str {
        &self.insert
    }
}

/// A name in quotes. A dot stands between a schema and a table.
fn quoted(name: &str) -> String {
    let parts = name.split('.').map(quoted_part);
    parts.collect::<Vec<_>>().join(".")
}

fn quoted_part(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// `"orders" ("id", "customer")`.
fn target(added: &Added) -> String {
    let columns = added.columns.iter().map(|column| quoted_part(column));
    let columns: Vec<String> = columns.collect();
    format!("{} ({})", quoted(&added.table), columns.join(", "))
}

/// The statement that adds this many rows.
fn insert(added: &Added, rows: usize) -> String {
    let width = added.columns.len();
    let row = |row: usize| {
        let places = (1..=width).map(|place| format!("${}", row * width + place));
        format!("({})", places.collect::<Vec<_>>().join(", "))
    };
    let rows: Vec<String> = (0..rows).map(row).collect();
    format!("insert into {} values {}", target(added), rows.join(", "))
}

/// Writes a text so that no character of it ends the value or the row.
fn escape(text: &str, out: &mut String) {
    let mut start = 0;
    for (position, byte) in text.bytes().enumerate() {
        let escaped = match byte {
            b'\\' => "\\\\",
            b'\t' => "\\t",
            b'\n' => "\\n",
            b'\r' => "\\r",
            _ => continue,
        };
        out.push_str(text.get(start..position).unwrap_or_default());
        out.push_str(escaped);
        start = position + 1;
    }
    out.push_str(text.get(start..).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use asterion_runtime_database::{Added, Value};

    use super::{escape, insert};

    // [PRG-129]
    #[test]
    fn a_name_of_a_table_cannot_become_a_statement() {
        let added = Added {
            table: "shop.or\"ders".into(),
            columns: vec!["a".into(), "b); drop".into()],
            rows: vec![vec![Value::Null, Value::Null]],
        };
        assert_eq!(
            insert(&added, 2),
            "insert into \"shop\".\"or\"\"ders\" (\"a\", \"b); drop\") values ($1, $2), ($3, $4)"
        );
        let mut out = String::new();
        escape("a\tb\\N\r\n", &mut out);
        assert_eq!(out, "a\\tb\\\\N\\r\\n");
    }

    // [PRG-129]
    #[test]
    fn other_text_stays_whole_when_it_is_escaped() {
        let mut out = String::new();
        escape("é\tü\\ß\n", &mut out);
        assert_eq!(out, "é\\tü\\\\ß\\n");
    }
}
