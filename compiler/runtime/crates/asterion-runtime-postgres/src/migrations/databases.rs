//! A database for each test, on the server that `TEST_POSTGRES_URL` names. The migrations are applied
//! once, in a database that is the template of all others, whose name has their digest. A copy of it
//! takes less than a tenth of a second.

use std::env;
use std::fmt::Write as _;
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asterion_runtime_database as database;
use asterion_runtime_database::{Database, Migration, Problem, Runs, Value, Waiting};
use asterion_runtime_io::reactor::{self, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::text;
use ring::digest;
use tokio::time::{self, Instant};

use crate::address::Target;
use crate::connection::{Ask, Command};
use crate::migrations;
use crate::pool::{Pool, Settings, Taken, Task};
use crate::problems::Place;

/// The variable with the address of the server for tests.
const VARIABLE: &str = "TEST_POSTGRES_URL";

/// What a person does who has no server for tests.
const HOW: &str =
    "`postgres.in_test` needs a server of Postgres, whose address stands in the variable \
                   `TEST_POSTGRES_URL`. This starts one that keeps nothing:

  docker run --rm --detach --publish 127.0.0.1:5433:5432 --env POSTGRES_PASSWORD=test postgres:18-alpine \
                   -c fsync=off -c max_connections=500
  export TEST_POSTGRES_URL='postgres://postgres:test@127.0.0.1:5433/postgres?sslmode=disable'
";

/// How long to wait for a connection, and how long a statement of a test can take.
const WAIT: Duration = Duration::from_secs(10);
const WITHIN: Duration = Duration::from_secs(30);

/// How long everything takes at most that has to be done for a test.
const LIMIT: Duration = Duration::from_secs(5 * 60);

/// How long a program that uses the same server has to let go of the template.
const PATIENCE: Duration = Duration::from_secs(30);

/// Takes a lock under which only one program at a time makes or removes a template.
const ALONE: &str = "select pg_catalog.pg_advisory_xact_lock(7021784265914483)";

/// The databases of runs that were killed. One in use has a connection, but for the moment between
/// making it and opening it.
const LEFT: &str = "select d.datname::text from pg_catalog.pg_database d
where d.datname ~ '^asterion_test_[0-9]+_' and not exists (
  select from pg_catalog.pg_stat_activity a where a.datid = d.oid
) and split_part(d.datname, '_', 3)::int8 < extract(epoch from now()) - 60";

/// The templates that nobody made a copy of for a week.
const OLD: &str = "select d.datname::text from pg_catalog.pg_database d
where d.datname ~ '^asterion_template_' and coalesce(
  substring(pg_catalog.shobj_description(d.oid, 'pg_database') from '^[0-9]+$')::int8, 0
) < extract(epoch from now()) - 7 * 86400";

/// How many databases this program made.
static MADE: AtomicU64 = AtomicU64::new(0);

/// `Postgres.create_test_database(migrations)`: the name of a new database that has them.
#[must_use]
pub fn create_test_database(migrations: u64) -> Pair {
    let migrations = database::migrations(migrations);
    let work = async move { created(&migrations).await };
    results::answer(
        reactor::wait_there(Work::Database, work),
        |made| match made {
            Ok(name) => results::ok_object(text::new(&name)),
            Err(problem) => problem.failure(),
        },
    )
}

/// `Postgres.open_test_database(name)`.
#[must_use]
pub fn open_test_database(name: u64) -> Pair {
    let name = text::string(name);
    let opening: Waiting<Arc<dyn Database>> = Box::pin(async move {
        let pool: Arc<dyn Database> = opened(&name, 10).await?;
        Ok(pool)
    });
    database::open(opening)
}

/// `Postgres.remove_test_database(name)`, which also closes the connections to it.
#[must_use]
pub fn remove_test_database(name: u64) -> Pair {
    let name = text::string(name);
    let work = async move {
        let server = Server::open().await?;
        let text = format!("drop database if exists \"{name}\" with (force)");
        server.command(&text).await
    };
    let waited = reactor::wait_there(Work::Database, work);
    results::answer(waited, |removed| match removed {
        Ok(()) => results::ok_number(0),
        Err(problem) => problem.failure(),
    })
}

fn target() -> Result<Target, Problem> {
    match env::var(VARIABLE) {
        Ok(address) if !address.trim().is_empty() => Target::read(&address),
        Ok(_) | Err(_) => Err(Problem::NotConnected(HOW.to_owned())),
    }
}

/// Connections to a database on the server for tests.
async fn opened(name: &str, connections: u64) -> Result<Arc<Pool>, Problem> {
    let mut target = target()?;
    name.clone_into(&mut target.name);
    Pool::open(Settings::new(target, connections, WAIT, WITHIN)).await
}

/// The server for tests, with a connection to the database that its address names.
struct Server(Arc<Pool>);

impl Server {
    async fn open() -> Result<Server, Problem> {
        let name = target()?.name;
        Ok(Server(opened(&name, 2).await?))
    }

    async fn command(&self, text: &str) -> Result<(), Problem> {
        run(&self.0.take().await?, text, Place::Alone).await
    }

    /// The first column of the rows of a query.
    async fn names(&self, text: &str, values: &[Value]) -> Result<Vec<String>, Problem> {
        let ask = Ask {
            text,
            values,
            memory: &self.0.memory,
        };
        let answer = self.0.take().await?.work(ask, task(Place::Alone)).await?;
        let first = answer.rows.into_iter().filter_map(|row| {
            let Some(Value::Text(name)) = row.into_iter().next() else {
                return None;
            };
            Some(name)
        });
        Ok(first.collect())
    }

    /// Removes databases, but none that somebody uses.
    async fn remove(&self, which: &str) -> Result<(), Problem> {
        for name in self.names(which, &[]).await? {
            let drop = format!("drop database if exists \"{name}\"");
            self.command(&drop).await.ok();
        }
        Ok(())
    }

    /// Does what cannot be done while somebody is connected to a template, again until it can.
    async fn patiently(&self, text: &str) -> Result<(), Problem> {
        let until = Instant::now() + PATIENCE;
        loop {
            match self.command(text).await {
                Err(Problem::Rejected { code, .. })
                    if code == "55006" && Instant::now() < until =>
                {
                    time::sleep(Duration::from_millis(20)).await;
                }
                ended => return ended,
            }
        }
    }
}

fn task(place: Place) -> Task {
    Task {
        place,
        limit: LIMIT,
    }
}

async fn run(taken: &Taken, text: &str, place: Place) -> Result<(), Problem> {
    let command = Command {
        text,
        memory: &taken.pool.memory,
    };
    taken.work(command, task(place)).await
}

fn seconds() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// Makes a database for one test.
async fn created(migrations: &[Migration]) -> Result<String, Problem> {
    let server = Server::open().await?;
    let template = template_name(migrations);
    if !is_ready(&server, &template).await? {
        // The connection keeps the lock until the transaction ends with it.
        let alone = server.0.take().await?;
        run(&alone, "begin", Place::Inside).await?;
        run(&alone, ALONE, Place::Inside).await?;
        if !is_ready(&server, &template).await? {
            make(&server, &template, migrations).await?;
        }
        run(&alone, "commit", Place::Commit).await?;
    }
    if MADE.load(Ordering::Relaxed) == 0 {
        server.remove(LEFT).await?;
        let now = seconds();
        server
            .command(&format!("comment on database \"{template}\" is '{now}'"))
            .await
            .ok();
    }
    let number = MADE.fetch_add(1, Ordering::Relaxed);
    let name = format!("asterion_test_{}_{}_{number}", seconds(), process::id());
    server
        .patiently(&format!(
            "create database \"{name}\" template \"{template}\""
        ))
        .await?;
    Ok(name)
}

/// The name of the template with these migrations.
fn template_name(migrations: &[Migration]) -> String {
    let mut all = digest::Context::new(&digest::SHA256);
    for Migration { name, sql, runs } in migrations {
        let runs = match runs {
            Runs::InTransaction => "in a transaction",
            Runs::OneByOne => "one by one",
        };
        for text in [name, sql, runs] {
            all.update(&text.len().to_be_bytes());
            all.update(text.as_bytes());
        }
    }
    let mut name = "asterion_template_".to_owned();
    for byte in all.finish().as_ref().iter().take(12) {
        // Writing to a `String` cannot fail.
        write!(name, "{byte:02x}").ok();
    }
    name
}

/// Whether the template is there and has all its migrations. Only then it has a comment.
async fn is_ready(server: &Server, template: &str) -> Result<bool, Problem> {
    const READY: &str = "select datname::text from pg_catalog.pg_database where datname = $1 \
                         and pg_catalog.shobj_description(oid, 'pg_database') is not null";
    let found = server
        .names(READY, &[Value::Text(template.to_owned())])
        .await?;
    Ok(!found.is_empty())
}

/// Makes a template. Its comment, which says that it is ready, is the last thing that it gets.
async fn make(server: &Server, template: &str, all: &[Migration]) -> Result<(), Problem> {
    server.remove(OLD).await?;
    let begun = format!("drop database if exists \"{template}\" with (force)");
    server.command(&begun).await?;
    // Nothing that somebody put into the usual template gets into tests.
    let made = format!("create database \"{template}\" template template0");
    server.command(&made).await?;
    let pool = opened(template, 2).await?;
    let migrated = migrations::apply(&pool, all, LIMIT).await;
    Database::close(&*pool);
    drop(pool);
    if migrated.is_err() {
        server.command(&begun).await?;
    }
    migrated?;
    let now = seconds();
    server
        .command(&format!("comment on database \"{template}\" is '{now}'"))
        .await
}

#[cfg(test)]
mod tests {
    use asterion_runtime_database::{Migration, Runs};

    use super::template_name;

    // [PRG-224]
    #[test]
    fn the_name_of_a_template_changes_with_every_migration() {
        let migration = |name: &str, sql: &str| Migration {
            name: name.to_owned(),
            sql: sql.to_owned(),
            runs: Runs::InTransaction,
        };
        let one = template_name(&[migration("a", "b")]);
        assert_eq!(one.len(), "asterion_template_".len() + 24);
        assert_eq!(one, template_name(&[migration("a", "b")]));
        assert_ne!(one, template_name(&[migration("ab", "")]));
        assert_ne!(one, template_name(&[]));
        let alone = Migration {
            runs: Runs::OneByOne,
            ..migration("a", "b")
        };
        assert_ne!(one, template_name(&[alone]));
    }
}
