//! An answer while it comes in.

use std::mem;
use std::sync::Arc;

use asterion_runtime_database::{Answer, Column, MOST_BYTES, Value};
use fallible_iterator::FallibleIterator;
use postgres_protocol::message::backend::DataRowBody;

use super::link::{Connection, Form};
use super::memory::Memory;
use crate::problems::{Kept, Stage, Trouble};
use crate::value::{Type, decode};
use crate::wire::{Field, Incoming, ServerError, Statement};

/// The memory that a row takes beside its values, and a value beside its text.
const ROW: usize = size_of::<Vec<Value>>();
const VALUE: usize = size_of::<Value>();

/// A column of the answer.
#[derive(Debug, Clone)]
struct Place {
    ty: Arc<Type>,
    /// It comes as text, because its binary form is not one that this client reads.
    is_text: bool,
}

/// An answer while it comes in.
#[derive(Default)]
pub(super) struct Reading {
    pub(super) columns: Vec<Column>,
    places: Vec<Place>,
    pub(super) rows: Vec<Vec<Value>>,
    /// The memory that the rows take.
    pub(super) size: usize,
    /// The columns that the server described, whose types may not be known.
    pub(super) fields: Vec<Field>,
    /// The types that the values need, by their numbers.
    pub(super) needs: Vec<u32>,
    /// The rows with a column whose type is not known yet.
    unread: Vec<DataRowBody>,
    /// Which columns come as text, or empty if none does.
    pub(super) texts: Vec<bool>,
    /// The statement must be parsed again before the values are bound, because learning its types
    /// replaced the statement without a name.
    pub(super) reparse: bool,
    /// What the statement says when it ends, such as `INSERT 0 3`.
    pub(super) tag: Option<String>,
    refused: Option<Box<ServerError>>,
    keeps: Keeps,
}

/// What becomes of the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Keeps {
    #[default]
    Rows,
    /// Nobody wants them.
    Nothing,
    /// There were too many of them.
    TooMany,
}

/// A row does not fit the columns, or comes before them.
struct Odd;

/// How a part of an answer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    /// The server waits for the next statement.
    Ready,
    /// There is more of this part, which is large enough already.
    Enough,
}

impl Reading {
    /// An answer of whose rows nothing is kept.
    pub(super) fn ignored() -> Reading {
        Reading {
            keeps: Keeps::Nothing,
            ..Reading::default()
        }
    }

    /// Notes what the server says about the columns, if their types are known.
    pub(super) fn describe(&mut self, memory: &Memory) {
        let numbers: Vec<u32> = self.fields.iter().map(|field| field.kind).collect();
        let Some(types) = memory.types(&numbers) else {
            return;
        };
        self.columns.clear();
        self.places.clear();
        for (position, (field, ty)) in self.fields.iter().zip(types).enumerate() {
            self.columns.push(Column {
                name: Arc::clone(&field.name),
                kind: ty.name.clone().into(),
            });
            let is_text = self.texts.get(position).copied().unwrap_or(false);
            self.places.push(Place { ty, is_text });
        }
    }

    /// Whether the types of all columns are known.
    pub(super) fn is_described(&self) -> bool {
        self.places.len() == self.fields.len()
    }

    /// Whether each column has a form that this client reads.
    pub(super) fn is_binary(&self) -> bool {
        self.places.iter().all(|place| place.ty.is_read())
    }

    fn row(&mut self, row: DataRowBody) -> Result<(), Odd> {
        if self.keeps != Keeps::Rows {
            return Ok(());
        }
        if !self.is_described() {
            self.size += ROW + self.fields.len() * VALUE + row.buffer().len();
            self.unread.push(row);
            return Ok(());
        }
        let mut values = Vec::with_capacity(self.places.len());
        let mut cells = row.ranges();
        let mut places = self.places.iter();
        while let Some(cell) = cells.next().map_err(|_| Odd)? {
            let place = places.next().ok_or(Odd)?;
            let raw = cell.map(|range| row.buffer().get(range).unwrap_or(&[]));
            values.push(raw.map_or(Value::Null, |raw| place.value(raw)));
        }
        if places.next().is_some() {
            return Err(Odd);
        }
        self.size += ROW + values.len() * VALUE + row.buffer().len();
        self.rows.push(values);
        Ok(())
    }

