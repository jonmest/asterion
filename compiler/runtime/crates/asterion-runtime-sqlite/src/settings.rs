//! Which file, and how much of it to use.

use std::path::PathBuf;
use std::time::Duration;

use asterion_runtime_database::Problem;
use asterion_runtime_io::files;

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
            // One that no file can have is refused before it is opened.
            path: Some(files::path_of_text(&path).unwrap_or_else(|| PathBuf::from(path))),
            readers: usize::try_from(readers).unwrap_or(usize::MAX).clamp(1, 100),
            wait: wait.min(LONGEST),
            limit,
        }
    }

    /// What is wrong with a path that `SQLite` does not take for one of a file. An empty one is a database that is
    /// gone at the end, `:memory:` one in memory, and each connection would have its own.
    pub(crate) fn path_of_no_file(&self) -> Option<Problem> {
        let path = self.path.as_ref()?.to_str()?;
        let message = match path {
            "" => "the path of the database is empty: write the path of a file",
            ":memory:" => {
                "`:memory:` is not a file: write `with sqlite.in_memory` for a database that is \
                 only in memory"
            }
            _ if path.contains('\0') => "no path can have a zero character",
            _ => return None,
        };
        Some(Problem::BadValue(message.to_owned()))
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
