//! One connection, and the thread that works with it. While the rows of a statement come in parts, the
//! thread stays with the connection, because the statement only lives there, and other work of the same
//! transaction runs between the parts.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_database::Problem;
use rusqlite::{Connection, OpenFlags};

use crate::desk::Desk;
use crate::problems;
use crate::settings::Settings;

/// How many statements a connection remembers.
const STATEMENTS: usize = 256;

/// After how many steps of a statement `SQLite` asks whether it should go on.
const STEPS: i32 = 1000;

/// What every connection has. A key that leads nowhere is an error, what a file says about its
/// tables cannot call functions with effects, and the largest log that stays on the disk has 64 MiB.
const EVERY: &str = "pragma foreign_keys = on; pragma trusted_schema = off; \
                     pragma journal_size_limit = 67108864;";

/// What the connection that writes has: others can read while it writes, and what was kept stays
/// after a power failure.
const WRITER: &str = "pragma journal_mode = wal; pragma synchronous = full;";

/// How long to wait before `WRITER` is tried again.
const BETWEEN_TRIES: Duration = Duration::from_millis(5);

/// Looks at how full the tables are, so that queries take the best way, if it is worth it.
const OPTIMIZE: &str = "pragma optimize = 0x10002";

/// A connection. Only one thread works with it at a time.
pub(crate) struct Link {
    connection: Mutex<Connection>,
    watch: Arc<Mutex<Watch>>,
    /// Settings of the connection were changed for one transaction.
    pub(crate) is_changed: AtomicBool,
    /// It has what only a migration may see, so nobody uses it after that.
    pub(crate) is_spent: AtomicBool,
}

/// What a connection is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Reads,
    Writes,
}

/// When the work that runs now has to end.
#[derive(Default)]
struct Watch {
    /// Set when the task does not wait any more.
    stop: Arc<AtomicBool>,
    until: Option<Instant>,
}

impl Watch {
    fn is_over(&self) -> bool {
        let is_late = self.until.is_some_and(|until| until <= Instant::now());
        self.stop.load(Ordering::Acquire) || is_late
    }
}

/// Tells the thread that works for a task to stop, when the task does not wait any more.
#[derive(Default)]
pub(crate) struct Stop(pub(crate) Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// How long some work may take, and who can stop it.
pub(crate) struct Time {
    pub(crate) limit: Duration,
    pub(crate) stop: Arc<AtomicBool>,
}

/// Work with a connection. It gives what tells its result.
pub(crate) type Errand = Box<dyn for<'link> FnOnce(&mut Desk<'link>) -> Tell + Send>;

/// Tells the task that waits what became of its work.
pub(crate) type Tell = Box<dyn FnOnce() + Send>;

/// Those who can give a thread more work, or nobody if no thread works.
pub(crate) type Inbox = Mutex<Option<Sender<Errand>>>;

impl Link {
    /// Opens the file, or a new database in memory.
    pub(crate) fn open(settings: &Settings, access: Access) -> Result<Link, Problem> {
        let watch = Arc::new(Mutex::new(Watch::default()));
        let opened = connected(settings, access, &watch);
        let connection = opened.map_err(|error| problems::of_opening(&error))?;
        Ok(Link {
            connection: Mutex::new(connection),
            watch,
            is_changed: AtomicBool::new(false),
            is_spent: AtomicBool::new(false),
        })
    }

    fn watch(&self) -> MutexGuard<'_, Watch> {
        self.watch.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does the first work and what comes after it, until no statement is open any more. What the last
    /// work gives is told by the caller, who lets go of the connection before that: the task may need
    /// it at once.
    pub(crate) fn serve(
        &self,
        settings: &Settings,
        first: Errand,
        more: &Receiver<Errand>,
        inbox: &Inbox,
    ) -> Option<Tell> {
        let connection = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut desk = Desk {
            link: self,
            connection: &connection,
            settings,
            open: BTreeMap::new(),
        };
        let mut errand = first;
        loop {
            let tell = errand(&mut desk);
            errand = if desk.open.is_empty() {
                let mut inbox = inbox.lock().unwrap_or_else(PoisonError::into_inner);
                let Ok(next) = more.try_recv() else {
                    *inbox = None;
                    return Some(tell);
                };
                drop(inbox);
                tell();
                next
            } else {
                tell();
                more.recv().ok()?
            };
        }
    }

    /// Runs `work` until it ends, its time is up, or somebody stops it.
    pub(crate) fn timed<T>(
        &self,
        time: Time,
        work: impl FnOnce() -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let watch = Watch {
            stop: time.stop,
            until: Instant::now().checked_add(time.limit),
        };
        if watch.is_over() {
            return Err(Problem::late(time.limit));
        }
        *self.watch() = watch;
        let result = work();
        *self.watch() = Watch::default();
        result
    }
}

/// Runs `WRITER`. The first program that opens a file changes it for that, and `SQLite` itself does not wait for
/// another one that does the same: programs that start together with a new file would fail.
fn prepare_file(connection: &Connection, wait: Duration) -> rusqlite::Result<()> {
    let until = Instant::now() + wait;
    loop {
        let done = connection.execute_batch(WRITER);
        let is_busy = done.as_ref().err().is_some_and(problems::is_busy);
        if !is_busy || Instant::now() >= until {
            return done;
        }
        thread::sleep(BETWEEN_TRIES);
    }
}

fn connected(
    settings: &Settings,
    access: Access,
    watch: &Arc<Mutex<Watch>>,
) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut connection = match &settings.path {
        Some(path) => Connection::open_with_flags(path, flags)?,
        None => Connection::open_in_memory()?,
    };
    let watch = Arc::clone(watch);
    let ends = move || watch.lock().is_ok_and(|watch| watch.is_over());
    connection.progress_handler(STEPS, Some(ends))?;
    connection.busy_timeout(settings.wait)?;
    connection.set_prepared_statement_cache_capacity(STATEMENTS);
    if access == Access::Writes && settings.path.is_some() {
        prepare_file(&connection, settings.wait)?;
        // It can wait until the next time if another program writes now.
        connection.busy_timeout(Duration::ZERO)?;
        connection.execute_batch(OPTIMIZE).ok();
        connection.busy_timeout(settings.wait)?;
    }
    connection.execute_batch(EVERY)?;
    if access == Access::Reads {
        connection.execute_batch("pragma query_only = on")?;
    }
    Ok(connection)
}
