//! `Options` of `std/sqlite`: which file, and how much of it to use.

use std::path::PathBuf;
use std::time::Duration;

use asterion_runtime_objects::objects;
use asterion_runtime_values::text;

/// The longest time that `SQLite` can wait for another program: it counts milliseconds in an `i32`.
const LONGEST: Duration = Duration::from_secs(1_000_000);

/// Which file, and how much of it to use.
#[derive(Debug, Clone)]
pub(crate) struct Settings {
    /// The file, or nothing for a database in memory.
    pub(crate) path: Option<PathBuf>,
    /// How many connections read at the same time.
    pub(crate) readers: usize,
    /// How long to wait for a connection, and for other programs.
    pub(crate) wait: Duration,
    /// How long one statement can take.
    pub(crate) limit: Duration,
}

impl Settings {
    /// The settings of an `Options` of the program.
    pub(crate) fn from_object(options: u64) -> Settings {
        let micros = |field: u32| Duration::from_micros(objects::field(options, field));
        Settings {
            path: Some(PathBuf::from(text::string(objects::field(options, 0)))),
            readers: usize::try_from(objects::field(options, 1))
                .unwrap_or(usize::MAX)
                .clamp(1, 1000),
            wait: micros(2).min(LONGEST),
            limit: micros(3),
        }
    }

    /// The settings of a database in memory.
    pub(crate) fn memory() -> Settings {
        Settings {
            path: None,
            readers: 0,
            wait: Duration::from_secs(10),
            limit: Duration::from_secs(30),
        }
    }
}
