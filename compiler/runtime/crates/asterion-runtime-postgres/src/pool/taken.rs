//! A connection that somebody uses, and the end of every piece of work on it: the limit, what the
//! server says about it, and what becomes of the connection.

use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_database::{
    Added, Answer, Isolation, Line, Problem, Statement as Asked, Wait,
};
use asterion_runtime_io::machine::clock::Moment;
use asterion_runtime_io::machine::leaving::Owed;
use asterion_runtime_io::reactor::Begun;
use asterion_runtime_io::{race, reactor};
use tokio::sync::OwnedSemaphorePermit;
use tokio::time;

use super::places::{Doing, Pool};
use crate::connection::{
    After, Ask, CloseRows, Command, Connection, Copy, Key, NextRows, OpenRows, Way, Work,
};
use crate::login;
use crate::problems::{Case, Kept, Place, Trouble};
use crate::wire::Status;

/// How long to try to tell the server that it can stop.
const STOP: Duration = Duration::from_secs(5);

/// A connection that somebody uses. It goes back to the pool when it is dropped.
pub(crate) struct Taken {
    /// Empty while it works, and after it was lost.
    connection: Mutex<Option<Connection>>,
    kind: Mutex<Kind>,
    pub(crate) pool: Arc<Pool>,
    /// What others hear when they wait for a connection.
    doing: Arc<Doing>,
    /// How long somebody waited for it.
    waited: Duration,
    place: Option<Arc<OwnedSemaphorePermit>>,
}

/// The transaction on the connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Usual,
    OnlyReads,
}

/// Work with its place in a transaction and its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Task {
    pub(crate) place: Place,
    pub(crate) limit: Duration,
}

/// How work ended.
struct End<T> {
    /// What it gave, or `None` if nothing came from the server any more.
    result: Option<Result<T, Trouble>>,
    /// Why the server was told to stop, if it was.
    stopped: Option<Stopped>,
    /// The work that tells it.
    telling: Option<Begun<()>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stopped {
    Late,
    TooLarge,
}

/// A connection that works. If it is dropped before the end, the server is told to stop, and the
/// connection is closed: that takes back an open transaction even if the server does not hear it.
struct Busy {
    connection: Option<Connection>,
    pool: Arc<Pool>,
    /// Nobody gets the place before the connection is closed, or programs that give up often would have
    /// more connections than they may.
    place: Option<Arc<OwnedSemaphorePermit>>,
    /// The program does not end before the server was told.
    owed: Option<Owed>,
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            let pool = Arc::clone(&self.pool);
            let place = self.place.take();
            let owed = self.owed.take();
            reactor::begin(async move {
                tell(&pool, Way::clone(&connection.way), connection.key).await;
                connection.close();
                drop((place, owed));
            });
        }
    }
}

/// Closes a connection when the server was told to stop what it does for it: a pooler only passes
/// that on while the connection is there.
fn close_after(mut busy: Busy, telling: Option<Begun<()>>) {
    reactor::begin(async move {
        if let Some(telling) = telling {
            telling.await.ok();
        }
        // It was told already.
        drop(busy.connection.take());
        drop(busy);
    });
}

/// Tells the server to stop what it does for a connection.
async fn tell(pool: &Pool, way: Way, key: Key) {
    let told = login::stop(&pool.settings.target, way, key);
    time::timeout(STOP, told).await.ok();
}

impl Taken {
    pub(super) fn new(
        connection: Connection,
        pool: Arc<Pool>,
        place: Option<OwnedSemaphorePermit>,
        waited: Duration,
    ) -> Taken {
        Taken {
            connection: Mutex::new(Some(connection)),
            kind: Mutex::new(Kind::Usual),
            doing: pool.begins(),
            pool,
            waited,
            place: place.map(Arc::new),
        }
    }

    fn connection(&self) -> MutexGuard<'_, Option<Connection>> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that whoever has it runs statements that can leave something, so that it is cleaned before the next
    /// one gets it.
    pub(crate) fn leaves_something(&self) {
        if let Some(connection) = self.connection().as_mut() {
            connection.after.used();
        }
    }

