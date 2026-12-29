//! Locks on files that are open. The system lets go of a lock when its file is closed, however the
//! program ends. A lock belongs to one open file, so two tasks of one program can also wait for each
//! other.

use std::fs::TryLockError;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::values;
use tokio::time;

use super::file::{CLOSED, LockKind, OpenFile, file_of, with_file};
use crate::files::problems::{self, Failed, FileProblem};
use crate::reactor::{self, Work};
use crate::results;

/// How long a file that waits for a lock sleeps between two looks: twice as long each time.
const FIRST_WAIT: Duration = Duration::from_millis(1);

/// The longest of these times.
const LONGEST_WAIT: Duration = Duration::from_millis(50);

fn kind_of(kind: u64) -> LockKind {
    match values::tag(kind) {
        0 => LockKind::Shared,
        _ => LockKind::Alone,
    }
}

/// Takes a lock, and says whether that worked. For another kind of lock, the system first lets go of the one that the
/// file has, so if it did not work, the file has none.
fn take(file: &mut OpenFile, kind: LockKind) -> Result<bool, Failed> {
    let taken = match kind {
        LockKind::Shared => file.file.try_lock_shared(),
        LockKind::Alone => file.file.try_lock(),
    };
    file.lock = taken.is_ok().then_some(kind);
    match taken {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(file.failed("lock", &error)),
    }
}

/// `Files.lock_file_now(file, kind)`.
#[must_use]
pub fn lock_now(file: u64, kind: u64) -> Pair {
    let kind = kind_of(kind);
    let work = move |file: &mut OpenFile| {
        let old = file.lock;
        if take(file, kind)? {
            return Ok(true);
        }
        // A program that hears that it cannot write goes on to read, under the lock that it had.
        match old {
            Some(old) if !take(file, old)? => {
                let message = "another program took the lock that it had".to_owned();
                let problem = FileProblem::Other(message);
                Err(Failed::new("lock", &file.path, problem))
            }
            Some(_) | None => Ok(false),
        }
    };
    with_file(file, work, |taken| results::ok_number(u64::from(taken)))
}

/// `Files.lock_file(file, kind)`. It looks again and again, because a thread that waits in the system
/// could not be stopped with its task.
#[must_use]
pub fn lock(file: u64, kind: u64) -> Pair {
    let kind = kind_of(kind);
    let Some(file) = file_of(file) else {
        return failure::raised(CLOSED);
    };
    let waited = reactor::wait_there(Work::File, async move {
        let mut pause = FIRST_WAIT;
        while !take_shared(&file, kind)? {
            time::sleep(pause).await;
            pause = (pause * 2).min(LONGEST_WAIT);
        }
        Ok(())
    });
    results::answer(waited, |result| {
        problems::answer(result, |()| results::ok_number(0))
    })
}

fn take_shared(file: &Mutex<OpenFile>, kind: LockKind) -> Result<bool, Failed> {
    take(
        &mut file.lock().unwrap_or_else(PoisonError::into_inner),
        kind,
    )
}

/// `Files.unlock_file(file)`.
#[must_use]
pub fn unlock(file: u64) -> Pair {
    let work = |file: &mut OpenFile| {
        let freed = file.file.unlock();
        file.lock = None;
        freed.map_err(|error| file.failed("unlock", &error))
    };
    with_file(file, work, |()| results::ok_number(0))
}
