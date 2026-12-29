//! Whose turn it is to run the statements of a migration that is not in a transaction. `SQLite` keeps nobody out
//! between them, and two programs that start together would both run them, or be in each other's way.
//!
//! A file beside the database has a lock of the system meanwhile, which is gone with the program that has it, however
//! it ends. It is not the file of the database: whoever closes that a second time takes away the locks that `SQLite`
//! has on it.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_database::Problem;

/// What the name of the file has behind that of the database.
const ENDING: &str = "-migrating";

/// How long to wait before the lock is tried again.
const BETWEEN_TRIES: Duration = Duration::from_millis(10);

/// The turn of this program, until it is dropped.
pub(crate) struct Turn {
    /// Has the lock.
    _file: File,
    path: PathBuf,
}

impl Drop for Turn {
    fn drop(&mut self) {
        // Whoever waits for the lock sees that the file is another one now, or gone.
        fs::remove_file(&self.path).ok();
    }
}

impl Turn {
    /// Waits for the turn at the database `path`, for at most `within`.
    pub(crate) fn take(path: &Path, within: Duration) -> Result<Turn, Problem> {
        // Programs can have the same database by several paths.
        let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let mut name = OsString::from(path);
        name.push(ENDING);
        let path = PathBuf::from(name);
        let began = Instant::now();
        loop {
            match locked(&path) {
                Ok(Some(file)) => return Ok(Turn { _file: file, path }),
                Ok(None) if began.elapsed() >= within => {
                    return Err(Problem::TimedOut(
                        "another program runs a migration of this database".to_owned(),
                    ));
                }
                Ok(None) => thread::sleep(BETWEEN_TRIES),
                Err(error) => {
                    let path = path.display();
                    return Err(Problem::NotConnected(format!(
                        "`{path}`, which keeps other programs out during a migration, cannot be made: {error}"
                    )));
                }
            }
        }
    }
}

/// The file with a lock, or nothing if somebody else has it.
fn locked(path: &Path) -> io::Result<Option<File>> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(TryLockError::Error(error)) => return Err(error),
    }
    // The one before may have removed it after it was opened here. Then the lock is one of a file that nobody finds.
    let is_same = fs::metadata(path).is_ok_and(|there| {
        file.metadata()
            .is_ok_and(|own| (own.dev(), own.ino()) == (there.dev(), there.ino()))
    });
    Ok(is_same.then_some(file))
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::process;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    use asterion_runtime_database::Problem;

    use super::Turn;

    // [PRG-70], [PRG-222]
    #[test]
    fn one_at_a_time_has_the_turn_and_nothing_is_left() {
        let path = env::temp_dir().join(format!("asterion-turn-{}.db", process::id()));
        let inside = AtomicUsize::new(0);
        let take_turns = || {
            for _ in 0..20 {
                let turn = Turn::take(&path, Duration::from_secs(60)).unwrap();
                assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0);
                thread::sleep(Duration::from_micros(200));
                inside.fetch_sub(1, Ordering::SeqCst);
                drop(turn);
            }
        };
        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(take_turns);
            }
        });
        let turn = Turn::take(&path, Duration::ZERO).unwrap();
        let second = Turn::take(&path, Duration::from_millis(30));
        assert!(matches!(second, Err(Problem::TimedOut(_))));
        drop(turn);
        let left = path.with_extension("db-migrating");
        assert!(!fs::exists(left).unwrap());
    }
}
