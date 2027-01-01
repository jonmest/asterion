//! The operations that the system effects of all databases have (PRG-28, PRG-70). Each takes and
//! gives back objects of the program, and waits as every operation of the system does.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_io::handles::{self, Handle, HasHandle};
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values;
use asterion_runtime_values::text;

use crate::migrations::{Migration, Runs};
use crate::opened;
use crate::problems::Problem;
use crate::sessions::Isolation;
use crate::statements::Statement;
use crate::usage::Usage;
use crate::values::{self, Added, Answer, Value};

/// Work of a database that waits.
pub type Waiting<T> = Pin<Box<dyn Future<Output = Result<T, Problem>> + Send>>;

/// How a task waits for a database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// It is put aside, so that other tasks run, and can be cancelled meanwhile.
    Aside,
    /// It keeps its thread and cannot be cancelled, for code whose type does not say that it waits.
    Here,
}

/// A database that is open. The functions that start work are called on the thread of the task.
pub trait Database: Send + Sync {
    /// Runs a statement on its own.
    fn run(self: Arc<Self>, statement: Statement) -> Waiting<Answer>;

    /// Begins a transaction.
    fn begin(self: Arc<Self>, isolation: Isolation) -> Waiting<Arc<dyn Transaction>>;

    /// Runs a statement whose rows come in parts, all as they are at its start.
    fn open_rows(self: Arc<Self>, statement: Statement) -> Waiting<Arc<dyn Rows>>;

    /// Adds rows to a table, all or none.
    fn copy_rows(self: Arc<Self>, added: Added) -> Waiting<()>;

    /// Applies the migrations that the database does not have yet. Each can take `within`.
    fn migrate(self: Arc<Self>, all: Vec<Migration>, within: Duration) -> Waiting<()>;

    /// How a task waits for it.
    fn wait(&self) -> Wait;

    /// How much of its connections is used now, or `None` if it is only in memory.
    fn usage(&self) -> Option<Usage>;

    /// The server and its database, if nobody checks who answers there.
    fn unchecked(&self) -> Option<String> {
        None
    }

    /// Closes its connections.
    fn close(&self);
}

/// A transaction that has begun. Dropping it takes its changes back, unless it was committed.
pub trait Transaction: Send + Sync {
    /// Runs a statement in it.
    fn run(self: Arc<Self>, statement: Statement) -> Waiting<Answer>;

    /// Begins a transaction inside of it.
    fn begin(self: Arc<Self>, isolation: Isolation) -> Waiting<Arc<dyn Transaction>>;

    /// Runs a statement in it whose rows come in parts. Others can run between the parts.
    fn open_rows(self: Arc<Self>, statement: Statement) -> Waiting<Arc<dyn Rows>>;

    /// Adds rows to a table in it, all or none.
    fn copy_rows(self: Arc<Self>, added: Added) -> Waiting<()>;

    /// Keeps its changes.
    fn commit(self: Arc<Self>) -> Waiting<()>;

    /// How a task waits for it.
    fn wait(&self) -> Wait;

    /// How long it waited for a connection.
    fn waited(&self) -> Duration;

    /// Whether its changes were kept, so that it has ended.
    fn is_kept(&self) -> bool;

    /// Notes that the program does not use it any more.
    fn end(&self);
}

/// The rows of a statement, which come in parts. Dropping it ends the statement.
pub trait Rows: Send + Sync {
    /// The next rows, or `None` after the last ones. The first part is there even without a row,
    /// because it has the columns.
    fn next(self: Arc<Self>) -> Waiting<Option<Answer>>;

    /// How a task waits for it.
    fn wait(&self) -> Wait;
}

impl HasHandle for dyn Database {
    const HANDLE: Handle = Handle::Pool;
    const FIELD: u32 = 1;
}

impl HasHandle for dyn Transaction {
    const HANDLE: Handle = Handle::Transaction;
    const FIELD: u32 = 1;
}

impl HasHandle for dyn Rows {
    const HANDLE: Handle = Handle::Rows;
    const FIELD: u32 = 1;
}

/// The databases that are open, in the order in which they were opened, for whoever asks how much of them is used. A
/// statement does not look here.
static DATABASES: Mutex<Vec<Arc<dyn Database>>> = Mutex::new(Vec::new());

fn databases() -> MutexGuard<'static, Vec<Arc<dyn Database>>> {
    DATABASES.lock().unwrap_or_else(PoisonError::into_inner)
}

const CLOSED: &str = "the connections to the database were closed";
const ENDED: &str = "the transaction has ended";
const READ: &str = "the rows of this statement were already read to their end or closed";

/// Waits for the end of some work.
fn waited<T: Send + 'static>(wait: Wait, work: Waiting<T>) -> Waited<Result<T, Problem>> {
    match wait {
        Wait::Aside => reactor::wait(Work::Database, work),
        Wait::Here => Waited::Done(reactor::block_on(work)),
    }
}

