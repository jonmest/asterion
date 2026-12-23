//! One connection, and the work that a thread for it does.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_database::{Answer, Column, Isolation, Problem, Statement};
use rusqlite::{Connection, OpenFlags};

use crate::failures;
use crate::problems;
use crate::settings::Settings;
use crate::tables;
use crate::values;

/// How many statements a connection remembers.
const STATEMENTS: usize = 256;

/// After how many steps of a statement `SQLite` asks whether it should go on.
const STEPS: i32 = 1000;

/// What every connection has. A key that leads nowhere is an error, what a file says about its
/// tables cannot call functions with effects, and the largest log that stays on the disk has 64 MiB.
const EVERY: &str = "pragma foreign_keys = on; pragma trusted_schema = off; \
                     pragma journal_size_limit = 67108864;";

/// What the connection that writes has: others can read while it writes, and what was kept stays
/// after a power failure.
const WRITER: &str = "pragma journal_mode = wal; pragma synchronous = full;";

/// Looks at how full the tables are, so that queries take the best way, if it is worth it.
const OPTIMIZE: &str = "pragma optimize = 0x10002";

/// A connection. Only one thread works with it at a time.
pub(crate) struct Link {
    connection: Mutex<Connection>,
    /// Settings of the connection were changed for one transaction.
    is_changed: AtomicBool,
}

/// What a connection is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Reads,
    Writes,
}

/// Tells the thread that works for a task to stop, when the task does not wait any more.
#[derive(Default)]
pub(crate) struct Stop(pub(crate) Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

impl Link {
    /// Opens the file, or a new database in memory.
    pub(crate) fn open(settings: &Settings, access: Access) -> Result<Link, Problem> {
        let opened = Link::connected(settings, access);
        let connection = opened.map_err(|error| problems::of_opening(&error))?;
        Ok(Link {
            connection: Mutex::new(connection),
            is_changed: AtomicBool::new(false),
        })
    }

    fn connected(settings: &Settings, access: Access) -> rusqlite::Result<Connection> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = match &settings.path {
            Some(path) => Connection::open_with_flags(path, flags)?,
            None => Connection::open_in_memory()?,
        };
        connection.busy_timeout(settings.wait)?;
        connection.set_prepared_statement_cache_capacity(STATEMENTS);
        if access == Access::Writes && settings.path.is_some() {
            connection.execute_batch(WRITER)?;
            // It can wait until the next time if another program writes now.
            connection.busy_timeout(Duration::ZERO)?;
            connection.execute_batch(OPTIMIZE).ok();
            connection.busy_timeout(settings.wait)?;
        }
        connection.execute_batch(EVERY)?;
        if access == Access::Reads {
            connection.execute_batch("pragma query_only = on")?;
        }
        Ok(connection)
    }

    /// Does `work` on this thread, until `stop` or until the limit of the settings is over.
    pub(crate) fn work<T>(
        &self,
        settings: &Settings,
        stop: Arc<AtomicBool>,
        work: impl FnOnce(&Connection) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let limit = settings.limit;
        let mut connection = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let since = Instant::now();
        let ends = move || stop.load(Ordering::Acquire) || since.elapsed() >= limit;
        if ends() {
            return Err(Problem::late(limit));
        }
        let set = connection.progress_handler(STEPS, Some(ends));
        set.map_err(|error| problems::of(&error, settings))?;
        let result = work(&connection);
        connection.progress_handler(0, None::<fn() -> bool>).ok();
        result
    }

    /// Takes back what an earlier user left, which is a transaction that was stopped.
    fn clean(&self, connection: &Connection) -> rusqlite::Result<()> {
        if !connection.is_autocommit() {
            connection.execute_batch("rollback")?;
        }
        if self.is_changed.swap(false, Ordering::AcqRel) {
            connection.execute_batch("pragma foreign_keys = on; pragma query_only = off")?;
        }
        Ok(())
    }

    /// Runs a statement on its own. On a connection that only reads, one that would change
    /// something gives nothing.
    pub(crate) fn run(
        &self,
        connection: &Connection,
        statement: &Statement,
        settings: &Settings,
        access: Access,
    ) -> Result<Option<Answer>, Problem> {
        let failed = |error: rusqlite::Error| problems::of(&error, settings);
        if access == Access::Writes {
            self.clean(connection).map_err(failed)?;
        }
        if access == Access::Reads
            && !connection
                .prepare_cached(&statement.text('?'))
                .map_err(failed)?
                .readonly()
        {
            return Ok(None);
        }
        let answer = ask(connection, statement, settings);
        if !connection.is_autocommit() {
            connection.execute_batch("rollback").map_err(failed)?;
            return Err(refused(
                "a transaction begins with `database.transaction` and not with a statement",
            ));
        }
        answer.map(Some)
    }

    /// Begins a transaction. One that can change something is the only one of all programs.
    pub(crate) fn begin(
        &self,
        connection: &Connection,
        isolation: Isolation,
        settings: &Settings,
    ) -> Result<(), Problem> {
        let begun = self.clean(connection).and_then(|()| match isolation {
            Isolation::AsSet | Isolation::RepeatableRead | Isolation::Serializable => {
                connection.execute_batch("begin immediate")
            }
            Isolation::ReadOnly | Isolation::Reading => {
                if settings.path.is_none() {
                    self.is_changed.store(true, Ordering::Release);
                    connection.execute_batch("pragma query_only = on")?;
                }
                // Only the first statement that reads takes the data as it is.
                connection.execute_batch("begin; select 1 from sqlite_schema limit 1")
            }
            Isolation::Migrating => {
                // A table is changed by making it anew and dropping the old one, which would
                // delete what refers to it. The keys are checked at the end instead.
                self.is_changed.store(true, Ordering::Release);
                connection.execute_batch("pragma foreign_keys = off; begin immediate")
            }
        });
        begun.map_err(|error| problems::of(&error, settings))
    }

    /// Keeps the changes of the open transaction.
    pub(crate) fn commit(
        &self,
        connection: &Connection,
        settings: &Settings,
    ) -> Result<(), Problem> {
        within(connection)?;
        let failed = |error: rusqlite::Error| problems::of(&error, settings);
        if self.is_changed.load(Ordering::Acquire)
            && let Some(problem) = tables::broken_key(connection).map_err(failed)?
        {
            return Err(problem);
        }
        let ended = connection.execute_batch("commit");
        ended.map_err(|error| failures::explained(connection, &error, settings))?;
        self.clean(connection).map_err(failed)
    }

    /// Takes back the open transaction, if there is one.
    pub(crate) fn roll_back(
        &self,
        connection: &Connection,
        settings: &Settings,
    ) -> Result<(), Problem> {
        let cleaned = self.clean(connection);
        cleaned.map_err(|error| problems::of(&error, settings))
    }
}

