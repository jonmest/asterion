//! Changes of the tables that belong to a version of a program, each made once. `SQLite` lets one
//! program in at a time, so those that start together take turns. Only for statements that are not in
//! a transaction, a lock of its own is needed.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use asterion_runtime_database::{Applied, Migration, Problem, Runs};
use rusqlite::fallible_iterator::FallibleIterator;
use rusqlite::{Batch, params};

use crate::desk::Desk;
use crate::failures;
use crate::migrations::turn::Turn;
use crate::problems;
use crate::tables;

/// Remembers which were applied.
const TABLE: &str = "create table if not exists asterion_migrations (
  position integer primary key,
  name text not null unique,
  sql text not null,
  applied_at text not null default current_timestamp,
  took_ms integer not null
) strict";

const APPLIED: &str = "select name, sql from asterion_migrations order by position";

const REMEMBER: &str =
    "insert into asterion_migrations (position, name, sql, took_ms) values (?1, ?2, ?3, ?4)";

/// The settings of a connection that a migration can change, as they are at first.
const AS_BEFORE: &str = "pragma ignore_check_constraints = off; pragma recursive_triggers = off; \
     pragma case_sensitive_like = off; pragma reverse_unordered_selects = off; \
     pragma writable_schema = off; pragma query_only = off; pragma foreign_keys = on;";

/// What is only there for one connection, and hides a table of the database with the same name.
const TEMPORARY: &str = "select 'drop ' || type || ' if exists temp.\"' || replace(name, '\"', '\"\"') || '\"' \
     from temp.sqlite_schema where type in ('table', 'view', 'trigger') and name not like 'sqlite!_%' escape '!'";

impl Desk<'_> {
    /// Applies the first migration that the database does not have, and says whether there was one.
    /// Another program that changes something has at most `within` to end.
    pub(crate) fn migrate(&mut self, all: &[Migration], within: Duration) -> Result<bool, Problem> {
        let failed = |error: &rusqlite::Error| problems::of(error, self.settings);
        let waits = self.connection.busy_timeout(within.min(problems::LONGEST));
        waits.map_err(|error| failed(&error))?;
        let done = self.apply_next(all, within);
        self.connection.busy_timeout(self.settings.wait).ok();
        // A database in memory is gone with its connection, so that is cleaned instead.
        if self.settings.path.is_none() {
            self.clean_after()
                .map_err(|error| problems::of(&error, self.settings))?;
        }
        done
    }

    /// Takes away what a migration left on the connection.
    fn clean_after(&self) -> rusqlite::Result<()> {
        let mut temporary = self.connection.prepare(TEMPORARY)?;
        let drops: rusqlite::Result<Vec<String>> =
            temporary.query_map([], |row| row.get(0))?.collect();
        for drop in drops? {
            self.connection.execute_batch(&drop)?;
        }
        self.connection.execute_batch(AS_BEFORE)
    }

    fn apply_next(&mut self, all: &[Migration], within: Duration) -> Result<bool, Problem> {
        self.begin_migrating()?;
        self.command(TABLE)?;
        let applied = self.applied().map_err(Applied::unread)?;
        let position = Migration::next(all, &applied)?;
        let next = position.and_then(|position| Some((position, all.get(position)?)));
        let Some((position, migration)) = next else {
            self.commit()?;
            return Ok(false);
        };
        let began = Instant::now();
        self.link
            .is_spent
            .store(self.settings.path.is_some(), Ordering::Release);
        if migration.runs == Runs::OneByOne {
            self.commit()?;
            // Until the end of this function, no other program runs statements without a transaction.
            let path = self.settings.path.as_deref();
            let _turn = path.map(|path| Turn::take(path, within)).transpose()?;
            if !self.alone(position, migration)? {
                return Ok(true);
            }
        } else {
            self.statements(migration)?;
        }
        self.remember(position, migration, began)?;
        self.commit()
            .map_err(|problem| migration.failed_at(0, 1, problem))?;
        Ok(true)
    }

    /// Runs the statements of a migration without a transaction, and begins one to remember it. Gives `false` if another
    /// program applied it before this one had its turn.
    fn alone(&mut self, position: usize, migration: &Migration) -> Result<bool, Problem> {
        self.begin_migrating()?;
        let is_applied = self.applied()?.len() > position;
        self.commit()?;
        if is_applied {
            return Ok(false);
        }
        let ran = self.statements(migration);
        if let Err(problem) = self.begin_migrating() {
            return Err(ran.err().unwrap_or(problem));
        }
        ran?;
        Ok(true)
    }

    fn applied(&self) -> Result<Vec<Applied>, Problem> {
        let failed = |error: &rusqlite::Error| problems::of(error, self.settings);
        let mut prepared = self
            .connection
            .prepare(APPLIED)
            .map_err(|error| failed(&error))?;
        let rows = prepared.query_map([], |row| {
            Ok(Applied {
                name: row.get(0)?,
                text: row.get(1)?,
            })
        });
        let rows = rows.map_err(|error| failed(&error))?;
        let applied: rusqlite::Result<Vec<Applied>> = rows.collect();
        applied.map_err(|error| failed(&error))
    }

    /// Runs the statements of a migration one after the other. `SQLite` itself says where one ends.
    fn statements(&self, migration: &Migration) -> Result<(), Problem> {
        let failed =
            |error: &rusqlite::Error| failures::explained(self.connection, error, self.settings);
        let mut batch = Batch::new(self.connection, &migration.sql);
        let mut count = 0;
        loop {
            let at = |problem| migration.failed_at(count, usize::MAX, problem);
            let next = batch.next().map_err(|error| at(failed(&error)))?;
            let Some(statement) = next else {
                break;
            };
            let text = statement.expanded_sql().unwrap_or_default();
            drop(statement);
            let first = tables::first_word(&text);
            if let Some(word) = tables::ENDS
                .into_iter()
                .find(|word| first.eq_ignore_ascii_case(word))
            {
                return Err(migration.breaks(word));
            }
            let run = |text: &str| {
                self.connection
                    .execute_batch(text)
                    .map_err(|error| failed(&error))
            };
            let ran = if tables::makes_one(&text) {
                tables::strictly(self.connection, self.settings, &text, run)
            } else {
                run(&text)
            };
            ran.map_err(at)?;
            count += 1;
        }
        if count == 0 {
            return Err(migration.is_empty());
        }
        Ok(())
    }

    fn remember(
        &self,
        position: usize,
        migration: &Migration,
        began: Instant,
    ) -> Result<(), Problem> {
        let number = i64::try_from(position + 1).unwrap_or(i64::MAX);
        let took = i64::try_from(began.elapsed().as_millis()).unwrap_or(i64::MAX);
        let values = params![number, migration.name, migration.text(), took];
        let kept = self.connection.execute(REMEMBER, values);
        kept.map(drop)
            .map_err(|error| problems::of(&error, self.settings))
    }
}
