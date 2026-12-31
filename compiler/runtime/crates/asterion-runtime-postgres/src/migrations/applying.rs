//! Changes of the tables that belong to a version of a program. Each is made once, one after the
//! other, also when several programs start at the same time.

use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_database::{Applied, Migration, Problem, Runs, Statement, Value};
use tokio::time::{self, Instant};

use crate::connection::{Ask, Command};
use crate::pool::{Pool, Taken, Task, UNLIMITED};
use crate::problems::Place;
use crate::sql::{self, Script};

/// Remembers which were applied.
const TABLE: &str = "create table if not exists asterion_migrations (
  position integer primary key,
  name text not null unique,
  sql text not null,
  applied_at timestamptz not null default now(),
  took_ms bigint not null
)";

const APPLIED: &str = "select name, sql from asterion_migrations order by position";

const REMEMBER: [&str; 5] = [
    "insert into asterion_migrations (position, name, sql, took_ms) values (",
    ", ",
    ", ",
    ", ",
    ")",
];

/// How long a statement waits for a lock of a table. All others that want the table wait behind it
/// meanwhile, so it gives up soon, and tries again later.
const LOCK: &str = "set local lock_timeout = '2s'";

/// Takes back what a migration set for its connection, as the files of `pg_dump` do with `search_path`: the table
/// that remembers is not found without it, and a pooler gives the connection to others.
const AS_BEFORE: &str = "reset session authorization; reset role; reset all";

/// How long to wait before the next try, and at most.
const PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);

/// How long to wait at first before asking again whether it is the turn of this program.
const SOON: Duration = Duration::from_millis(20);

/// Takes the lock of `MIGRATING` if nobody has it.
const TRY: &str = "select pg_catalog.pg_try_advisory_xact_lock(7021784265914482)";

/// The same as `UNLIMITED` for a whole connection.
const ALWAYS_UNLIMITED: &str = "select pg_catalog.set_config(name, '0', false) \
    from pg_catalog.pg_settings where name in ('statement_timeout', 'transaction_timeout', \
    'idle_in_transaction_session_timeout', 'lock_timeout')";

/// The indexes that a statement began and did not end, and that nobody works on now.
const BROKEN: &str = "select c.oid::pg_catalog.regclass::text, c.relname::text
from pg_catalog.pg_index i join pg_catalog.pg_class c on c.oid = i.indexrelid
where not i.indisvalid and c.relkind = 'i' and not exists (
  select from pg_catalog.pg_stat_progress_create_index p where p.index_relid = i.indexrelid
)
order by 1";

/// The code of a statement that makes something whose name is taken.
const TAKEN: &str = "42P07";

/// Applies the migrations that the database does not have. One that fails leaves nothing behind,
/// and those before it stay.
pub(crate) async fn apply(
    pool: &Arc<Pool>,
    all: &[Migration],
    within: Duration,
) -> Result<(), Problem> {
    let mut scripts = Vec::with_capacity(all.len());
    for migration in all {
        scripts.push(checked(migration)?);
    }
    let first = Turn::begin(pool, within).await?;
    first.command(TABLE).await?;
    first.keep().await?;
    loop {
        // Every program that waits for this turn looks again, so they share the work.
        let turn = Turn::begin(pool, within).await?;
        let position = turn.next(all).await?;
        let next = position.and_then(|position| {
            let migration = all.get(position)?;
            Some((position, migration, scripts.get(position)?))
        });
        let Some((position, migration, script)) = next else {
            return turn.keep().await;
        };
        let step = Step {
            position,
            migration,
            script,
        };
        match migration.runs {
            Runs::InTransaction => step.apply(pool, turn, within).await?,
            Runs::OneByOne => step.apply_alone(pool, turn).await?,
        }
    }
}

/// The statements of a migration, if it can be one.
fn checked(migration: &Migration) -> Result<Script<'_>, Problem> {
    let script = sql::script(&migration.sql);
    if let Some(word) = script.breaks {
        return Err(migration.breaks(word));
    }
    if script.statements.is_empty() {
        return Err(migration.is_empty());
    }
    Ok(script)
}

/// A transaction in which no other program changes the tables.
struct Turn {
    taken: Taken,
    until: Instant,
}

impl Turn {
    /// Waits for the turn of this program.
    async fn begin(pool: &Arc<Pool>, within: Duration) -> Result<Turn, Problem> {
        let taken = pool.take().await?;
        let turn = Turn {
            taken,
            until: Instant::now() + within,
        };
        let mut pause = SOON;
        loop {
            turn.command("begin").await?;
            turn.command(UNLIMITED).await?;
            if turn.ask(TRY, &[]).await? == [[Value::Flag(true)]] {
                return Ok(turn);
            }
            // `create index concurrently` of the program that has the lock waits for all
            // transactions from before it, so nobody waits for the lock in one.
            turn.end("rollback").await?;
            if Instant::now() + pause >= turn.until {
                return Err(Problem::Conflict(format!(
                    "another program was still changing the tables after {within:?}"
                )));
            }
            time::sleep(pause).await;
            pause = (pause * 2).min(PAUSE);
        }
    }

    fn task(&self, place: Place) -> Task {
        Task {
            place,
            limit: self.until.saturating_duration_since(Instant::now()),
        }
    }

    async fn command(&self, text: &str) -> Result<(), Problem> {
        let command = Command {
            text,
            memory: &self.taken.pool.memory,
        };
        self.taken.work(command, self.task(Place::Inside)).await
    }

