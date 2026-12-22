//! `Files.watch`: what changes in a folder and everything below it, several changes at once.

use std::io;
use std::mem;
use std::os::fd::AsRawFd;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};
use tokio::io::Interest;
use tokio::io::unix::AsyncFd;
use tokio::task;
use tokio::time::{self, Instant};

use super::inotify::{Event, Inotify};
use super::snapshot::{Change, Difference, Snapshot};
use super::walking::text_array;
use crate::files::paths::{self, Place};
use crate::files::problems::{Failed, FileProblem};
use crate::handles::{self, Handle, Table};
use crate::reactor::{self, Work};
use crate::results;

/// Changes that come so soon after each other belong together: a program that saves a file changes
/// its folder several times.
const QUIET: Duration = Duration::from_millis(50);

/// After this time, the changes so far are given, even if more come.
const LONGEST: Duration = Duration::from_millis(500);

/// A folder that is watched.
struct Watch {
    inotify: Inotify,
    snapshot: Mutex<Snapshot>,
    /// Events that were read. They are here, so that they are not lost if the task that waits is
    /// cancelled.
    events: Mutex<Vec<Event>>,
}

/// The folders that are watched, by the number of their watch.
static OPEN: Table<Arc<Watch>> = Table::new();

/// The operation behind `Files.watch`.
#[must_use]
pub fn watch(path: u64, leave_out: u64) -> Pair {
    let leave_out = text_array(leave_out);
    let work = move |place: &Place| {
        let inotify = Inotify::new().map_err(|error| refused(place, &error))?;
        let snapshot = Snapshot::new(&inotify, &place.text, leave_out);
        Ok(Watch {
            inotify,
            snapshot: Mutex::new(snapshot.map_err(|error| refused(place, &error))?),
            events: Mutex::new(Vec::new()),
        })
    };
    paths::with_path("watch", path, work, |watch| {
        let number = handles::number(Handle::Watch);
        OPEN.insert(number, Arc::new(watch));
        let held = handles::held(Handle::Watch, number);
        results::ok_object(values::fields(0, &[number, held], 0b10))
    })
}

/// The failure to watch a folder. Two limits of the system have names that a person can change.
fn refused(place: &Place, error: &io::Error) -> Failed {
    let limit = match error.raw_os_error() {
        Some(libc::ENOSPC) => "max_user_watches",
        Some(libc::EMFILE) => "max_user_instances",
        Some(_) | None => return place.failed(error),
    };
    let message = format!(
        "the programs of this user watch as many folders as the system allows, which \
         `fs.inotify.{limit}` says"
    );
    place.problem(FileProblem::Other(message))
}

/// The next changes of a watch: `None` when what it watches is gone.
#[must_use]
pub fn next_changes(watch: u64) -> Pair {
    let found = OPEN.get(objects::field(watch, 0));
    let watch =
        found.map(|watch| Arc::clone(&watch.lock().unwrap_or_else(PoisonError::into_inner)));
    let Some(watch) = watch else {
        return Pair {
            value: results::ok_object(text::none()),
            status: 0,
        };
    };
    let waited = reactor::wait_there(Work::Change, next(watch));
    results::answer(waited, |changes| match changes {
        Ok(Some(changes)) => {
            let changes: Vec<u64> = changes.iter().map(change_object).collect();
            results::ok_object(text::some_object(values::object_array(&changes)))
        }
        Ok(None) => results::ok_object(text::none()),
        Err(failed) => results::err(failed.object()),
    })
}

fn change_object(change: &Change) -> u64 {
    let tag = match change.what {
        Difference::Created => 0,
        Difference::Changed => 1,
        Difference::Removed => 2,
    };
    let kind = values::fields(tag, &[], 0);
    values::fields(0, &[text::new(&change.path), kind], 0b11)
}

async fn next(watch: Arc<Watch>) -> Result<Option<Vec<Change>>, Failed> {
    let failed = |error: &io::Error| {
        let root = watch
            .snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Failed::of("watch", root.root(), error)
    };
    let raw = WatchFile(Arc::clone(&watch)).ready_to_wait();
    let raw = raw.map_err(|error| failed(&error))?;
    loop {
        if watch.is_over() {
            return Ok(None);
        }
        gather(&watch, &raw).await.map_err(|error| failed(&error))?;
        let looking = Arc::clone(&watch);
        let looked = task::spawn_blocking(move || looking.look()).await;
        let changes = looked.unwrap_or_else(|_| Ok(Vec::new()));
        let changes = changes.map_err(|error| failed(&error))?;
        if !changes.is_empty() {
            return Ok(Some(changes));
        }
    }
}

/// Waits for an event, and then until nothing happens for a moment.
async fn gather(watch: &Watch, raw: &AsyncFd<WatchFile>) -> io::Result<()> {
    if !watch.has_events() {
        watch.read(raw).await?;
    }
    let end = Instant::now() + LONGEST;
    while Instant::now() < end {
        match time::timeout(QUIET, watch.read(raw)).await {
            Ok(read) => read?,
            Err(_) => return Ok(()),
        }
    }
    Ok(())
}

/// The file of a watch, for waiting on it.
struct WatchFile(Arc<Watch>);

impl WatchFile {
    fn ready_to_wait(self) -> io::Result<AsyncFd<WatchFile>> {
        // SAFETY: the watch, which is in `self`, has its file open until it is dropped, and always
        // the same one.
        let waited = unsafe { AsyncFd::register_with_interest(self, Interest::READABLE) };
        waited.map_err(|error| error.into_parts().1)
    }
}

impl AsRawFd for WatchFile {
    fn as_raw_fd(&self) -> i32 {
        self.0.inotify.as_raw_fd()
    }
}

impl Watch {
    fn has_events(&self) -> bool {
        let events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        !events.is_empty()
    }

    fn is_over(&self) -> bool {
        let snapshot = self.snapshot.lock().unwrap_or_else(PoisonError::into_inner);
        snapshot.is_over()
    }

    /// Reads the events that wait, and waits for one if there are none.
    async fn read(&self, raw: &AsyncFd<WatchFile>) -> io::Result<()> {
        loop {
            let mut ready = raw.readable().await?;
            if let Ok(read) = ready.try_io(|_| self.inotify.read()) {
                let read = read?;
                let mut events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
                events.extend(read);
                return Ok(());
            }
        }
    }

    /// What is different after the events that were read.
    fn look(&self) -> io::Result<Vec<Change>> {
        let mut snapshot = self.snapshot.lock().unwrap_or_else(PoisonError::into_inner);
        let events = {
            let mut events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
            mem::take(&mut *events)
        };
        snapshot.changes(&self.inotify, &events)
    }
}

/// Ends the watch with a number, when the last reference to it went.
pub fn unused(number: u64) {
    OPEN.remove(number);
}
