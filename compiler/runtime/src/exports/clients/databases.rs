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

pub(crate) extern "C" fn ast_postgres_open(
    url: u64,
    connections: u64,
    wait: u64,
    within: u64,
) -> Pair {
    postgres::open(url, connections, wait, within)
}

pub(crate) extern "C" fn ast_postgres_unchecked(pool: u64) -> Pair {
    database::unchecked(pool)
}

pub(crate) extern "C" fn ast_postgres_create_test_database(migrations: u64) -> Pair {
    postgres::create_test_database(migrations)
}

pub(crate) extern "C" fn ast_postgres_open_test_database(name: u64) -> Pair {
    postgres::open_test_database(name)
}

pub(crate) extern "C" fn ast_postgres_remove_test_database(name: u64) -> Pair {
    postgres::remove_test_database(name)
}

pub(crate) extern "C" fn ast_postgres_start_listening(url: u64, channel: u64) -> Pair {
    postgres::start_listening(url, channel)
}

pub(crate) extern "C" fn ast_postgres_next_notification(listening: u64) -> Pair {
    postgres::next_notification(listening)
}

pub(crate) extern "C" fn ast_postgres_stop_listening(listening: u64) -> Pair {
    postgres::stop_listening(listening)
}

pub(crate) extern "C" fn ast_sqlite_open(path: u64, readers: u64, wait: u64, within: u64) -> Pair {
    sqlite::open(path, readers, wait, within)
}

pub(crate) extern "C" fn ast_sqlite_memory() -> u64 {
    sqlite::memory()
}

pub(crate) extern "C" fn ast_database_run_query(pool: u64, within: u64, query: u64) -> Pair {
    database::run_query(pool, within, query)
}

pub(crate) extern "C" fn ast_database_open_rows(pool: u64, within: u64, query: u64) -> Pair {
    database::open_rows(pool, within, query)
}

pub(crate) extern "C" fn ast_database_next_rows(rows: u64) -> Pair {
    database::next_rows(rows)
}

pub(crate) extern "C" fn ast_database_close_rows(rows: u64) -> Pair {
    database::close_rows(rows)
}

pub(crate) extern "C" fn ast_database_copy_rows(
    pool: u64,
    within: u64,
    table: u64,
    columns: u64,
    rows: u64,
) -> Pair {
    database::copy_rows(pool, within, table, columns, rows)
}

pub(crate) extern "C" fn ast_database_apply(pool: u64, migrations: u64, within: u64) -> Pair {
    database::apply(pool, migrations, within)
}

pub(crate) extern "C" fn ast_database_begin(
    pool: u64,
    within: u64,
    isolation: u64,
    read_only: u64,
) -> Pair {
    database::begin(pool, within, isolation, read_only)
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

/// What a start program without the clients has of them: nothing opens, so nothing else is reached.
#[cfg(not(feature = "full"))]
mod missing {
    use asterion_runtime_io::results;
    use asterion_runtime_objects::pair::Pair;
    use asterion_runtime_panics::failure;

    pub(super) const MISSING: &str = "this start program has no client of a database";

    pub(super) fn failed() -> Pair {
        // The variant `NotConnected` of `DatabaseError`.
        let value = results::err(results::problem(0, Some(MISSING)));
        Pair { value, status: 0 }
    }

    pub(super) fn never() -> Pair {
        failure::panic(MISSING)
    }
}

#[cfg(not(feature = "full"))]
mod postgres {
    use asterion_runtime_objects::pair::Pair;

    use super::missing;

    pub(super) fn open(_: u64, _: u64, _: u64, _: u64) -> Pair {
        missing::failed()
    }

    pub(super) fn create_test_database(_: u64) -> Pair {
        missing::failed()
    }

    pub(super) fn open_test_database(_: u64) -> Pair {
        missing::failed()
    }

    pub(super) fn remove_test_database(_: u64) -> Pair {
        missing::failed()
    }

    pub(super) fn start_listening(_: u64, _: u64) -> Pair {
        missing::failed()
    }

    pub(super) fn next_notification(_: u64) -> Pair {
        missing::never()
    }

    pub(super) fn stop_listening(_: u64) -> Pair {
        missing::never()
    }
}

#[cfg(not(feature = "full"))]
mod sqlite {
    use asterion_runtime_objects::pair::Pair;
    use asterion_runtime_panics::failure;

    use super::missing;

    pub(super) fn open(_: u64, _: u64, _: u64, _: u64) -> Pair {
        missing::failed()
    }

    pub(super) fn memory() -> u64 {
        failure::panic(missing::MISSING)
    }
}

#[cfg(not(feature = "full"))]
mod database {
    use asterion_runtime_inspect::Pool;
    use asterion_runtime_objects::pair::Pair;

    use super::missing;

    pub(super) fn unchecked(_: u64) -> Pair {
        missing::failed()
    }

    pub(super) fn usage() -> Vec<Pool> {
        Vec::new()
    }

    pub(super) fn run_query(_: u64, _: u64, _: u64) -> Pair {
        missing::never()
    }

    pub(super) fn open_rows(_: u64, _: u64, _: u64) -> Pair {
        missing::never()
    }

    pub(super) fn next_rows(_: u64) -> Pair {
        missing::never()
    }

    pub(super) fn close_rows(_: u64) -> Pair {
        missing::never()
    }

    pub(super) fn copy_rows(_: u64, _: u64, _: u64, _: u64, _: u64) -> Pair {
        missing::never()
    }

    pub(super) fn apply(_: u64, _: u64, _: u64) -> Pair {
        missing::never()
    }

    pub(super) fn begin(_: u64, _: u64, _: u64, _: u64) -> Pair {
        missing::never()
    }

    pub(super) fn commit(_: u64) -> Pair {
        missing::never()
    }

    pub(super) fn finish(_: u64) -> Pair {
        missing::never()
    }

    pub(super) fn close(_: u64) -> Pair {
        missing::never()
    }
}
