//! Opening a database: what comes from the program and goes back to it.

use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_database as database;
use asterion_runtime_database::{Database, Waiting};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::notes::{self, Level};
use asterion_runtime_values::text;

use super::places::Pool;
use super::settings::Settings;
use crate::address::Target;

/// `Postgres.open(url, connections, wait, within)`, with microseconds.
#[must_use]
pub fn open(url: u64, connections: u64, wait: u64, within: u64) -> Pair {
    let url = text::string(url);
    let opening: Waiting<Arc<dyn Database>> = Box::pin(async move {
        let settings = Settings::new(
            Target::read(&url)?,
            connections,
            Duration::from_micros(wait),
            Duration::from_micros(within),
        );
        let warning = settings.target.warning();
        let pool: Arc<dyn Database> = Pool::open(settings).await?;
        if let Some(warning) = warning {
            notes::say(Level::Warning, &warning);
        }
        Ok(pool)
    });
    database::open(opening)
}
