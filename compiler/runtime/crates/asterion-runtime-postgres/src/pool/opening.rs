//! Opening a database: what comes from the program and goes back to it.

use std::sync::Arc;

use asterion_runtime_database as database;
use asterion_runtime_database::{Database, Waiting};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::console;

use super::places::Pool;
use super::settings::Settings;

/// `Postgres.open(options)`.
#[must_use]
pub fn open(options: u64) -> Pair {
    let settings = Settings::from_object(options);
    let opening: Waiting<Arc<dyn Database>> = Box::pin(async move {
        let settings = settings?;
        let warning = settings.target.warning();
        let pool: Arc<dyn Database> = Pool::open(settings).await?;
        if let Some(warning) = warning {
            console::print_error_line(warning.as_bytes());
        }
        Ok(pool)
    });
    database::open(opening)
}
