//! The connections to one database: one that writes, and several that only read. `SQLite` lets one
//! writer in at a time, so those of this program wait for each other in the order in which they
//! came, and not by trying again and again.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};

use asterion_runtime_database::{
    Added, Answer, Database, Isolation, Line, Migration, Problem, Rows, Session, Statement,
    Transaction, Usage, Wait, Waiters, Waiting,
};
use asterion_runtime_io::machine::leaving::Owed;
use asterion_runtime_io::reactor;
use asterion_runtime_tasks as tasks;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, TryAcquireError, oneshot};
use tokio::time::{self, Duration, Instant};

use crate::desk::{self, Desk};
use crate::link::{Access, Errand, Inbox, Link, Stop, Time};
use crate::settings::Settings;
use crate::tables;

/// The connections to one database.
pub(crate) struct Pool {
    settings: Settings,
    writing: Side,
    reading: Side,
    /// How many tasks wait for a connection.
    waiting: Waiters,
    /// Once it is closed, the program does not end before the last connection is, which moves the log into the file.
    closing: Mutex<Option<Owed>>,
}

/// Connections of one kind.
struct Side {
    /// One place for each connection that can be in use.
    places: Arc<Semaphore>,
    /// The connections that nobody uses.
    idle: Mutex<Vec<Link>>,
}

