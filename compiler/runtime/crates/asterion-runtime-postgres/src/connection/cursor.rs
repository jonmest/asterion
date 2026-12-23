//! Statements whose rows come in parts, so that a program can read more of them than fit into its
//! memory. The server keeps the statement open under a name, in a transaction, and other statements
//! of the transaction can run between two parts.
//!
//! A part ends when it is large enough, also if the server was asked for more rows than that. The
//! rest then waits in the network until the next part, or until another statement needs the
//! connection, which reads it first.

use std::mem;

use asterion_runtime_database::{Answer, Value};

use super::ask::{self, Ask, Portal};
use super::link::{Connection, Work};
use super::memory::Memory;
use super::reading::{End, Reading};
use crate::problems::{Kept, Stage, Trouble};
use crate::wire::{MOST_BYTES, Unwritable};

/// How many rows come first, when nobody knows how large they are.
const FIRST: i32 = 100;

/// The memory that a part should take.
const PART: usize = 1024 * 1024;

/// The memory after which a part ends even though the server sends more.
const ENOUGH: usize = 4 * PART;

/// The most rows of a part.
const MOST_ROWS: usize = 1_000_000;

/// A statement whose rows come in parts.
pub(super) struct Cursor {
    name: String,
    /// The part that was read last, if the program does not have it yet.
    part: Reading,
    /// How many rows to ask for next.
    next: i32,
    rest: Rest,
    /// The program has the columns.
    is_begun: bool,
}

/// What is left of the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rest {
    /// The server has more, or can have more.
    There,
    /// All have come.
    Nothing,
    /// Some came while other work used the connection, and were too large to be kept.
    Lost,
}

/// Runs a statement and keeps its rows on the server, under a number.
pub(crate) struct OpenRows<'work> {
    pub(crate) number: u32,
    pub(crate) text: &'work str,
    pub(crate) values: &'work [Value],
    pub(crate) memory: &'work Memory,
}

/// Gives the next rows of the statement with this number, or `None` after the last ones.
pub(crate) struct NextRows<'work> {
    pub(crate) number: u32,
    pub(crate) memory: &'work Memory,
}

/// Ends the statement with this number.
pub(crate) struct CloseRows<'work> {
    pub(crate) number: u32,
    pub(crate) memory: &'work Memory,
}

impl Connection {
    /// Reads the rest of a part that somebody else began, so that the connection can do other work.
    pub(super) async fn settle(&mut self, memory: &Memory) -> Result<(), Trouble> {
        let Some(mut cursor) = self
            .unfinished
            .and_then(|number| self.cursors.remove(&number))
        else {
            return Ok(());
        };
        while self.unfinished.is_some() {
            cursor.read(self, memory, Some(MOST_BYTES)).await?;
            if self.unfinished.is_some() {
                cursor.part.rows = Vec::new();
                cursor.rest = Rest::Lost;
            }
        }
        self.cursors.insert(cursor.number(), cursor);
        Ok(())
    }
}

impl Cursor {
    /// Reads the part that the server sends, until its end or until it takes `enough` memory.
    async fn read(
        &mut self,
        connection: &mut Connection,
        memory: &Memory,
        enough: Option<usize>,
    ) -> Result<(), Trouble> {
        self.part.size = 0;
        let end = self.part.read(connection, memory, enough).await?;
        if end == End::Enough {
            connection.unfinished = Some(self.number());
            return Ok(());
        }
        connection.unfinished = None;
        // Only a statement that has ended says what it was.
        if self.part.tag.is_some() && self.rest == Rest::There {
            self.rest = Rest::Nothing;
        }
        let rows = self.part.rows.len().max(1);
        let each = (self.part.size / rows).max(1);
        let next = (PART / each).clamp(1, MOST_ROWS);
        self.next = i32::try_from(next).unwrap_or(FIRST);
        Ok(())
    }

    /// Asks for the next rows.
    async fn ask(&self, connection: &mut Connection) -> Result<(), Trouble> {
        let mut statement = connection.statement();
        if let Err(Unwritable) = statement.execute(&self.name, self.next) {
            return Err(connection.foreign());
        }
        statement.sync();
        connection.stage = Stage::Running;
        connection.send().await
    }

    fn number(&self) -> u32 {
        let number = self.name.strip_prefix(NAME);
        number.and_then(|number| number.parse().ok()).unwrap_or(0)
    }

    /// Takes the rows that have come, or `None` if there are none and the program knows that.
    fn take(&mut self) -> Option<Answer> {
        let rows = mem::take(&mut self.part.rows);
        if rows.is_empty() && self.is_begun {
            return None;
        }
        self.is_begun = true;
        Some(Answer {
            count: u64::try_from(rows.len()).unwrap_or(u64::MAX),
            columns: self.part.columns.clone(),
            rows,
            ..Answer::default()
        })
    }
}

/// The start of the name under which the server keeps a statement.
const NAME: &str = "asterion_";

impl Work for OpenRows<'_> {
    type Output = ();

    async fn run(&mut self, connection: &mut Connection) -> Result<(), Trouble> {
        connection.settle(self.memory).await?;
        let name = format!("{NAME}{}", self.number);
        let ask = Ask {
            text: self.text,
            values: self.values,
            memory: self.memory,
        };
        let portal = Portal {
            name: &name,
            rows: FIRST,
        };
        let part = ask.steps(connection, portal).await?;
        let mut cursor = Cursor {
            name,
            part,
            next: FIRST,
            rest: Rest::There,
            is_begun: false,
        };
        cursor.read(connection, self.memory, Some(ENOUGH)).await?;
        connection.cursors.insert(self.number, cursor);
        Ok(())
    }

    fn text(&self) -> &str {
        self.text
    }

    fn values(&self) -> &[Value] {
        self.values
    }
}

impl Work for NextRows<'_> {
    type Output = Option<Answer>;

    async fn run(&mut self, connection: &mut Connection) -> Result<Option<Answer>, Trouble> {
        if connection.unfinished != Some(self.number) {
            connection.settle(self.memory).await?;
        }
        let Some(mut cursor) = connection.cursors.remove(&self.number) else {
            return Ok(None);
        };
        if cursor.part.rows.is_empty() && cursor.rest == Rest::Lost {
            return Err(Trouble::TooLarge(Kept::No));
        }
        // A part can end with its last row just before, and then there is none in the rest of it.
        while cursor.part.rows.is_empty()
            && (cursor.rest == Rest::There || connection.unfinished.is_some())
        {
            if connection.unfinished.is_none() {
                cursor.ask(connection).await?;
            }
            cursor.read(connection, self.memory, Some(ENOUGH)).await?;
        }
        let part = cursor.take();
        if part.is_some() {
            connection.cursors.insert(self.number, cursor);
        }
        Ok(part)
    }

    fn text(&self) -> &'static str {
        ""
    }
}

impl Work for CloseRows<'_> {
    type Output = ();

    async fn run(&mut self, connection: &mut Connection) -> Result<(), Trouble> {
        connection.settle(self.memory).await?;
        let Some(cursor) = connection.cursors.remove(&self.number) else {
            return Ok(());
        };
        if cursor.rest != Rest::Nothing && connection.statement().close(&cursor.name).is_ok() {
            ask::finish(connection, self.memory).await?;
        }
        Ok(())
    }

    fn text(&self) -> &'static str {
        ""
    }
}
