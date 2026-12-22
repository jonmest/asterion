//! The client of Postgres (PRG-28), which only a start program with the feature `postgres` has.
//! `asterion` gives that one to a program that performs an operation of `Postgres`.

use asterion_runtime_inspect::Pool;
use asterion_runtime_objects::pair::Pair;
#[cfg(feature = "postgres")]
use asterion_runtime_postgres as client;

pub(crate) extern "C" fn ast_postgres_open(options: u64) -> Pair {
    client::open(options)
}

pub(crate) extern "C" fn ast_postgres_run(pool: u64, within: u64, query: u64) -> Pair {
    client::run(pool, within, query)
}

pub(crate) extern "C" fn ast_postgres_begin(pool: u64, within: u64, isolation: u64) -> Pair {
    client::begin(pool, within, isolation)
}

pub(crate) extern "C" fn ast_postgres_commit(transaction: u64) -> Pair {
    client::commit(transaction)
}

pub(crate) extern "C" fn ast_postgres_finish(transaction: u64) {
    client::finish(transaction);
}

pub(crate) extern "C" fn ast_postgres_close(pool: u64) {
    client::close(pool);
}

/// How much of the connections to each database is used now, for `Inspect.numbers()`.
pub(super) fn pools() -> Vec<Pool> {
    let usage = client::usage().into_iter();
    let pools = usage.map(|usage| Pool {
        address: usage.address,
        connections: usage.connections,
        busy: usage.busy,
        waiting: usage.waiting,
        most: usage.most,
    });
    pools.collect()
}

/// What a start program without the client has of it: `open` fails, so nothing else is reached.
#[cfg(not(feature = "postgres"))]
mod client {
    use asterion_runtime_inspect::Pool;
    use asterion_runtime_io::results;
    use asterion_runtime_objects::pair::Pair;
    use asterion_runtime_panics::failure;

    const MISSING: &str = "this start program has no client of Postgres";

    pub(super) fn usage() -> Vec<Pool> {
        Vec::new()
    }

    pub(super) fn open(_: u64) -> Pair {
        // The variant `NotConnected` of `DatabaseError`.
        let value = results::err(results::problem(0, Some(MISSING)));
        Pair { value, status: 0 }
    }

    pub(super) fn run(_: u64, _: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn begin(_: u64, _: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn commit(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn finish(_: u64) {
        failure::panic(MISSING);
    }

    pub(super) fn close(_: u64) {
        failure::panic(MISSING);
    }
}
