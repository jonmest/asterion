//! The connections to one database: one that writes, and several that only read. `SQLite` lets one
//! writer in at a time, so those of this program wait for each other in the order in which they
//! came, and not by trying again and again.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_database::{
    Answer, Database, Isolation, Line, Problem, Session, Statement, Transaction, Usage, Wait,
    Waiters, Waiting,
};
use asterion_runtime_io::reactor;
use asterion_runtime_tasks as tasks;
use rusqlite::Connection;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{self, Duration};

use crate::link::{self, Access, Link, Stop};
use crate::settings::Settings;
use crate::tables;

/// The connections to one database.
pub(crate) struct Pool {
    settings: Settings,
    writing: Side,
    reading: Side,
    /// How many tasks wait for a connection.
    waiting: Waiters,
}

/// Connections of one kind.
struct Side {
    /// One place for each connection that can be in use.
    places: Arc<Semaphore>,
    /// The connections that nobody uses.
    idle: Mutex<Vec<Link>>,
}

/// Whether somebody can give a connection back while a task waits for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Others {
    Run,
    /// The task is the only one, or takes turns with others, as in a simulation.
    Stand,
}

/// A connection in use. It goes back to the pool when it is dropped, which is when both the task
/// and the thread that works for it are done with it.
struct Hold {
    link: Option<Link>,
    access: Access,
    pool: Arc<Pool>,
    _place: OwnedSemaphorePermit,
}

/// A connection that somebody uses.
pub(crate) struct Taken(Arc<Hold>);

impl Side {
    fn new(count: usize) -> Side {
        Side {
            places: Arc::new(Semaphore::new(count)),
            idle: Mutex::new(Vec::new()),
        }
    }

    fn idle(&self) -> MutexGuard<'_, Vec<Link>> {
        self.idle.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn close(&self) {
        self.places.close();
        self.idle().clear();
    }
}

impl Pool {
    fn new(settings: Settings) -> Pool {
        Pool {
            writing: Side::new(1),
            reading: Side::new(settings.readers),
            waiting: Waiters::default(),
            settings,
        }
    }

    /// Opens the file with the connection that writes, so that a wrong path shows at once.
    pub(crate) async fn open(settings: Settings) -> Result<Arc<Pool>, Problem> {
        let pool = Arc::new(Pool::new(settings));
        drop(pool.take(Access::Writes, Others::Run).await?);
        Ok(pool)
    }

    /// A new database in memory. It has one connection, because each would have its own data.
    pub(crate) fn memory() -> Result<Arc<Pool>, Problem> {
        let pool = Pool::new(Settings::memory());
        let link = Link::open(&pool.settings, Access::Writes)?;
        pool.writing.idle().push(link);
        Ok(Arc::new(pool))
    }

    /// Takes a connection that is free, or opens one if there is a place for it, or waits.
    async fn take(self: &Arc<Pool>, access: Access, others: Others) -> Result<Taken, Problem> {
        let side = self.side(access);
        let wait = match others {
            Others::Run => self.settings.wait,
            Others::Stand => Duration::ZERO,
        };
        let place = Arc::clone(&side.places).acquire_owned();
        let place = {
            let _waits = self.waiting.one_more();
            time::timeout(wait, place).await
        };
        let place = match place {
            Ok(Ok(place)) => place,
            Ok(Err(_)) => return Err(Problem::NotConnected("the database was closed".to_owned())),
            Err(_) => return Err(self.busy(access, others)),
        };
        let free = side.idle().pop();
        let link = if let Some(link) = free {
            link
        } else {
            let settings = self.settings.clone();
            blocking(move || Link::open(&settings, access)).await?
        };
        Ok(Taken(Arc::new(Hold {
            link: Some(link),
            access,
            pool: Arc::clone(self),
            _place: place,
        })))
    }

    fn side(&self, access: Access) -> &Side {
        match access {
            Access::Reads => &self.reading,
            Access::Writes => &self.writing,
        }
    }

    /// Those of the code that asks. A connection to a file can also be in use by the thread of a
    /// statement that was cancelled, which soon gives it back.
    fn others(&self) -> Others {
        if self.settings.path.is_some() || tasks::in_task() {
            Others::Run
        } else {
            Others::Stand
        }
    }

    fn busy(&self, access: Access, others: Others) -> Problem {
        let wait = self.settings.wait;
        if others == Others::Stand {
            Problem::Conflict(
                "a transaction is open, and nothing can end it meanwhile: a database in memory has \
                 one connection"
                    .to_owned(),
            )
        } else if access == Access::Writes {
            Problem::TimedOut(format!("other transactions took longer than {wait:?}"))
        } else {
            let count = self.settings.readers;
            Problem::TimedOut(format!("all {count} connections were in use for {wait:?}"))
        }
    }
}

