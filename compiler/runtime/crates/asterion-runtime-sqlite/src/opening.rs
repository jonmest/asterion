//! Opening a database: what comes from the program and goes back to it.

use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_database as database;
use asterion_runtime_database::{Database, Problem, Waiting};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::text;

use crate::pool::Pool;
use crate::settings::Settings;

/// `Sqlite.open(path, readers, wait, within)`, with microseconds.
#[must_use]
pub fn open(path: u64, readers: u64, wait: u64, within: u64) -> Pair {
    let settings = Settings::new(
        text::string(path),
        readers,
        Duration::from_micros(wait),
        Duration::from_micros(within),
    );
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