/// The object with the result of an operation that can fail.
fn result<T>(result: Result<T, Problem>, make: impl FnOnce(T) -> u64) -> u64 {
    match result {
        Ok(value) => results::ok_object(make(value)),
        Err(problem) => problem.failure(),
    }
}

/// A transaction that is open.
type Shared = Arc<dyn Transaction>;

/// The transaction of a record, if it has not ended.
fn open_transaction(record: u64) -> Option<Shared> {
    handles::find::<dyn Transaction>(record).filter(|found| !found.is_kept())
}

/// The transaction in an `Option[Transaction]`, or `Err` if it has ended.
fn within(option: u64) -> Result<Option<Shared>, Ended> {
    let Some(transaction) = asterion_runtime_values::values::object_in(option) else {
        return Ok(None);
    };
    let found = open_transaction(transaction);
    found.map(Some).ok_or(Ended)
}

/// A transaction was used after its end, which is a panic.
struct Ended;

/// `open(..)` of each effect.
#[must_use]
pub fn open(opening: Waiting<Arc<dyn Database>>) -> Pair {
    let waited = reactor::wait(Work::Database, opening);
    results::answer(waited, |opened| result(opened, keep))
}

/// Keeps a database that is open, and gives back its `Pool`.
#[must_use]
pub fn keep(database: Arc<dyn Database>) -> u64 {
    databases().push(Arc::clone(&database));
    opened::keep(database, &[])
}

/// How much of the connections to each database is used now, in the order in which they were opened.
#[must_use]
pub fn usage() -> Vec<Usage> {
    let all = databases().clone();
    let usage = all.iter().filter_map(|database| database.usage());
    usage.collect()
}

/// `Postgres.unchecked(pool)`: an `Option` of the server and its database, if nobody checks who answers there.
#[must_use]
pub fn unchecked(database: u64) -> Pair {
    let Some(database) = handles::find::<dyn Database>(database) else {
        return failure::raised(CLOSED);
    };
    let server = database.unchecked();
    let value = server.map_or_else(text::none, |server| text::some_object(text::new(&server)));
    Pair { value, status: 0 }
}

/// `close(pool)`.
#[must_use]
pub fn close(database: u64) -> Pair {
    let Some(database) = handles::close::<dyn Database>(database) else {
        return failure::raised(CLOSED);
    };
    end(&database);
    results::unit()
}

/// Closes a database that no value stands for any more.
fn end(database: &Arc<dyn Database>) {
    databases().retain(|open| !Arc::ptr_eq(open, database));
    database.close();
}

/// Where a statement runs.
struct Place {
    database: Arc<dyn Database>,
    within: Option<Shared>,
}

impl Place {
    /// The place that a `Pool` and an `Option[Transaction]` stand for, or the panic of a program that
    /// uses one after its end.
    fn find(database: u64, within: u64) -> Result<Place, Pair> {
        let database =
            handles::find::<dyn Database>(database).ok_or_else(|| failure::raised(CLOSED))?;
        let within = self::within(within).map_err(|Ended| failure::raised(ENDED))?;
        Ok(Place { database, within })
    }

    /// Waits for work that can fail before it begins, as with a query that cannot be sent.
    fn waited<T: Send + 'static>(
        &self,
        work: Result<Waiting<T>, Problem>,
    ) -> Waited<Result<T, Problem>> {
        match work {
            Ok(work) => waited(self.database.wait(), work),
            Err(problem) => Waited::Done(Err(problem)),
        }
    }
}

/// `run_query(pool, within, query)`.
#[must_use]
pub fn run_query(database: u64, within: u64, query: u64) -> Pair {
    let place = match Place::find(database, within) {
        Ok(place) => place,
        Err(panic) => return panic,
    };
    let work = Statement::from_object(query).map(|statement| match &place.within {
        Some(transaction) => Arc::clone(transaction).run(statement),
        None => Arc::clone(&place.database).run(statement),
    });
    results::answer(place.waited(work), |answer| result(answer, Answer::object))
}

/// `open_rows(pool, within, query)`.
#[must_use]
pub fn open_rows(database: u64, within: u64, query: u64) -> Pair {
    let place = match Place::find(database, within) {
        Ok(place) => place,
        Err(panic) => return panic,
    };
    let work = Statement::from_object(query).map(|statement| match &place.within {
        Some(transaction) => Arc::clone(transaction).open_rows(statement),
        None => Arc::clone(&place.database).open_rows(statement),
    });
    results::answer(place.waited(work), |opened| {
        result(opened, |rows| opened::keep(rows, &[]))
    })
}

/// `next_rows(rows)`: the next part, or `None` after the last one.
#[must_use]
pub fn next_rows(rows: u64) -> Pair {
    let Some(rows) = handles::find::<dyn Rows>(rows) else {
        return failure::raised(READ);
    };
    let waited = waited(rows.wait(), rows.next());
    results::answer(waited, |part| {
        result(part, |part| match part {
            Some(answer) => asterion_runtime_values::values::some_object(answer.object()),
            None => asterion_runtime_values::values::none_object(),
        })
    })
}

