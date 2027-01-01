//! The connections of a program to one database: at most as many as its options say, opened when
//! they are needed, and used again.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_database::{
    Added, Answer, Database, Isolation, Migration, Problem, Rows, Session, Statement, Transaction,
    Usage, Wait, Waiters, Waiting,
};
use asterion_runtime_io::machine::clock::Moment;
use asterion_runtime_io::reactor;
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, oneshot};
use tokio::time::{self, Instant};

use super::care;
use super::settings::Settings;
use super::taken::Taken;
use crate::connection::{After, Connection, Memory};
use crate::login::{self, Unopened};
use crate::migrations;
use crate::problems;

/// How long to wait at first before trying to open a connection again, and at most.
const PAUSE: Duration = Duration::from_millis(50);
const LONGEST_PAUSE: Duration = Duration::from_secs(1);

/// The least time for another try.
const LEAST: Duration = Duration::from_millis(100);

/// Connections to one database.
pub(crate) struct Pool {
    pub(crate) settings: Settings,
    pub(crate) memory: Memory,
    /// One place for each connection that can be open.
    pub(super) places: Arc<Semaphore>,
    /// The connections that nobody uses. The one that was used last is taken first.
    idle: Mutex<Vec<Connection>>,
    /// Told when a connection comes back.
    returned: Notify,
    /// How many tasks wait for a connection.
    waiting: Waiters,
    /// What those do that have one.
    users: Mutex<BTreeMap<u64, Arc<Doing>>>,
    last_user: AtomicU64,
    /// Connections from before this time are not used again.
    renewed: AtomicU64,
    /// A connection broke at this time, so those that were used last before it can be broken too.
    doubted: AtomicU64,
}

/// What a user of a connection does, for those who wait for one.
pub(super) struct Doing {
    /// Whether a connection is checked out for it now.
    active: AtomicBool,
    is_reader: AtomicBool,
    state: Mutex<DoingState>,
}

/// What a user does now.
struct DoingState {
    since: Instant,
    text: String,
}

impl Doing {
    /// A user with no statement yet.
    fn new() -> Doing {
        Doing {
            active: AtomicBool::new(true),
            is_reader: AtomicBool::new(false),
            state: Mutex::new(DoingState {
                since: Instant::now(),
                text: String::new(),
            }),
        }
    }

    /// Uses this place for a new checkout.
    fn begin_use(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.since = Instant::now();
        state.text.clear();
        self.is_reader.store(false, Ordering::Relaxed);
        self.active.store(true, Ordering::Release);
    }

    /// It is not checked out any more, so the next one may use this place.
    fn end_use(&self) {
        self.active.store(false, Ordering::Release);
    }

    fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    fn since(&self) -> Instant {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .since
    }

    fn shown(&self) -> String {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .text
            .clone()
    }

    /// Notes the statement that runs now.
    pub(super) fn now(&self, text: &str) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        // This runs for each statement, so it only copies what is shown, and nothing if it is the same.
        let fits = state.text.chars().eq(text.chars().take(200));
        if fits {
            return;
        }
        state.text.clear();
        state.text.extend(text.chars().take(200));
    }

    /// Notes that the rows of a statement are read in parts.
    pub(super) fn reads(&self) {
        self.is_reader.store(true, Ordering::Relaxed);
    }
}

impl Pool {
    /// A pool with a first connection, so that a wrong address or password shows at once.
    pub(crate) async fn open(settings: Settings) -> Result<Arc<Pool>, Problem> {
        let pool = Arc::new(Pool {
            places: Arc::new(Semaphore::new(settings.connections)),
            settings,
            memory: Memory::new(),
            idle: Mutex::new(Vec::new()),
            returned: Notify::new(),
            waiting: Waiters::default(),
            users: Mutex::new(BTreeMap::new()),
            last_user: AtomicU64::new(0),
            renewed: AtomicU64::new(Moment::now().nanos()),
            doubted: AtomicU64::new(Moment::now().nanos()),
        });
        drop(pool.take().await?);
        reactor::begin(care::look_after(Arc::downgrade(&pool)));
        Ok(pool)
    }

    pub(super) fn idle(&self) -> MutexGuard<'_, Vec<Connection>> {
        self.idle.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn users(&self) -> MutexGuard<'_, BTreeMap<u64, Arc<Doing>>> {
        self.users.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes a new user of a connection. An unused place is used again, so no map entry and
    /// allocation are made for another statement.
    pub(super) fn begins(&self) -> Arc<Doing> {
        let mut users = self.users();
        let free = users
            .values()
            .find(|doing| !doing.is_active())
            .map(Arc::clone);
        if let Some(doing) = free {
            doing.begin_use();
            return doing;
        }
        let number = self.last_user.fetch_add(1, Ordering::Relaxed);
        let doing = Arc::new(Doing::new());
        users.insert(number, Arc::clone(&doing));
        doing
    }