    fn kind(&self) -> Kind {
        *self.kind.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does work on the connection, and says what became of it.
    pub(crate) async fn work<W: Work>(
        &self,
        mut work: W,
        task: Task,
    ) -> Result<W::Output, Problem> {
        let Some(mut connection) = self.connection().take() else {
            return Err(Problem::NotConnected(
                "the connection was lost by an earlier statement; nothing was kept".to_owned(),
            ));
        };
        connection.start();
        self.doing.now(work.text());
        let mut busy = Busy {
            connection: Some(connection),
            pool: Arc::clone(&self.pool),
            place: self.place.as_ref().map(Arc::clone),
            owed: Some(Owed::begin()),
        };
        let Some(connection) = busy.connection.as_mut() else {
            return Err(Problem::NotConnected("there is no connection".to_owned()));
        };
        let end = self.end(&mut work, connection, task).await;
        let case = Case {
            place: task.place,
            stage: connection.stage,
            late: (end.stopped == Some(Stopped::Late)).then_some(task.limit),
            only_reads: self.kind() == Kind::OnlyReads,
            text: work.text(),
            values: work.values(),
        };
        if end.stopped.is_some() {
            connection.after = After::Spent;
        }
        connection.shrink();
        let result = match end.result {
            Some(Ok(value)) => check(connection, task.place).map(|()| value),
            Some(Err(trouble)) => {
                self.learn(connection, &trouble, &case);
                if matches!(trouble, Trouble::TooLarge(_)) {
                    connection.after = After::Spent;
                }
                let is_lost = matches!(trouble, Trouble::Gone(_));
                let problem = case.problem(Some(trouble));
                if is_lost {
                    // There is nobody to tell anything.
                    self.pool.doubt();
                    drop(busy.connection.take());
                }
                Err(problem)
            }
            None => {
                let too_large = Trouble::TooLarge(Kept::Unknown);
                let is_large = end.stopped == Some(Stopped::TooLarge);
                let problem = case.problem(is_large.then_some(too_large));
                self.pool.doubt();
                close_after(busy, end.telling);
                return Err(problem);
            }
        };
        if let Some(connection) = busy.connection.take() {
            *self.connection() = Some(connection);
        }
        result
    }

    /// Waits for the end of work. When its limit runs out, the server is told to stop and has a
    /// moment to say what became of it, because it may have been done in the last one.
    async fn end<W: Work>(
        &self,
        work: &mut W,
        connection: &mut Connection,
        task: Task,
    ) -> End<W::Output> {
        let too_large = Arc::clone(&connection.too_large);
        let way = Arc::clone(&connection.way);
        let key = connection.key;
        let mut running = pin!(work.run(connection));
        let in_time = time::timeout(
            task.limit,
            race::unless(running.as_mut(), too_large.notified()),
        );
        let ended = in_time.await;
        let stopped = match ended {
            Ok(Some(result)) => {
                return End {
                    result: Some(result),
                    stopped: None,
                    telling: None,
                };
            }
            Ok(None) => Stopped::TooLarge,
            Err(_) => Stopped::Late,
        };
        let pool = Arc::clone(&self.pool);
        let telling = reactor::begin_for(async move { tell(&pool, Way::clone(&way), key).await });
        End {
            result: time::timeout(self.pool.settings.care.answer, running)
                .await
                .ok(),
            stopped: Some(stopped),
            telling: Some(telling),
        }
    }

    /// What the pool learns from a trouble: a server that only reads now, or a type that is gone.
    fn learn(&self, connection: &mut Connection, trouble: &Trouble, case: &Case<'_>) {
        let Trouble::Refused(error) = trouble else {
            return;
        };
        match error.code.as_str() {
            "25006" if !case.only_reads => {
                connection.after = After::Spent;
                self.pool.renew();
            }
            "XX000" | "42704" => self.pool.memory.forget_types(),
            _ => {}
        }
    }

    /// Does work within the limit of a statement.
    fn step<W: Work>(
        &self,
        work: W,
        place: Place,
    ) -> impl Future<Output = Result<W::Output, Problem>> {
        let limit = self.pool.settings.limit;
        self.work(work, Task { place, limit })
    }

    fn command<'work>(&'work self, text: &'work str) -> Command<'work> {
        Command {
            text,
            memory: &self.pool.memory,
        }
    }

    /// Runs a statement on its own.
    pub(crate) async fn run_alone(&self, statement: &Asked) -> Result<Answer, Problem> {
        self.ask(statement, Place::Alone).await
    }

    async fn ask(&self, statement: &Asked, place: Place) -> Result<Answer, Problem> {
        let text = statement.text('$');
        let ask = Ask {
            text: &text,
            values: &statement.values,
            memory: &self.pool.memory,
        };
        let mut answer = self.step(ask, place).await?;
        // In a transaction, its beginning says how long it waited.
        if place == Place::Alone {
            answer.waited = self.waited;
        }
        Ok(answer)
    }

    /// Adds rows on its own.
    pub(crate) async fn copy_alone(&self, added: &Added) -> Result<(), Problem> {
        let copy = Copy::new(added, &self.pool.memory, Place::Alone);
        self.step(copy, Place::Alone).await
    }

    /// Whether the next user of the pool can have the connection now, or after it was cleaned.
    pub(super) fn is_done(connection: &Connection) -> bool {
        connection.after != After::Spent && connection.status == Status::Idle
    }
}

/// Fails if a statement ended a transaction or began one that nobody knows about.
fn check(connection: &mut Connection, place: Place) -> Result<(), Problem> {
    let is_open = connection.status != Status::Idle;
    if is_open == (place == Place::Inside) {
        return Ok(());
    }
    connection.after = After::Spent;
    let message = if is_open {
        "the statement began a transaction and did not end it, so its changes were taken back: use \
         `database.transaction`"
    } else {
        "the statement ended the transaction around it: leave out `commit` and `rollback`"
    };
    Err(Problem::Rejected {
        code: "25000".to_owned(),
        message: message.to_owned(),
    })
}

impl Line for Taken {
    fn wait(&self) -> Wait {
        Wait::Aside
    }

