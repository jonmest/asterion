//! The operations that the system effects of all databases have (PRG-28, PRG-70). Each takes and
//! gives back objects of the program, and waits as every operation of the system does.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use crate::problems::Problem;
use crate::sessions::Isolation;
use crate::usage::Usage;
use crate::values::{self, Added, Answer, Migration, Statement};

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
    fn open_rows(self: Arc<Self>, _: Statement) -> Waiting<Arc<dyn Rows>> {
        unfinished(ROWS)
    }

    /// Adds rows to a table, all or none.
    fn copy_rows(self: Arc<Self>, _: Added) -> Waiting<()> {
        unfinished(COPY)
    }

    /// Applies the migrations that the database does not have yet. Each can take `within`.
    fn migrate(self: Arc<Self>, _: Vec<Migration>, _: Duration) -> Waiting<()> {
        unfinished(MIGRATE)
    }

    /// How a task waits for it.
    fn wait(&self) -> Wait;

    /// How much of its connections is used now, or `None` if it is only in memory.
    fn usage(&self) -> Option<Usage>;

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
}

/// What a client of a database may not do yet.
pub(crate) const ROWS: &str = "reading rows in parts";
pub(crate) const COPY: &str = "adding many rows at once";
const MIGRATE: &str = "applying migrations from files";

/// The end of an operation that the client of a database does not have yet.
fn unfinished<T: Send + 'static>(what: &'static str) -> Waiting<T> {
    Box::pin(async move { Err(Problem::unfinished(what)) })
}

/// Things of one kind that are open, by their number.
struct Open<T: ?Sized> {
    handle: Handle,
    things: Mutex<BTreeMap<u64, Arc<T>>>,
}

static DATABASES: Open<dyn Database> = Open {
    handle: Handle::Pool,
    things: Mutex::new(BTreeMap::new()),
};
static TRANSACTIONS: Open<dyn Transaction> = Open {
    handle: Handle::Transaction,
    things: Mutex::new(BTreeMap::new()),
};

impl<T: ?Sized> Open<T> {
    fn all(&self) -> MutexGuard<'_, BTreeMap<u64, Arc<T>>> {
        self.things.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps something, and gives back a new record of the program with its number and the
    /// `Held` that lets go of it when the last value refers to it.
    fn keep(&self, thing: Arc<T>) -> u64 {
        let number = handles::number(self.handle);
        let held = handles::held(self.handle, number);
        self.all().insert(number, thing);
        values::numbered(number, held)
    }

    /// What a record of the program stands for, if it is open.
    fn find(&self, record: u64) -> Option<Arc<T>> {
        self.all().get(&objects::field(record, 0)).map(Arc::clone)
    }

    fn remove(&self, number: u64) -> Option<Arc<T>> {
        self.all().remove(&number)
    }
}

const CLOSED: &str = "the connections to the database were closed";
const ENDED: &str = "the transaction has ended";

/// Waits for the end of some work.
fn waited<T: Send + 'static>(wait: Wait, work: Waiting<T>) -> Waited<Result<T, Problem>> {
    match wait {
        Wait::Aside => reactor::wait_there(Work::Database, work),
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
    TRANSACTIONS.find(record).filter(|found| !found.is_kept())
}

/// The transaction in an `Option[Transaction]`, or `Err` if it has ended.
fn within(option: u64) -> Result<Option<Shared>, Ended> {
    if values::tag(option) != 0 {
        return Ok(None);
    }
    let found = open_transaction(objects::field(option, 0));
    found.map(Some).ok_or(Ended)
}

/// A transaction was used after its end, which is a panic.
struct Ended;

/// `open(options)` of each effect.
#[must_use]
pub fn open(opening: Waiting<Arc<dyn Database>>) -> Pair {
    let waited = reactor::wait_there(Work::Database, opening);
    results::answer(waited, |opened| result(opened, keep))
}

/// Keeps a database that is open, and gives back its `Pool`.
#[must_use]
pub fn keep(database: Arc<dyn Database>) -> u64 {
    DATABASES.keep(database)
}

/// How much of the connections to each database is used now, in the order in which they were opened.
#[must_use]
pub fn usage() -> Vec<Usage> {
    let databases: Vec<_> = DATABASES.all().values().map(Arc::clone).collect();
    let usage = databases.iter().filter_map(|database| database.usage());
    usage.collect()
}

/// `close(pool)`.
#[must_use]
pub fn close(database: u64) -> Pair {
    let Some(database) = DATABASES.remove(objects::field(database, 0)) else {
        return failure::raised(CLOSED);
    };
    database.close();
    results::unit()
}

/// `run(pool, within, query)`.
#[must_use]
pub fn run(database: u64, within: u64, query: u64) -> Pair {
    let Some(database) = DATABASES.find(database) else {
        return failure::raised(CLOSED);
    };
    let Ok(within) = self::within(within) else {
        return failure::raised(ENDED);
    };
    let statement = Statement::from_object(query);
    let wait = database.wait();
    let work = match within {
        Some(transaction) => transaction.run(statement),
        None => database.run(statement),
    };
    results::answer(waited(wait, work), |answer| {
        result(answer, |answer| answer.object())
    })
}

/// `begin(pool, within, isolation)`.
#[must_use]
pub fn begin(database: u64, within: u64, isolation: u64) -> Pair {
    let Some(database) = DATABASES.find(database) else {
        return failure::raised(CLOSED);
    };
    let Ok(within) = self::within(within) else {
        return failure::raised(ENDED);
    };
    let isolation = match values::tag(isolation) {
        0 => Isolation::AsSet,
        1 => Isolation::RepeatableRead,
        2 => Isolation::Serializable,
        3 => Isolation::ReadOnly,
        _ => Isolation::Migrating,
    };
    let wait = database.wait();
    let work = match within {
        Some(outer) => outer.begin(isolation),
        None => database.begin(isolation),
    };
    results::answer(waited(wait, work), |begun| {
        result(begun, |begun| TRANSACTIONS.keep(begun))
    })
}

/// `commit(transaction)`.
#[must_use]
pub fn commit(transaction: u64) -> Pair {
    let Some(transaction) = open_transaction(transaction) else {
        return failure::raised(ENDED);
    };
    let waited = waited(transaction.wait(), transaction.commit());
    results::answer(waited, |ended| match ended {
        Ok(()) => results::ok_number(0),
        Err(problem) => problem.failure(),
    })
}

/// `finish(transaction)`. The changes that were not committed are taken back when the last
/// operation of the transaction has ended.
#[must_use]
pub fn finish(transaction: u64) -> Pair {
    let Some(transaction) = TRANSACTIONS.remove(objects::field(transaction, 0)) else {
        return failure::raised(ENDED);
    };
    transaction.end();
    results::unit()
}

/// Lets go of a database or a transaction whose last value went, if it is still open.
pub fn unused(handle: Handle, number: u64) {
    match handle {
        Handle::Pool => {
            if let Some(database) = DATABASES.remove(number) {
                database.close();
            }
        }
        Handle::Transaction => {
            if let Some(transaction) = TRANSACTIONS.remove(number) {
                transaction.end();
            }
        }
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
        | Handle::Process => {}
    }
}