    pub(super) fn ends(&self, doing: &Doing) {
        doing.end_use();
    }

    /// Takes a connection that is free, or opens one if there is a place for it, or waits.
    pub(crate) async fn take(self: &Arc<Pool>) -> Result<Taken, Problem> {
        let began = Instant::now();
        let until = began + self.settings.wait;
        let place = self.place(until).await?;
        let (connection, place) = match self.free().await {
            Some(connection) => (connection, place),
            None => self.opened_for(place, until).await?,
        };
        Ok(Taken::new(
            connection,
            Arc::clone(self),
            Some(place),
            began.elapsed(),
        ))
    }

    /// A connection beside those that the program may have, which is closed after its use.
    pub(crate) async fn extra(self: &Arc<Pool>) -> Result<Taken, Problem> {
        let until = Instant::now() + self.settings.wait;
        let mut connection = self.opened(until).await?;
        connection.after = After::Spent;
        Ok(Taken::new(
            connection,
            Arc::clone(self),
            None,
            Duration::ZERO,
        ))
    }

    /// Opens a connection in a task of its own, which goes on if nobody waits for it any more: the next one gets
    /// it. A login that breaks off takes the server as long, and its place would be free at once, so that
    /// people who leave early would make a program open far more connections than it may.
    async fn opened_for(
        self: &Arc<Pool>,
        place: OwnedSemaphorePermit,
        until: Instant,
    ) -> Result<(Connection, OwnedSemaphorePermit), Problem> {
        let (sender, opened) = oneshot::channel();
        let pool = Arc::clone(self);
        reactor::begin(async move {
            let found = pool
                .opened(until)
                .await
                .map(|connection| (connection, place));
            if let Err(Ok((connection, place))) = sender.send(found) {
                pool.keep(connection);
                drop(place);
            }
        });
        let gone = |_| Problem::NotConnected("the connection could not be opened".to_owned());
        opened.await.map_err(gone)?
    }

    async fn place(&self, until: Instant) -> Result<OwnedSemaphorePermit, Problem> {
        if let Ok(place) = Arc::clone(&self.places).try_acquire_owned() {
            return Ok(place);
        }
        let place = {
            let _waits = self.waiting.one_more();
            time::timeout_at(until, Arc::clone(&self.places).acquire_owned()).await
        };
        match place {
            Ok(Ok(place)) => Ok(place),
            Ok(Err(_)) => Err(Problem::NotConnected("the pool was closed".to_owned())),
            Err(_) => Err(Problem::NotConnected(self.all_in_use())),
        }
    }

    /// Says who has the connections.
    fn all_in_use(&self) -> String {
        let users = self.users();
        let active: Vec<&Arc<Doing>> = users.values().filter(|doing| doing.is_active()).collect();
        let readers = active
            .iter()
            .filter(|doing| doing.is_reader.load(Ordering::Relaxed))
            .count();
        let readers = match readers {
            0 => String::new(),
            count => format!(", {count} by streams"),
        };
        let longest = active.iter().min_by_key(|doing| doing.since());
        let longest = longest.map_or_else(String::new, |doing| {
            format!(
                "; the longest for {:.1?} by `{}`",
                doing.since().elapsed(),
                problems::shortened(&doing.shown())
            )
        });
        format!(
            "all {} connections are in use{readers}{longest}",
            self.settings.connections
        )
    }

    /// Opens a connection, and tries again until the time is up if the server is not ready. Takes
    /// one that comes back meanwhile.
    async fn opened(&self, until: Instant) -> Result<Connection, Problem> {
        let mut pause = PAUSE;
        let mut last = None;
        loop {
            let problem = match login::open(&self.settings.target, until).await {
                Ok(connection) => return Ok(connection),
                Err(Unopened::Never(problem)) => return Err(problem),
                Err(Unopened::NotYet(problem) | Unopened::Full(problem)) => problem,
                // The last try has the least time, and an earlier one may have heard more.
                Err(Unopened::Late(problem)) => last.unwrap_or(problem),
            };
            if self.places.is_closed() {
                return Err(Problem::NotConnected("the pool was closed".to_owned()));
            }
            // A try without time to end would only say that it had none.
            let left = until
                .saturating_duration_since(Instant::now())
                .saturating_sub(LEAST);
            if left.is_zero() {
                return Err(Problem::NotConnected(problem));
            }
            time::timeout(pause.min(left), self.returned.notified())
                .await
                .ok();
            if let Some(connection) = self.free().await {
                return Ok(connection);
            }
            pause = (pause * 2).min(LONGEST_PAUSE);
            last = Some(problem);
        }
    }