/// Fails unless a transaction is open: a serious error ends it.
pub(crate) fn within(connection: &Connection) -> Result<(), Problem> {
    if connection.is_autocommit() {
        return Err(refused(
            "the transaction has ended, and its changes were taken back",
        ));
    }
    Ok(())
}

/// Runs a statement in the open transaction.
pub(crate) fn run_inside(
    connection: &Connection,
    statement: &Statement,
    settings: &Settings,
) -> Result<Answer, Problem> {
    within(connection)?;
    let answer = ask(connection, statement, settings)?;
    within(connection)?;
    Ok(answer)
}

/// Runs a command without an answer in the open transaction, such as `savepoint s1`.
pub(crate) fn command_inside(
    connection: &Connection,
    command: &str,
    settings: &Settings,
) -> Result<(), Problem> {
    within(connection)?;
    let done = connection.execute_batch(command);
    done.map_err(|error| problems::of(&error, settings))
}

/// What the client refuses itself.
fn refused(message: &str) -> Problem {
    Problem::Rejected {
        code: "SQLITE_MISUSE".to_owned(),
        message: message.to_owned(),
    }
}

/// Runs a statement and reads its answer.
fn ask(
    connection: &Connection,
    statement: &Statement,
    settings: &Settings,
) -> Result<Answer, Problem> {
    let text = statement.text('?');
    if tables::makes_one(&text) {
        return tables::strictly(connection, settings, &text, |text| {
            asked(connection, text, statement, settings)
        });
    }
    asked(connection, &text, statement, settings)
}

fn asked(
    connection: &Connection,
    text: &str,
    statement: &Statement,
    settings: &Settings,
) -> Result<Answer, Problem> {
    let failed = |error: rusqlite::Error| failures::explained(connection, &error, settings);
    let mut prepared = connection.prepare_cached(text).map_err(failed)?;
    let places = prepared.parameter_count();
    let is_whole = (1..=places).all(|place| prepared.parameter_name(place).is_some());
    if !is_whole || places != statement.values.len() {
        let places = (1..=places).filter(|place| prepared.parameter_name(*place).is_some());
        return Err(Problem::places(places.count(), statement.values.len()));
    }
    for (position, value) in statement.values.iter().enumerate() {
        let bound = prepared.raw_bind_parameter(position + 1, values::parameter(position, value)?);
        bound.map_err(failed)?;
    }
    let names: Vec<String> = prepared.column_names().map(str::to_owned).collect();
    if names.is_empty() {
        let before = connection.total_changes();
        let count = prepared.raw_execute().map_err(failed)?;
        // A statement that changes no rows leaves the number of the one before it.
        let has_changed = connection.total_changes() != before;
        return Ok(Answer {
            count: if has_changed {
                u64::try_from(count).unwrap_or(u64::MAX)
            } else {
                0
            },
            ..Answer::default()
        });
    }
    let mut rows = Vec::new();
    let mut found = prepared.raw_query();
    while let Some(row) = found.next().map_err(failed)? {
        let values = (0..names.len()).map(|position| row.get_ref(position).map(values::read));
        let values: rusqlite::Result<Vec<_>> = values.collect();
        rows.push(values.map_err(failed)?);
    }
    let kinds = names.into_iter().enumerate();
    let columns = kinds.map(|(position, name)| Column {
        name,
        kind: values::kind(&rows, position).to_owned(),
    });
    Ok(Answer {
        count: u64::try_from(rows.len()).unwrap_or(u64::MAX),
        columns: columns.collect(),
        rows,
        ..Answer::default()
    })
}