/// A statement with its text, which is looked at before a connection is there and again with it.
struct Written {
    text: String,
    statement: Statement,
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
    /// Work for the thread that is with the connection now.
    inbox: Inbox,
    /// How long somebody waited for it.
    waited: Duration,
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
            closing: Mutex::new(None),
            settings,
        }
    }

    /// Opens the file with the connection that writes, so that a wrong path shows at once.
    pub(crate) async fn open(settings: Settings) -> Result<Arc<Pool>, Problem> {
        if let Some(problem) = settings.path_of_no_file() {
            return Err(problem);
        }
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
        let began = Instant::now();
        let side = self.side(access);
        let wait = match others {
            Others::Run => self.settings.wait,
            Others::Stand => Duration::ZERO,
        };
        let place = match Arc::clone(&side.places).try_acquire_owned() {
            Ok(place) => place,
            Err(TryAcquireError::Closed) => {
                return Err(Problem::NotConnected("the database was closed".to_owned()));
            }
            Err(TryAcquireError::NoPermits) => {
                let place = Arc::clone(&side.places).acquire_owned();
                let place = {
                    let _waits = self.waiting.one_more();
                    time::timeout(wait, place).await
                };
                match place {
                    Ok(Ok(place)) => place,
                    Ok(Err(_)) => {
                        return Err(Problem::NotConnected("the database was closed".to_owned()));
                    }
                    Err(_) => return Err(self.busy(access, others)),
                }
            }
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
            inbox: Mutex::new(None),
            waited: began.elapsed(),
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

    /// The connection for what only reads: a database in memory has one for everything.
    fn reads(&self) -> Access {
        match self.settings.path {
            Some(_) => Access::Reads,
            None => Access::Writes,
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
                "a transaction or a stream is still open, and a database in memory has only one \
                 connection: end it before the next statement"
                    .to_owned(),
            )
        } else if access == Access::Writes {
            Problem::NotConnected(format!(
                "other transactions of this program were changing the database for longer than \
                 `wait` ({wait:?})"
            ))
        } else {
            let count = self.settings.readers;
            Problem::NotConnected(format!(
                "all {count} connections for reading were in use for longer than `wait` ({wait:?})"
            ))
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
            let statement = Arc::new(Written {
                text: statement.text('?').into_owned(),
                statement,
            });
            if self.settings.path.is_some() && tables::may_read(&statement.text) {
                let taken = self.take(Access::Reads, others).await?;
                let answer = taken.run_alone(Arc::clone(&statement), Access::Reads);
                if let Some(answer) = answer.await? {
                    return Ok(answer);
                }
            }
            let taken = self.take(Access::Writes, others).await?;
            let answer = taken.run_alone(statement, Access::Writes).await?;
            Ok(answer.unwrap_or_default())
        })
    }

    /// A stream only reads. In a transaction, it can also have the rows of a statement that changes
    /// something.
    fn open_rows(self: Arc<Self>, statement: Statement) -> Waiting<Arc<dyn Rows>> {
        let others = self.others();
        Box::pin(async move {
            let access = self.reads();
            let reader = Session::read(self.take(access, others).await?, statement).await?;
            let reader: Arc<dyn Rows> = Arc::new(reader);
            Ok(reader)
        })
    }

    fn copy_rows(self: Arc<Self>, added: Added) -> Waiting<()> {
        let others = self.others();
        Box::pin(async move {
            let taken = self.take(Access::Writes, others).await?;
            taken.work(move |desk| desk.copy_alone(&added)).await
        })
    }

    fn migrate(self: Arc<Self>, all: Vec<Migration>, within: Duration) -> Waiting<()> {
        let others = self.others();
        Box::pin(async move {
            let all = Arc::new(all);
            loop {
                let taken = self.take(Access::Writes, others).await?;
                let all = Arc::clone(&all);
                let applied = taken.work_for(within, move |desk| desk.migrate(&all, within));
                if !applied.await? {
                    return Ok(());
                }
            }
        })
    }

    fn begin(self: Arc<Self>, isolation: Isolation) -> Waiting<Arc<dyn Transaction>> {
        let others = self.others();
        Box::pin(async move {
            let access = match isolation {
                Isolation::ReadOnly | Isolation::SerializableReadOnly | Isolation::Reading => {
                    self.reads()
                }
                Isolation::Standard | Isolation::RepeatableRead | Isolation::Serializable => {
                    Access::Writes
                }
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
        *self.closing.lock().unwrap_or_else(PoisonError::into_inner) = Some(Owed::begin());
        self.reading.close();
        self.writing.close();
    }
}

impl Hold {
    /// Gives work to the thread that is with the connection, or to a new one.
    fn send(self: &Arc<Hold>, errand: Errand) {
        let mut inbox = self.inbox.lock().unwrap_or_else(PoisonError::into_inner);
        let errand = match &*inbox {
            None => errand,
            Some(sender) => match sender.send(errand) {
                Ok(()) => return,
                Err(mpsc::SendError(errand)) => errand,
            },
        };
        let (sender, more) = mpsc::channel();
        *inbox = Some(sender);
        let hold = Arc::clone(self);
        drop(reactor::tokio().spawn_blocking(move || {
            let link = hold.link.as_ref();
            let tell =
                link.and_then(|link| link.serve(&hold.pool.settings, errand, &more, &hold.inbox));
            drop(hold);
            if let Some(tell) = tell {
                tell();
            }
        }));
    }
}

impl Taken {
    /// Does `work` with the connection on a thread that may block. If the task stops to wait, the
    /// work ends as soon as `SQLite` can end it, and the connection is only free then.
    async fn work<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Desk<'_>) -> Result<T, Problem> + Send + 'static,
    ) -> Result<T, Problem> {
        self.work_for(self.0.pool.settings.limit, work).await
    }

    async fn work_for<T: Send + 'static>(
        &self,
        limit: Duration,
        work: impl FnOnce(&mut Desk<'_>) -> Result<T, Problem> + Send + 'static,
    ) -> Result<T, Problem> {
        let stop = Stop::default();
        let time = Time {
            limit,
            stop: Arc::clone(&stop.0),
        };
        let (tell, told) = oneshot::channel();
        self.0.send(Box::new(move |desk| {
            let result = desk.link.timed(time, || work(desk));
            // The task may not wait any more.
            Box::new(|| drop(tell.send(result)))
        }));
        let stopped = || Problem::ConnectionLost("the thread of the database stopped".to_owned());
        told.await.unwrap_or_else(|_| Err(stopped()))
    }

    async fn run_alone(
        &self,
        written: Arc<Written>,
        access: Access,
    ) -> Result<Option<Answer>, Problem> {
        let answer = self.work(move |desk| {
            let Written { text, statement } = &*written;
            desk.run_alone(text, statement, access)
        });
        let mut answer = answer.await?;
        if let Some(answer) = &mut answer {
            answer.waited = self.0.waited;
        }
        Ok(answer)
    }
}

impl Line for Taken {
    fn wait(&self) -> Wait {
        self.0.pool.wait()
    }

    fn limit(&self) -> Duration {
        self.0.pool.settings.limit
    }

    fn waited(&self) -> Duration {
        self.0.waited
    }

    async fn begin(&self, isolation: Isolation) -> Result<(), Problem> {
        self.work(move |desk| desk.begin(isolation)).await
    }

    async fn run(&self, statement: Statement) -> Result<Answer, Problem> {
        self.work(move |desk| desk.run_inside(&statement)).await
    }

    async fn command(&self, command: String) -> Result<(), Problem> {
        self.work(move |desk| desk.command(&command)).await
    }

    async fn open_rows(&self, number: u32, statement: Statement) -> Result<(), Problem> {
        self.work(move |desk| desk.open_rows(number, &statement))
            .await
    }

    async fn next_rows(&self, number: u32) -> Result<Option<Answer>, Problem> {
        self.work(move |desk| desk.next_rows(number)).await
    }

    async fn close_rows(&self, number: u32) -> Result<(), Problem> {
        self.work(move |desk| {
            desk.close_rows(number);
            Ok(())
        })
        .await
    }

    async fn copy_rows(&self, added: Added) -> Result<(), Problem> {
        self.work(move |desk| desk.copy_inside(&added)).await
    }

    async fn commit(&self) -> Result<(), Problem> {
        self.work(desk::commit).await
    }

    async fn roll_back(&self) {
        // What is left here is taken back before the next use of the connection.
        self.work(desk::roll_back).await.ok();
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let side = self.pool.side(self.access);
        if let Some(link) = self.link.take()
            && !link.is_spent.load(Ordering::Acquire)
            && !side.places.is_closed()
        {
            side.idle().push(link);
        }
    }
}