    /// A connection that nobody uses and that still works.
    async fn free(&self) -> Option<Connection> {
        loop {
            let mut connection = self.idle().pop()?;
            if !connection.is_open() {
                continue;
            }
            let doubted = Moment::from_nanos(self.doubted.load(Ordering::Acquire));
            if connection.last > doubted && connection.last.elapsed() < self.settings.care.doubt {
                return Some(connection);
            }
            let last = connection.last;
            let limit = self.settings.care.answer;
            if time::timeout(limit, connection.is_there()).await == Ok(true) {
                return Some(connection);
            }
            // The others were not used for even longer, and nobody waits for each of them.
            self.idle().retain(|idle| idle.last > last);
        }
    }

    /// Takes a connection back. One that can hold something of its last user is cleaned first, for
    /// which nobody waits.
    pub(super) fn give_back(
        self: &Arc<Pool>,
        connection: Connection,
        place: Option<Arc<OwnedSemaphorePermit>>,
    ) {
        if !Taken::is_done(&connection) || self.is_over(&connection) {
            connection.close();
            return;
        }
        if connection.after == After::Fresh {
            self.keep(connection);
            return;
        }
        let pool = Arc::clone(self);
        reactor::begin(async move {
            let mut connection = connection;
            let cleaned = connection.clean(&pool.memory);
            if time::timeout(pool.settings.care.answer, cleaned).await == Ok(true) {
                pool.keep(connection);
            } else {
                connection.close();
            }
            // The next one for this place gets this connection and does not open another one.
            drop(place);
        });
    }

    /// Whether a connection belongs to a server that is not the right one any more, or to a pool
    /// that was closed.
    fn is_over(&self, connection: &Connection) -> bool {
        let renewed = Moment::from_nanos(self.renewed.load(Ordering::Acquire));
        self.places.is_closed() || connection.opened < renewed
    }

    pub(super) fn keep(&self, connection: Connection) {
        if self.is_over(&connection) {
            connection.close();
            return;
        }
        self.idle().push(connection);
        self.returned.notify_one();
    }

    /// Notes that a connection does not work any more, though nobody closed it.
    pub(super) fn doubt(&self) {
        self.doubted.store(Moment::now().nanos(), Ordering::Release);
    }

    /// Closes all connections, those in use when they come back: the server only reads now, and a
    /// new connection finds the one that took its place.
    pub(crate) fn renew(&self) {
        self.renewed.store(Moment::now().nanos(), Ordering::Release);
        let idle: Vec<Connection> = self.idle().drain(..).collect();
        for connection in idle {
            connection.close();
        }
    }
}

impl Database for Pool {
    fn unchecked(&self) -> Option<String> {
        self.settings.target.unchecked()
    }

    fn wait(&self) -> Wait {
        Wait::Aside
    }

    fn run(self: Arc<Self>, statement: Statement) -> Waiting<Answer> {
        Box::pin(async move { self.take().await?.run_alone(&statement).await })
    }

    fn begin(self: Arc<Self>, isolation: Isolation) -> Waiting<Arc<dyn Transaction>> {
        Box::pin(async move {
            let session = Session::begin(self.take().await?, isolation).await?;
            let session: Arc<dyn Transaction> = Arc::new(session);
            Ok(session)
        })
    }

    fn open_rows(self: Arc<Self>, statement: Statement) -> Waiting<Arc<dyn Rows>> {
        Box::pin(async move {
            let reader = Session::read(self.take().await?, statement).await?;
            let reader: Arc<dyn Rows> = Arc::new(reader);
            Ok(reader)
        })
    }

    fn copy_rows(self: Arc<Self>, added: Added) -> Waiting<()> {
        Box::pin(async move { self.take().await?.copy_alone(&added).await })
    }

    fn migrate(self: Arc<Self>, all: Vec<Migration>, within: Duration) -> Waiting<()> {
        Box::pin(async move { migrations::apply(&self, &all, within).await })
    }

    fn usage(&self) -> Option<Usage> {
        let most = self.settings.connections;
        let busy = most.saturating_sub(self.places.available_permits());
        Some(Usage {
            address: self.settings.target.shown(),
            connections: busy + self.idle().len(),
            busy,
            waiting: self.waiting.count(),
            most,
        })
    }

    /// Closes the connections that nobody uses, and the others when they come back.
    fn close(&self) {
        self.places.close();
        let idle: Vec<Connection> = self.idle().drain(..).collect();
        for connection in idle {
            connection.close();
        }
    }
}
