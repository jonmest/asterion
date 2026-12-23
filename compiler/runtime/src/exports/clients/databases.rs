//! The clients of Postgres and `SQLite` (PRG-28, PRG-70), which only a start program with the feature
//! `full` has. `asterion` gives that one to a program that performs an operation of `Postgres` or
//! `Sqlite`, or that uses a database in memory. All but opening is the same for both.

#[cfg(feature = "full")]
use asterion_runtime_database as database;
use asterion_runtime_inspect::Pool;
use asterion_runtime_objects::pair::Pair;
#[cfg(feature = "full")]
use asterion_runtime_postgres as postgres;
#[cfg(feature = "full")]
use asterion_runtime_sqlite as sqlite;

pub(crate) extern "C" fn ast_postgres_open(options: u64) -> Pair {
    postgres::open(options)
}

pub(crate) extern "C" fn ast_sqlite_open(options: u64) -> Pair {
    sqlite::open(options)
}

pub(crate) extern "C" fn ast_database_run(pool: u64, within: u64, query: u64) -> Pair {
    database::run(pool, within, query)
}

pub(crate) extern "C" fn ast_database_begin(pool: u64, within: u64, isolation: u64) -> Pair {
    database::begin(pool, within, isolation)
}

pub(crate) extern "C" fn ast_database_commit(transaction: u64) -> Pair {
    database::commit(transaction)
}

pub(crate) extern "C" fn ast_database_finish(transaction: u64) -> Pair {
    database::finish(transaction)
}

pub(crate) extern "C" fn ast_database_close(pool: u64) -> Pair {
    database::close(pool)
}

pub(crate) extern "C" fn ast_sqlite_memory() -> u64 {
    sqlite::memory()
}

/// How much of the connections to each database is used now, for `Inspect.numbers()`.
pub(crate) fn pools() -> Vec<Pool> {
    let usage = database::usage().into_iter();
    let pools = usage.map(|usage| Pool {
        address: usage.address,
        connections: usage.connections,
        busy: usage.busy,
        waiting: usage.waiting,
        most: usage.most,
    });
    pools.collect()
}

/// What a start program without the clients has of them: `open` fails, so nothing else is reached.
#[cfg(not(feature = "full"))]
mod postgres {
    use asterion_runtime_io::results;
    use asterion_runtime_objects::pair::Pair;

    pub(super) const MISSING: &str = "this start program has no client of a database";

    pub(super) fn open(_: u64) -> Pair {
        // The variant `NotConnected` of `DatabaseError`.
        let value = results::err(results::problem(0, Some(MISSING)));
        Pair { value, status: 0 }
    }
}

#[cfg(not(feature = "full"))]
mod sqlite {
    use asterion_runtime_panics::failure;

    pub(super) use super::postgres::open;

    pub(super) fn memory() -> u64 {
        failure::panic(super::postgres::MISSING)
    }
}

#[cfg(not(feature = "full"))]
mod database {
    use asterion_runtime_inspect::Pool;
    use asterion_runtime_objects::pair::Pair;
    use asterion_runtime_panics::failure;

    use super::postgres::MISSING;

    pub(super) fn usage() -> Vec<Pool> {
        Vec::new()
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

    pub(super) fn finish(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn close(_: u64) -> Pair {
        failure::panic(MISSING)
    }
}
