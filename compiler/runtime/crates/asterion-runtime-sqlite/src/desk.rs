//! What a thread does with a connection: statements, transactions, rows in parts, and rows to add.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use asterion_runtime_database::{Added, Answer, Isolation, Problem, Statement};
use rusqlite::Connection;

use crate::asking::{self, Reading};
use crate::failures;
use crate::link::{Access, Link};
use crate::problems;
use crate::settings::Settings;
use crate::tables;

/// A connection, and the statements on it whose rows come in parts, by their numbers.
pub(crate) struct Desk<'link> {
    pub(crate) link: &'link Link,
    pub(crate) connection: &'link Connection,
    pub(crate) settings: &'link Settings,
    pub(crate) open: BTreeMap<u32, Reading<'link>>,
}

/// Keeps the changes of the open transaction.
pub(crate) fn commit(desk: &mut Desk<'_>) -> Result<(), Problem> {
    desk.commit()
}

/// Takes back the open transaction, if there is one.
pub(crate) fn roll_back(desk: &mut Desk<'_>) -> Result<(), Problem> {
    desk.clean()
}

impl Desk<'_> {
    fn failed(&self, error: &rusqlite::Error) -> Problem {
        problems::of(error, self.settings)
    }

    /// Takes back what an earlier user left, which is a transaction that was stopped.
    fn clean(&mut self) -> Result<(), Problem> {
        self.open.clear();
        let cleaned = self.cleaned();
        cleaned.map_err(|error| self.failed(&error))
    }

    fn cleaned(&self) -> rusqlite::Result<()> {
        if !self.connection.is_autocommit() {
            self.connection.execute_batch("rollback")?;
        }
        if self.link.is_changed.swap(false, Ordering::AcqRel) {
            self.connection
                .execute_batch("pragma foreign_keys = on; pragma query_only = off")?;
        }
        Ok(())
    }

    /// Runs a statement on its own. On a connection that only reads, one that would change
    /// something gives nothing.
    pub(crate) fn run_alone(
        &mut self,
        text: &str,
        statement: &Statement,
        access: Access,
    ) -> Result<Option<Answer>, Problem> {
        if access == Access::Writes {
            self.clean()?;
        }
        asking::check(text, statement)?;
        let answer = match access {
            Access::Reads => self.ask_read(text, statement),
            Access::Writes => self.ask(text, statement).map(Some),
        };
        if !self.connection.is_autocommit() {
            let ended = self.connection.execute_batch("rollback");
            ended.map_err(|error| self.failed(&error))?;
            return Err(problems::refused(
                "write `database.transaction` to begin a transaction, and not a statement",
            ));
        }
        answer
    }

    /// Runs a statement on a connection that only reads. Gives `None` if it would change
    /// something, without preparing it a second time to find out.
    fn ask_read(&self, text: &str, statement: &Statement) -> Result<Option<Answer>, Problem> {
        if statement.adds_nothing {
            let prepared = self
                .connection
                .prepare_cached(text)
                .map_err(|error| self.failed(&error))?;
            if !prepared.readonly() {
                return Ok(None);
            }
            return Ok(Some(Answer::default()));
        }
        asking::asked_read(self.connection, text, statement, self.settings)
    }

    /// Runs a statement and reads its answer.
    fn ask(&self, text: &str, statement: &Statement) -> Result<Answer, Problem> {
        if statement.adds_nothing {
            return Ok(Answer::default());
        }
        if tables::makes_one(text) {
            return tables::strictly(self.connection, self.settings, text, |text| {
                asking::asked(self.connection, text, statement, self.settings)
            });
        }
        asking::asked(self.connection, text, statement, self.settings)
    }

    /// Begins a transaction. One that can change something is the only one of all programs.
    pub(crate) fn begin(&mut self, isolation: Isolation) -> Result<(), Problem> {
        self.clean()?;
        let begun = match isolation {
            Isolation::Standard | Isolation::RepeatableRead | Isolation::Serializable => {
                self.connection.execute_batch("begin immediate")
            }
            Isolation::ReadOnly | Isolation::SerializableReadOnly | Isolation::Reading => {
                self.begin_reading()
            }
        };
        begun.map_err(|error| self.failed(&error))
    }

    fn begin_reading(&self) -> rusqlite::Result<()> {
        if self.settings.path.is_none() {
            self.link.is_changed.store(true, Ordering::Release);
            self.connection.execute_batch("pragma query_only = on")?;
        }
        // Only the first statement that reads takes the data as it is.
        self.connection
            .execute_batch("begin; select 1 from sqlite_schema limit 1")
    }

    /// Begins a transaction that changes the tables. A table is changed by making it anew and
    /// dropping the old one, which would delete what refers to it. So the keys are checked at the
    /// end instead.
    pub(crate) fn begin_migrating(&mut self) -> Result<(), Problem> {
        self.clean()?;
        self.link.is_changed.store(true, Ordering::Release);
        self.connection
            .execute_batch("pragma foreign_keys = off; begin immediate")
            .map_err(|error| self.failed(&error))
    }

    /// Keeps the changes of the open transaction.
    pub(crate) fn commit(&mut self) -> Result<(), Problem> {
        self.within()?;
        self.open.clear();
        if self.link.is_changed.load(Ordering::Acquire) {
            let broken = tables::broken_key(self.connection);
            if let Some(problem) = broken.map_err(|error| self.failed(&error))? {
                return Err(problem);
            }
        }
        let ended = self.connection.execute_batch("commit");
        ended.map_err(|error| failures::explained(self.connection, &error, self.settings))?;
        self.clean()
    }

    /// Fails unless a transaction is open: a serious error ends it.
    fn within(&self) -> Result<(), Problem> {
        if self.connection.is_autocommit() {
            return Err(problems::refused(
                "the transaction has ended, and its changes were taken back",
            ));
        }
        Ok(())
    }

    /// Runs a statement in the open transaction.
    pub(crate) fn run_inside(&self, statement: &Statement) -> Result<Answer, Problem> {
        self.within()?;
        let text = statement.text('?');
        asking::check(&text, statement)?;
        let answer = self.ask(&text, statement)?;
        self.within()?;
        Ok(answer)
    }

    /// Runs a command without an answer in the open transaction, such as `savepoint s1`.
    pub(crate) fn command(&self, command: &str) -> Result<(), Problem> {
        self.within()?;
        let done = self.connection.execute_batch(command);
        done.map_err(|error| self.failed(&error))
    }

    /// Begins a statement in the open transaction whose rows come in parts.
    pub(crate) fn open_rows(&mut self, number: u32, statement: &Statement) -> Result<(), Problem> {
        self.within()?;
        let reading = Reading::begin(self.connection, statement, self.settings)?;
        self.open.insert(number, reading);
        Ok(())
    }

    /// The next rows of a statement, or nothing after the last ones.
    pub(crate) fn next_rows(&mut self, number: u32) -> Result<Option<Answer>, Problem> {
        let Some(reading) = self.open.get_mut(&number) else {
            return Ok(None);
        };
        let part = reading.next(self.connection, self.settings)?;
        if part.is_none() {
            self.open.remove(&number);
        }
        Ok(part)
    }

    /// Ends a statement whose other rows nobody wants.
    pub(crate) fn close_rows(&mut self, number: u32) {
        self.open.remove(&number);
    }

    /// Adds rows in the open transaction.
    pub(crate) fn copy_inside(&self, added: &Added) -> Result<(), Problem> {
        self.within()?;
        asking::add(self.connection, added, self.settings)
    }

    /// Adds rows in a transaction of their own.
    pub(crate) fn copy_alone(&mut self, added: &Added) -> Result<(), Problem> {
        self.begin(Isolation::Standard)?;
        self.copy_inside(added)?;
        self.commit()
    }
}