/// Does `work` on a thread that may block.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Problem> + Send + 'static,
) -> Result<T, Problem> {
    let ended = reactor::tokio().spawn_blocking(work).await;
    let stopped = || Problem::ConnectionLost("the thread of the database stopped".to_owned());
    ended.unwrap_or_else(|_| Err(stopped()))
}

impl Database for Pool {
    fn wait(&self) -> Wait {
        match self.settings.path {
            Some(_) => Wait::Aside,
            None => Wait::Here,
        }
    }

    fn run(self: Arc<Self>, statement: Statement) -> Waiting<Answer> {
        let others = self.others();
        Box::pin(async move {
            let statement = Arc::new(statement);
            if self.settings.path.is_some() && tables::may_read(&statement.text('?')) {
                let taken = self.take(Access::Reads, others).await?;
                if let Some(answer) = taken
                    .run_alone(Arc::clone(&statement), Access::Reads)
                    .await?
                {
                    return Ok(answer);
                }
            }
            let taken = self.take(Access::Writes, others).await?;
            Ok(taken
                .run_alone(statement, Access::Writes)
                .await?
                .unwrap_or_default())
        })
    }

    fn begin(self: Arc<Self>, isolation: Isolation) -> Waiting<Arc<dyn Transaction>> {
        let others = self.others();
        Box::pin(async move {
            let access = if isolation == Isolation::ReadOnly && self.settings.path.is_some() {
                Access::Reads
            } else {
                Access::Writes
            };
            let taken = self.take(access, others).await?;
            let session: Arc<dyn Transaction> = Arc::new(Session::begin(taken, isolation).await?);
            Ok(session)
        })
    }

    fn usage(&self) -> Option<Usage> {
        let path = self.settings.path.as_ref()?;
        let most = 1 + self.settings.readers;
        let free = [&self.writing, &self.reading].map(|side| side.places.available_permits());
        let busy = most.saturating_sub(free.iter().sum());
        Some(Usage {
            address: path.display().to_string(),
            connections: busy + self.writing.idle().len() + self.reading.idle().len(),
            busy,
            waiting: self.waiting.count(),
            most,
        })
    }

    /// Closes the connections that nobody uses, and the others when they come back. The last one
    /// that closes moves the log into the file.
    fn close(&self) {
        self.reading.close();
        self.writing.close();
    }
}

impl Taken {
    /// Does `work` with the connection on a thread that may block. If the task stops to wait, the
    /// work ends as soon as `SQLite` can end it, and the connection is only free then.
    async fn work<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Link, &Connection, &Settings) -> Result<T, Problem> + Send + 'static,
    ) -> Result<T, Problem> {
        let stop = Stop::default();
        let asked = Arc::clone(&stop.0);
        let hold = Arc::clone(&self.0);
        let result = blocking(move || {
            let settings = &hold.pool.settings;
            match &hold.link {
                Some(link) => link.work(settings, asked, |connection| {
                    work(link, connection, settings)
                }),
                None => Err(Problem::ConnectionLost(
                    "the database was closed".to_owned(),
                )),
            }
        })
        .await;
        drop(stop);
        result
    }

    async fn run_alone(
        &self,
        statement: Arc<Statement>,
        access: Access,
    ) -> Result<Option<Answer>, Problem> {
        self.work(move |link, connection, settings| {
            link.run(connection, &statement, settings, access)
        })
        .await
    }
}

impl Line for Taken {
    fn wait(&self) -> Wait {
        self.0.pool.wait()
    }

    fn limit(&self) -> Duration {
        self.0.pool.settings.limit
    }

    async fn begin(&self, isolation: Isolation) -> Result<(), Problem> {
        self.work(move |link, connection, settings| link.begin(connection, isolation, settings))
            .await
    }

    async fn run(&self, statement: Statement) -> Result<Answer, Problem> {
        self.work(move |_, connection, settings| link::run_inside(connection, &statement, settings))
            .await
    }

    async fn command(&self, command: String) -> Result<(), Problem> {
        self.work(move |_, connection, settings| {
            link::command_inside(connection, &command, settings)
        })
        .await
    }

    async fn commit(&self) -> Result<(), Problem> {
        self.work(Link::commit).await
    }

    async fn roll_back(&self) {
        // What is left here is taken back before the next use of the connection.
        self.work(Link::roll_back).await.ok();
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let side = self.pool.side(self.access);
        if let Some(link) = self.link.take()
            && !side.places.is_closed()
        {
            side.idle().push(link);
        }
    }
}
