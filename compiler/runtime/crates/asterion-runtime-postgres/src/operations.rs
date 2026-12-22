//! The operations of `Postgres` (PRG-28). Each takes and gives back objects of the program, and
//! waits as every operation of the system does.

use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{text, values};

use crate::pool::{Pool, Usage};
use crate::problems::Problem;
use crate::sessions::{Isolation, Session};
use crate::settings::Settings;
use crate::value::{self, Value};

/// Things of one kind that are open, by their number.
struct Open<T> {
    handle: Handle,
    things: Mutex<BTreeMap<u64, Arc<T>>>,
}

static POOLS: Open<Pool> = Open {
    handle: Handle::Pool,
    things: Mutex::new(BTreeMap::new()),
};
static SESSIONS: Open<Session> = Open {
    handle: Handle::Transaction,
    things: Mutex::new(BTreeMap::new()),
};

impl<T> Open<T> {
    fn all(&self) -> MutexGuard<'_, BTreeMap<u64, Arc<T>>> {
        self.things.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps something, and gives back a new record of the program with its number and the
    /// `Held` that lets go of it when the last value refers to it.
    fn keep(&self, thing: Arc<T>) -> u64 {
        let number = handles::number(self.handle);
        let held = handles::held(self.handle, number);
        self.all().insert(number, thing);
        values::fields(0, &[number, held], 0b10)
    }

    /// What a record of the program stands for. Panics with `closed` if it is not open.
    fn find(&self, record: u64, closed: &str) -> Arc<T> {
        let found = self.all().get(&objects::field(record, 0)).map(Arc::clone);
        found.unwrap_or_else(|| failure::panic(closed))
    }

    fn remove(&self, record: u64) -> Option<Arc<T>> {
        self.all().remove(&objects::field(record, 0))
    }

    fn remove_number(&self, number: u64) -> Option<Arc<T>> {
        self.all().remove(&number)
    }
}

/// Waits for `work` on the threads of the reactor. The timers and connections in it can only be
/// made there, so the first poll, which is on the thread of the task, does nothing.
fn wait<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> Waited<T> {
    let mut is_there = false;
    let there = poll_fn(move |context| {
        if is_there {
            return Poll::Ready(());
        }
        is_there = true;
        context.waker().wake_by_ref();
        Poll::Pending
    });
    reactor::wait(Work::Database, async move {
        there.await;
        work.await
    })
}

/// The answer of an operation that can fail.
fn answer<T>(waited: Waited<Result<T, Problem>>, make: impl FnOnce(T) -> u64) -> Pair {
    results::answer(waited, |result| match result {
        Ok(value) => make(value),
        Err(problem) => problem.failure(),
    })
}

fn pool(record: u64) -> Arc<Pool> {
    POOLS.find(record, "the connections to the database were closed")
}

fn open_session(record: u64) -> Arc<Session> {
    let ended = "the transaction has ended";
    let found = SESSIONS.find(record, ended);
    if found.is_kept() {
        failure::panic(ended);
    }
    found
}

/// The transaction in an `Option[Transaction]`.
fn within(option: u64) -> Option<Arc<Session>> {
    (value::tag(option) == 0).then(|| open_session(objects::field(option, 0)))
}

/// `Postgres.open(options)`.
#[must_use]
pub fn open(options: u64) -> Pair {
    let settings = Settings::from_object(options);
    let waited = wait(async move { Pool::open(settings?).await });
    answer(waited, |pool| results::ok_object(POOLS.keep(pool)))
}

/// How much of the connections to each database is used now, in the order in which they were opened.
#[must_use]
pub fn usage() -> Vec<Usage> {
    let pools: Vec<_> = POOLS.all().values().map(Arc::clone).collect();
    pools.iter().map(|pool| pool.usage()).collect()
}

/// `Postgres.close(pool)`.
pub fn close(pool: u64) {
    match POOLS.remove(pool) {
        Some(pool) => pool.close(),
        None => failure::panic("the connections to the database were closed"),
    }
}

/// `Postgres.run(pool, within, query)`.
#[must_use]
pub fn run(pool: u64, within: u64, query: u64) -> Pair {
    let pool = self::pool(pool);
    let session = self::within(within);
    let (text, values) = statement(query);
    let waited = wait(async move {
        match session {
            Some(session) => session.run(&text, &values).await,
            None => pool.take().await?.link.run(&text, &values).await,
        }
    });
    answer(waited, |answer| results::ok_object(answer.object()))
}

/// The text of a `Query`, with `$1` for its first value, and its values.
fn statement(query: u64) -> (String, Vec<Value>) {
    let mut text = String::new();
    let pieces = value::elements(objects::field(query, 0));
    for (position, piece) in pieces.into_iter().enumerate() {
        if position > 0 {
            text.push('$');
            text.push_str(&position.to_string());
        }
        text.push_str(&text::string(piece));
    }
    let values = value::elements(objects::field(query, 1));
    (text, values.into_iter().map(Value::from_object).collect())
}

/// `Postgres.begin(pool, within, isolation)`.
#[must_use]
pub fn begin(pool: u64, within: u64, isolation: u64) -> Pair {
    let pool = self::pool(pool);
    let outer = self::within(within);
    let isolation = match value::tag(isolation) {
        0 => Isolation::AsSet,
        1 => Isolation::RepeatableRead,
        _ => Isolation::Serializable,
    };
    let waited = wait(async move {
        match outer {
            Some(outer) => outer.begin_inside(isolation).await,
            None => Session::begin(&pool, isolation).await,
        }
    });
    answer(waited, |session| {
        results::ok_object(SESSIONS.keep(Arc::new(session)))
    })
}

/// `Postgres.commit(transaction)`.
#[must_use]
pub fn commit(transaction: u64) -> Pair {
    let session = open_session(transaction);
    let waited = wait(async move { session.commit().await });
    answer(waited, |()| results::ok_number(0))
}

/// `Postgres.finish(transaction)`. The changes that were not committed are taken back when the
/// last operation of the transaction has ended.
pub fn finish(transaction: u64) {
    match SESSIONS.remove(transaction) {
        Some(session) => session.end(),
        None => failure::panic("the transaction has ended"),
    }
}

/// Lets go of a pool or a transaction whose last value went, if it is still open.
pub fn unused(handle: Handle, number: u64) {
    match handle {
        Handle::Pool => {
            if let Some(pool) = POOLS.remove_number(number) {
                pool.close();
            }
        }
        Handle::Transaction => {
            if let Some(session) = SESSIONS.remove_number(number) {
                session.end();
            }
        }
        Handle::File
        | Handle::Connection
        | Handle::Listener
        | Handle::Server
        | Handle::Stream
        | Handle::Asked
        | Handle::Writer => {}
    }
}
