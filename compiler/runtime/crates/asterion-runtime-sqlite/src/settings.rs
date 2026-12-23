//! Which file, and how much of it to use.

use std::path::PathBuf;
use std::time::Duration;

use crate::problems::LONGEST;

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
    /// The settings of `Sqlite.open`.
    pub(crate) fn new(path: String, readers: u64, wait: Duration, limit: Duration) -> Settings {
        Settings {
            path: Some(PathBuf::from(path)),
            readers: usize::try_from(readers).unwrap_or(usize::MAX).clamp(1, 100),
            wait: wait.min(LONGEST),
            limit,
        }
    }

    /// The settings of a database in memory.
    pub(crate) fn memory() -> Settings {
        Settings {
            path: None,
            readers: 0,
            wait: Duration::from_secs(5),
            limit: Duration::from_secs(30),
        }
    }
}
