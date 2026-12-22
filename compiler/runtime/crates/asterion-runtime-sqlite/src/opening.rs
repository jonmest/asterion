//! Opening a database: what comes from the program and goes back to it.

use std::sync::Arc;

use asterion_runtime_database as database;
use asterion_runtime_database::{Database, Problem, Waiting};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use crate::pool::Pool;
use crate::settings::Settings;

/// `Sqlite.open(options)`.
#[must_use]
pub fn open(options: u64) -> Pair {
    let settings = Settings::from_object(options);
    let opening: Waiting<Arc<dyn Database>> = Box::pin(async move {
        let pool: Arc<dyn Database> = Pool::open(settings).await?;
        Ok(pool)
    });
    database::open(opening)
}

/// A new database in memory, as the `Pool` of the program.
#[must_use]
pub fn memory() -> u64 {
    match Pool::memory() {
        Ok(pool) => database::keep(pool),
        Err(problem) => failure::panic(Problem::message(&problem)),
    }
}