    async fn ask(&self, text: &str, values: &[Value]) -> Result<Vec<Vec<Value>>, Problem> {
        let ask = Ask {
            text,
            values,
            memory: &self.taken.pool.memory,
        };
        let answer = self.taken.work(ask, self.task(Place::Inside)).await?;
        Ok(answer.rows)
    }

    async fn keep(self) -> Result<(), Problem> {
        self.end("commit").await
    }

    async fn end(&self, text: &str) -> Result<(), Problem> {
        let command = Command {
            text,
            memory: &self.taken.pool.memory,
        };
        self.taken.work(command, self.task(Place::Commit)).await
    }

    /// The place of the first migration that is not applied.
    async fn next(&self, all: &[Migration]) -> Result<Option<usize>, Problem> {
        let rows = self.ask(APPLIED, &[]).await.map_err(Applied::unread)?;
        let applied = rows.into_iter().filter_map(|row| {
            let row: [Value; 2] = row.try_into().ok()?;
            let [Value::Text(name), Value::Text(text)] = row else {
                return None;
            };
            Some(Applied {
                name: name.to_string(),
                text: text.to_string(),
            })
        });
        Migration::next(all, &applied.collect::<Vec<_>>())
    }

    /// The indexes that are not whole: how to call them, and only their names.
    async fn broken(&self) -> Result<Vec<Vec<Value>>, Problem> {
        self.ask(BROKEN, &[]).await
    }
}

/// A migration that is applied now.
struct Step<'all> {
    position: usize,
    migration: &'all Migration,
    script: &'all Script<'all>,
}

impl Step<'_> {
    /// Applies it in the transaction of the turn. If somebody has a lock that it needs, it tries
    /// again, each time with a new turn.
    async fn apply(
        &self,
        pool: &Arc<Pool>,
        mut turn: Turn,
        within: Duration,
    ) -> Result<(), Problem> {
        let until = turn.until;
        let mut pause = PAUSE;
        loop {
            let conflict = match self.statements(&turn).await {
                Ok(()) => return turn.keep().await,
                Err(Problem::Conflict(message)) => message,
                Err(problem) => return Err(problem),
            };
            // This takes back what it did.
            drop(turn);
            if Instant::now() + pause >= until {
                return Err(Problem::Conflict(format!(
                    "the migration `{}` was tried for {within:?}: {conflict}",
                    self.migration.name
                )));
            }
            time::sleep(pause).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
            turn = Turn::begin(pool, within).await?;
            turn.until = until;
            // Another program can have applied it meanwhile.
            let applied = turn.ask(APPLIED, &[]).await?;
            if applied.len() > self.position {
                return turn.keep().await;
            }
        }
    }

    async fn statements(&self, turn: &Turn) -> Result<(), Problem> {
        let began = Instant::now();
        turn.command(LOCK).await?;
        turn.taken.leaves_something();
        for (number, statement) in self.script.statements.iter().enumerate() {
            let done = turn.command(statement).await;
            done.map_err(|problem| self.problem(number, problem))?;
        }
        turn.command(AS_BEFORE).await?;
        self.remember(turn, began).await
    }

    /// Applies it beside the turn, one statement after the other, each of which is kept.
    async fn apply_alone(&self, pool: &Arc<Pool>, turn: Turn) -> Result<(), Problem> {
        let began = Instant::now();
        let before = turn.broken().await?;
        let other = pool.extra().await?;
        let statements = self.script.statements.iter().copied();
        for (number, text) in [ALWAYS_UNLIMITED].into_iter().chain(statements).enumerate() {
            let command = Command {
                text,
                memory: &pool.memory,
            };
            let done = other.work(command, turn.task(Place::Alone)).await;
            if let Err(problem) = done {
                // A program that was ended in the middle left the index, and now its name is taken.
                if matches!(&problem, Problem::Rejected { code, .. } if code == TAKEN) {
                    self.check_indexes(&before, &before)?;
                }
                return Err(self.problem(number.saturating_sub(1), problem));
            }
        }
        self.check_indexes(&turn.broken().await?, &before)?;
        self.remember(&turn, began).await?;
        turn.keep().await
    }

    /// Fails if one of the indexes that are not whole was not so `before`, or if the migration names it.
    fn check_indexes(&self, broken: &[Vec<Value>], before: &[Vec<Value>]) -> Result<(), Problem> {
        for index in broken {
            let [Value::Text(shown), Value::Text(name)] = index.as_slice() else {
                continue;
            };
            if !before.contains(index) || self.migration.sql.contains(&**name) {
                return Err(self.migration.failed(format!(
                    "left the index `{shown}` broken, as `create index concurrently` does when it \
                     fails or is ended in the middle; write `drop index concurrently if exists \
                     {shown};` before it"
                )));
            }
        }
        Ok(())
    }

    async fn remember(&self, turn: &Turn, began: Instant) -> Result<(), Problem> {
        let whole = |number: usize| Value::Whole(i64::try_from(number).unwrap_or(i64::MAX));
        let took = i64::try_from(began.elapsed().as_millis()).unwrap_or(i64::MAX);
        let values = vec![
            whole(self.position + 1),
            Value::Text(self.migration.name.as_str().into()),
            Value::Text(self.migration.text().into()),
            Value::Whole(took),
        ];
        let statement = Statement::new(&REMEMBER, values);
        turn.ask(&statement.text('$'), &statement.values).await?;
        Ok(())
    }

    /// A problem that says which statement of which migration it was, if the server refused it.
    fn problem(&self, number: usize, problem: Problem) -> Problem {
        let count = self.script.statements.len();
        self.migration.failed_at(number, count, problem)
    }
}