/// `close_rows(rows)`. The statement ends when nothing uses it any more.
#[must_use]
pub fn close_rows(rows: u64) -> Pair {
    drop(handles::close::<dyn Rows>(rows));
    results::unit()
}

/// `copy_rows(pool, within, table, columns, rows)`.
#[must_use]
pub fn copy_rows(database: u64, within: u64, table: u64, columns: u64, rows: u64) -> Pair {
    let place = match Place::find(database, within) {
        Ok(place) => place,
        Err(panic) => return panic,
    };
    let added = Added {
        table: text::string(table),
        columns: values::elements(columns)
            .into_iter()
            .map(text::string)
            .collect(),
        rows: values::elements(rows).into_iter().map(row).collect(),
    };
    let work = match &place.within {
        Some(transaction) => Arc::clone(transaction).copy_rows(added),
        None => Arc::clone(&place.database).copy_rows(added),
    };
    results::answer(place.waited(Ok(work)), done)
}

fn row(row: u64) -> Vec<Value> {
    let values = values::elements(row).into_iter();
    values.map(Value::from_object).collect()
}

/// The object with the result of an operation that gives nothing.
fn done(ended: Result<(), Problem>) -> u64 {
    match ended {
        Ok(()) => results::ok_number(0),
        Err(problem) => problem.failure(),
    }
}

/// `apply(pool, migrations, within)`, with the microseconds that each migration can take.
#[must_use]
pub fn apply(database: u64, migrations: u64, within: u64) -> Pair {
    let Some(database) = handles::find::<dyn Database>(database) else {
        return failure::raised(CLOSED);
    };
    let wait = database.wait();
    let work = database.migrate(self::migrations(migrations), Duration::from_micros(within));
    results::answer(waited(wait, work), done)
}

/// The migrations of an `Array[Migration]`.
#[must_use]
pub fn migrations(migrations: u64) -> Vec<Migration> {
    let all = values::elements(migrations).into_iter();
    all.map(|migration| Migration {
        name: text::string(objects::field(migration, 0)),
        sql: text::string(objects::field(migration, 1)),
        runs: match values::tag(objects::field(migration, 2)) {
            0 => Runs::InTransaction,
            _ => Runs::OneByOne,
        },
    })
    .collect()
}

/// `begin(pool, within, isolation, read_only)`.
#[must_use]
pub fn begin(database: u64, within: u64, isolation: u64, read_only: u64) -> Pair {
    let place = match Place::find(database, within) {
        Ok(place) => place,
        Err(panic) => return panic,
    };
    let isolation = match (values::tag(isolation), read_only != 0) {
        (0, false) => Isolation::Standard,
        (1, false) => Isolation::RepeatableRead,
        (_, false) => Isolation::Serializable,
        (0 | 1, true) => Isolation::ReadOnly,
        (_, true) => Isolation::SerializableReadOnly,
    };
    let work = match &place.within {
        Some(outer) => Arc::clone(outer).begin(isolation),
        None => Arc::clone(&place.database).begin(isolation),
    };
    results::answer(place.waited(Ok(work)), |begun| {
        result(begun, |begun| {
            let waited = u64::try_from(begun.waited().as_micros()).unwrap_or(u64::MAX);
            opened::keep(begun, &[waited])
        })
    })
}

/// `commit(transaction)`.
#[must_use]
pub fn commit(transaction: u64) -> Pair {
    let Some(transaction) = open_transaction(transaction) else {
        return failure::raised(ENDED);
    };
    results::answer(waited(transaction.wait(), transaction.commit()), done)
}

/// `finish(transaction)`. The changes that were not committed are taken back when the last
/// operation of the transaction has ended.
#[must_use]
pub fn finish(transaction: u64) -> Pair {
    let Some(transaction) = handles::close::<dyn Transaction>(transaction) else {
        return failure::raised(ENDED);
    };
    transaction.end();
    results::unit()
}

/// Lets go of something of a database whose `Held` has no reference any more, if it is still open.
pub fn unused(handle: Handle, held: u64) {
    match handle {
        Handle::Pool => {
            if let Some(database) = handles::take_back::<dyn Database>(held) {
                end(&database);
            }
        }
        Handle::Transaction => {
            if let Some(transaction) = handles::take_back::<dyn Transaction>(held) {
                transaction.end();
            }
        }
        Handle::Rows => drop(handles::take_back::<dyn Rows>(held)),
        Handle::File
        | Handle::Walk
        | Handle::Watch
        | Handle::Connection
        | Handle::Listener
        | Handle::Server
        | Handle::Stream
        | Handle::Asked
        | Handle::Writer
        | Handle::GrpcServer
        | Handle::GrpcCall
        | Handle::Listening
        | Handle::Process => {}
    }
}