    /// Reads the rows that came before the types of the columns were known.
    pub(super) fn catch_up(&mut self, connection: &Connection) -> Result<(), Trouble> {
        let size = self.size;
        for row in mem::take(&mut self.unread) {
            self.row(row).map_err(|Odd| connection.foreign())?;
        }
        self.size = size;
        Ok(())
    }

    /// Reads messages until the server waits for the next statement, or until the rows take
    /// `enough` memory.
    pub(super) async fn read(
        &mut self,
        connection: &mut Connection,
        memory: &Memory,
        enough: Option<usize>,
    ) -> Result<End, Trouble> {
        loop {
            match connection.next().await? {
                Incoming::Row(row) => {
                    self.row(row).map_err(|Odd| connection.foreign())?;
                    if enough.is_some_and(|enough| self.size >= enough) {
                        return Ok(End::Enough);
                    }
                    if self.size > MOST_BYTES && self.keeps == Keeps::Rows {
                        self.keeps = Keeps::TooMany;
                        self.rows = Vec::new();
                        self.unread = Vec::new();
                        connection.too_large.notify_one();
                    }
                }
                Incoming::Columns(fields) => {
                    self.fields = fields;
                    self.describe(memory);
                }
                Incoming::Places(numbers) => self.needs = numbers,
                Incoming::NoColumns | Incoming::Paused | Incoming::Nothing => {}
                Incoming::Completed(tag) => {
                    connection.stage = Stage::Done;
                    self.tag = Some(tag);
                }
                Incoming::Failed(error) => self.refused = Some(error),
                Incoming::Ready(_) => return self.ended().map(|()| End::Ready),
                Incoming::WantsRows => refuse_rows(connection).await?,
                Incoming::Asks(_)
                | Incoming::Key { .. }
                | Incoming::Setting { .. }
                | Incoming::Notified(_) => return Err(connection.foreign()),
            }
        }
    }

    fn ended(&mut self) -> Result<(), Trouble> {
        let refused = self.refused.take();
        if self.keeps == Keeps::TooMany {
            let kept = if refused.is_some() {
                Kept::No
            } else {
                Kept::Yes
            };
            return Err(Trouble::TooLarge(kept));
        }
        refused.map_or(Ok(()), |error| Err(Trouble::Refused(error)))
    }

    /// The answer to the statement.
    pub(super) fn answer(self) -> Answer {
        let count = if self.columns.is_empty() {
            // The number is the last word, if there is one.
            let last = self.tag.as_deref().and_then(|tag| tag.rsplit(' ').next());
            last.and_then(|last| last.parse().ok()).unwrap_or(0)
        } else {
            u64::try_from(self.rows.len()).unwrap_or(u64::MAX)
        };
        Answer {
            columns: self.columns,
            rows: self.rows,
            count,
            ..Answer::default()
        }
    }
}

impl Place {
    fn value(&self, raw: &[u8]) -> Value {
        let value = if self.is_text {
            decode::text(raw).map(Value::Text)
        } else if self.ty.is_read() {
            decode::value(&self.ty, raw)
        } else {
            None
        };
        value.unwrap_or(Value::Unread)
    }
}

/// Ends a `copy .. from stdin`, for which there are no rows. The server has thrown away the `sync`
/// that came with it, so it gets another one; after a command without steps it says no more.
async fn refuse_rows(connection: &mut Connection) -> Result<(), Trouble> {
    let form = connection.form;
    let mut statement = Statement {
        out: connection.out(),
    };
    statement.fail("the program has no rows for it");
    if form == Form::Steps {
        statement.sync();
    }
    connection.send().await
}
