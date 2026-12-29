//! A schema of its own for each test.

use std::collections::BTreeSet;
use std::env;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use asterion_runtime_database::{Answer, Database, Problem, Statement, Value, Waiting};
use asterion_runtime_io::reactor;

use crate::address::Target;
use crate::pool::Pool;
use crate::tests::actor;

/// A schema on the server of the tests.
pub(super) struct Schema {
    name: &'static str,
    pub(super) address: String,
    pub(super) pool: Arc<Pool>,
}

/// The address of the server, if there is one.
pub(super) fn address() -> Option<String> {
    env::var("ASTERION_TEST_POSTGRES").ok()
}

/// The address of the pooler, if there is one.
pub(super) fn pooler() -> Option<String> {
    env::var("ASTERION_TEST_POOLER").ok()
}

/// An address with more words at its end.
pub(super) fn with(address: &str, words: &str) -> String {
    let mark = if address.contains('?') { '&' } else { '?' };
    format!("{address}{mark}{words}")
}

/// Waits for work of the client.
pub(super) fn wait<T>(work: impl Future<Output = T>) -> T {
    reactor::tokio().block_on(work)
}

pub(super) fn open(address: &str, connections: u64, limit: u64) -> Arc<Pool> {
    let target = Target::read(address).unwrap();
    actor::pool(actor::settings(target, connections, 5000, limit)).unwrap()
}

/// The names of the schemas that tests had.
static USED: Mutex<BTreeSet<&str>> = Mutex::new(BTreeSet::new());

/// Runs `test` with an empty schema, if there is a server.
pub(super) fn with_schema(name: &'static str, test: impl FnOnce(&Schema)) {
    let Some(address) = address() else {
        return;
    };
    // Two tests with one name would take the tables from each other now and then.
    let is_new = USED.lock().unwrap().insert(name);
    assert!(is_new, "two tests have the schema `{name}`");
    let words = format!("options=-csearch_path%3Dasterion_{name}");
    let address = with(&address, &words);
    let schema = Schema {
        name,
        pool: open(&address, 4, 20_000),
        address,
    };
    schema.drop();
    schema.run(&format!("create schema asterion_{name}"));
    test(&schema);
    schema.drop();
}

impl Schema {
    fn drop(&self) {
        self.run(&format!(
            "drop schema if exists asterion_{} cascade",
            self.name
        ));
    }

    /// Another pool of the same schema.
    pub(super) fn other(&self, connections: u64, limit: u64) -> Arc<Pool> {
        open(&self.address, connections, limit)
    }

    /// The same through this address in the place of the host and the port.
    pub(super) fn through(&self, place: &str) -> String {
        let (start, rest) = self.address.split_once('@').unwrap();
        let (_, end) = rest.split_once('/').unwrap();
        format!("{start}@{place}/{end}")
    }

    /// The host and the port of the server.
    pub(super) fn place(&self) -> String {
        let (_, rest) = self.address.split_once('@').unwrap();
        rest.split_once('/').unwrap().0.to_owned()
    }

    pub(super) fn run(&self, text: &str) -> Vec<Vec<Value>> {
        ask(&self.pool, text).unwrap_or_else(|problem| panic!("{text}: {problem:?}"))
    }

    pub(super) fn fails(&self, text: &str) -> Problem {
        ask(&self.pool, text).unwrap_err()
    }

    /// The only number of an answer.
    pub(super) fn number(&self, text: &str) -> i64 {
        number(&self.pool, text)
    }
}

/// The rows of a statement without values.
pub(super) fn ask(pool: &Arc<Pool>, text: &str) -> Result<Vec<Vec<Value>>, Problem> {
    wait(run(pool, text, vec![])).map(|answer| answer.rows)
}

pub(super) fn number(pool: &Arc<Pool>, text: &str) -> i64 {
    let rows = ask(pool, text).unwrap();
    let Some([Value::Whole(number)]) = rows.first().map(Vec::as_slice) else {
        panic!("{text}: {rows:?}");
    };
    *number
}

/// A statement whose values stand where a `?` is.
pub(super) fn statement(text: &str, values: Vec<Value>) -> Statement {
    let pieces: Vec<&str> = text.split('?').collect();
    Statement::new(&pieces, values)
}

pub(super) fn run(pool: &Arc<Pool>, text: &str, values: Vec<Value>) -> Waiting<Answer> {
    Arc::clone(pool).run(statement(text, values))
}

pub(super) fn text(text: &str) -> Value {
    Value::Text(text.to_owned())
}

pub(super) fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}
