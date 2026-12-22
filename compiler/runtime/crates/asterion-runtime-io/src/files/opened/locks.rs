//! Locks on files that are open. The system lets go of a lock when its file is closed, however the
//! program ends. A lock belongs to one open file, so two tasks of one program can also wait for each
//! other.

use std::fs::TryLockError;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::values;
use tokio::time;

use super::file::{OpenFile, file_of, with_file};
use crate::files::problems::{self, Failed};
use crate::reactor::{self, Work};
use crate::results;

/// How long a file that waits for a lock sleeps between two looks: twice as long each time.
const FIRST_WAIT: Duration = Duration::from_millis(1);

/// The longest of these times.
const LONGEST_WAIT: Duration = Duration::from_millis(50);

/// The variants of `Sharing`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sharing {
    Shared,
    Alone,
}

fn sharing_of(sharing: u64) -> Sharing {
    match values::tag(sharing) {
        0 => Sharing::Shared,
        _ => Sharing::Alone,
    }
}

/// Takes a lock, and says whether that worked.
fn take(file: &OpenFile, sharing: Sharing) -> Result<bool, Failed> {
    let taken = match sharing {
        Sharing::Shared => file.file.try_lock_shared(),
        Sharing::Alone => file.file.try_lock(),
    };
    match taken {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(file.failed("lock", &error)),
    }
}

/// `Files.try_lock(file, sharing)`.
#[must_use]
pub fn try_lock(file: u64, sharing: u64) -> Pair {
    let sharing = sharing_of(sharing);
    let work = move |file: &mut OpenFile| take(file, sharing);
    with_file(file, work, |taken| results::ok_number(u64::from(taken)))
}

/// `Files.lock(file, sharing)`. It looks again and again, because a thread that waits in the system
/// could not be stopped with its task.
#[must_use]
pub fn lock(file: u64, sharing: u64) -> Pair {
    let sharing = sharing_of(sharing);
    let file = file_of(file);
    let waited = reactor::wait_there(Work::File, async move {
        let mut pause = FIRST_WAIT;
        while !take_shared(&file, sharing)? {
            time::sleep(pause).await;
            pause = (pause * 2).min(LONGEST_WAIT);
        }
        Ok(())
    });
    results::answer(waited, |result| {
        problems::answer(result, |()| results::ok_number(0))
    })
}

fn take_shared(file: &Mutex<OpenFile>, sharing: Sharing) -> Result<bool, Failed> {
    take(
        &file.lock().unwrap_or_else(PoisonError::into_inner),
        sharing,
    )
}

/// `Files.unlock(file)`.
#[must_use]
pub fn unlock(file: u64) -> Pair {
    let work = |file: &mut OpenFile| {
        let freed = file.file.unlock();
        freed.map_err(|error| file.failed("unlock", &error))
    };
    with_file(file, work, |()| results::ok_number(0))
}
