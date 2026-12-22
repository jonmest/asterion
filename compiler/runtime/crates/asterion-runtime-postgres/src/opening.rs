//! Opening a database: what comes from the program and goes back to it.

use std::sync::Arc;

use asterion_runtime_database as database;
use asterion_runtime_database::{Database, Waiting};
use asterion_runtime_objects::pair::Pair;

use crate::pool::Pool;
use crate::settings::Settings;

/// `Postgres.open(options)`.
#[must_use]
pub fn open(options: u64) -> Pair {
    let settings = Settings::from_object(options);
    let opening: Waiting<Arc<dyn Database>> = Box::pin(async move {
        let pool: Arc<dyn Database> = Pool::open(settings?).await?;
        Ok(pool)
    });
    database::open(opening)
}