    fn limit(&self) -> Duration {
        self.pool.settings.limit
    }

    fn waited(&self) -> Duration {
        self.waited
    }

    async fn begin(&self, isolation: Isolation) -> Result<(), Problem> {
        let kind = match isolation {
            Isolation::ReadOnly | Isolation::SerializableReadOnly | Isolation::Reading => {
                Kind::OnlyReads
            }
            Isolation::Standard | Isolation::RepeatableRead | Isolation::Serializable => {
                Kind::Usual
            }
        };
        *self.kind.lock().unwrap_or_else(PoisonError::into_inner) = kind;
        let begin = match isolation {
            Isolation::Standard => "begin",
            Isolation::RepeatableRead => "begin isolation level repeatable read",
            Isolation::Serializable => "begin isolation level serializable",
            Isolation::ReadOnly => "begin isolation level repeatable read read only",
            Isolation::SerializableReadOnly => "begin isolation level serializable read only",
            Isolation::Reading => {
                self.doing.reads();
                "begin read only"
            }
        };
        self.step(self.command(begin), Place::Inside).await
    }

    async fn run(&self, statement: Asked) -> Result<Answer, Problem> {
        self.ask(&statement, Place::Inside).await
    }

    async fn command(&self, command: String) -> Result<(), Problem> {
        self.step(self.command(&command), Place::Inside).await
    }

    async fn open_rows(&self, number: u32, statement: Asked) -> Result<(), Problem> {
        let open = OpenRows {
            number,
            text: &statement.text('$'),
            values: &statement.values,
            memory: &self.pool.memory,
        };
        self.step(open, Place::Inside).await
    }

    async fn next_rows(&self, number: u32) -> Result<Option<Answer>, Problem> {
        let next = NextRows {
            number,
            memory: &self.pool.memory,
        };
        self.step(next, Place::Inside).await
    }

    async fn close_rows(&self, number: u32) -> Result<(), Problem> {
        let close = CloseRows {
            number,
            memory: &self.pool.memory,
        };
        self.step(close, Place::Inside).await
    }

    async fn copy_rows(&self, added: Added) -> Result<(), Problem> {
        let copy = Copy::new(&added, &self.pool.memory, Place::Inside);
        self.step(copy, Place::Inside).await
    }

    async fn commit(&self) -> Result<(), Problem> {
        let has_failed = self
            .connection()
            .as_ref()
            .is_some_and(|connection| connection.status == Status::Failed);
        if has_failed {
            // The server would take the changes back without saying so.
            return Err(Problem::Rejected {
                code: "25P02".to_owned(),
                message: "the changes were taken back, because a statement of the transaction \
                          failed"
                    .to_owned(),
            });
        }
        self.step(self.command("commit"), Place::Commit).await
    }

    async fn roll_back(&self) {
        let is_open = self.connection().as_ref().is_some_and(|connection| {
            // One that is not used again is closed, which takes the transaction back as well.
            connection.after != After::Spent && connection.status != Status::Idle
        });
        if is_open {
            let task = Task {
                place: Place::Commit,
                limit: self.pool.settings.limit,
            };
            self.work(self.command("rollback"), task).await.ok();
        }
    }
}

/// Takes the limits away that the server has for a statement or a transaction. Which there are
/// depends on its version.
pub(crate) const UNLIMITED: &str = "select pg_catalog.set_config(name, '0', true) \
    from pg_catalog.pg_settings where name in ('statement_timeout', 'transaction_timeout', \
    'idle_in_transaction_session_timeout')";

impl Drop for Taken {
    fn drop(&mut self) {
        self.pool.ends(&self.doing);
        let connection = self.connection().take();
        if let Some(mut connection) = connection {
            connection.last = Moment::now();
            self.pool.give_back(connection, self.place.take());
        }
    }
}
