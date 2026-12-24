//! Transactions, and those inside of them, which are savepoints of the database.
//!
//! While a transaction inside another one is open, statements of the outer one, which another task
//! may run, wait for its end: the database would count them to the inner one.

use std::future::Future;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_io::reactor;
use tokio::sync::{Mutex as Lock, OwnedMutexGuard};
use tokio::time::{self, Duration};

use crate::operations::{Rows, Transaction, Wait, Waiting};
use crate::problems::Problem;
use crate::statements::Statement;
use crate::values::{Added, Answer};

/// How a transaction runs beside others: the variants of `Isolation`, and what they are if nothing can
/// be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isolation {
    /// What the database is set to.
    Standard,
    /// The data as it was when the transaction began.
    RepeatableRead,
    /// As if the transactions ran one after the other.
    Serializable,
    /// The data as it was when the transaction began, without changes.
    ReadOnly,
    /// `Serializable` without changes.
    SerializableReadOnly,
    /// For the rows of one statement, which come in parts. The program has no name for it.
    Reading,
}

/// A connection that a transaction has for itself, and that goes back when it is dropped. Every
/// step ends within the time limit of a statement.
pub trait Line: Send + Sync + 'static {
    /// How a task waits for it.
    fn wait(&self) -> Wait;

    /// How long one statement can take.
    fn limit(&self) -> Duration;

    /// How long somebody waited for it.
    fn waited(&self) -> Duration;

    /// Begins a transaction.
    fn begin(&self, isolation: Isolation) -> impl Future<Output = Result<(), Problem>> + Send;

    /// Runs a statement in the transaction.
    fn run(&self, statement: Statement) -> impl Future<Output = Result<Answer, Problem>> + Send;

    /// Runs a command without an answer in the transaction, such as `savepoint s1`.
    fn command(&self, command: String) -> impl Future<Output = Result<(), Problem>> + Send;

    /// Runs a statement in the transaction, whose rows come in parts and have a number.
    fn open_rows(
        &self,
        number: u32,
        statement: Statement,
    ) -> impl Future<Output = Result<(), Problem>> + Send;

    /// The next rows of the statement with this number, or `None` after the last ones.
    fn next_rows(
        &self,
        number: u32,
    ) -> impl Future<Output = Result<Option<Answer>, Problem>> + Send;

    /// Ends the statement with this number, whose other rows nobody wants.
    fn close_rows(&self, number: u32) -> impl Future<Output = Result<(), Problem>> + Send;

    /// Adds rows to a table in the transaction.
    fn copy_rows(&self, added: Added) -> impl Future<Output = Result<(), Problem>> + Send;

    /// Keeps the changes and ends the transaction.
    fn commit(&self) -> impl Future<Output = Result<(), Problem>> + Send;

    /// Takes the changes back and ends the transaction, if there is one.
    fn roll_back(&self) -> impl Future<Output = ()> + Send;
}

/// A connection with an open transaction, for it and those inside of it.
struct Course<L> {
    line: L,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// Why a statement of the open transaction failed: no other one runs then.
    failed: Option<String>,
    /// The savepoint to go back to before the next statement.
    undo: Option<u32>,
    /// The statements with rows in parts that nobody reads any more, by their numbers.
    unread: Vec<u32>,
    /// How many statements had rows in parts.
    readers: u32,
}

/// A transaction that has begun. Dropping it takes its changes back, unless it was committed.
pub struct Session<L: Line> {
    course: Arc<Course<L>>,
    /// How many transactions are around it. Its savepoint has this number.
    depth: u32,
    is_kept: AtomicBool,
    /// Set when the transaction was finished, also while a transaction inside it is still open.
    has_ended: AtomicBool,
    /// Held by the one operation that runs, or by an open transaction inside of this one.
    turn: Arc<Lock<()>>,
    /// The turn of the transaction around this one.
    _outer: Option<OwnedMutexGuard<()>>,
    /// The transaction around this one, which an inner one keeps alive.
    around: Option<Arc<Session<L>>>,
}

/// A step that has begun. If it is dropped before it is done, the transaction has failed.
struct Step<'course, L> {
    course: &'course Course<L>,
    is_done: bool,
}

impl<L: Line> Course<L> {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Remembers why the transaction failed, if it did not before.
    fn fail(&self, reason: &str) {
        let mut state = self.state();
        state.failed.get_or_insert_with(|| reason.to_owned());
    }

    /// Waits for a step, and remembers that it failed or was stopped in the middle.
    async fn step<T>(&self, work: impl Future<Output = Result<T, Problem>>) -> Result<T, Problem> {
        let mut step = Step {
            course: self,
            is_done: false,
        };
        let result = work.await;
        step.is_done = true;
        if let Err(problem) = &result
            && !matches!(problem, Problem::BadValue(_))
        {
            self.fail(problem.message());
        }
        result
    }

    /// Goes back to the savepoint that was noted, and ends the statements whose rows nobody reads.
    async fn settle(&self) -> Result<(), Problem> {
        let undo = self.state().undo;
        if let Some(savepoint) = undo {
            let command =
                format!("rollback to savepoint s{savepoint}; release savepoint s{savepoint}");
            self.line.command(command).await?;
            let mut state = self.state();
            state.failed = None;
            state.undo = None;
        }
        let unread = mem::take(&mut self.state().unread);
        if self.state().failed.is_none() {
            for number in unread {
                self.step(self.line.close_rows(number)).await?;
            }
        }
        Ok(())
    }

    /// Fails if a statement of the transaction failed before.
    fn check_whole(&self, what: &str) -> Result<(), Problem> {
        match &self.state().failed {
            None => Ok(()),
            Some(failed) => Err(Problem::Rejected {
                code: "25P02".to_owned(),
                message: format!("{what}, because a statement of the transaction failed: {failed}"),
            }),
        }
    }
}

impl<L> Drop for Step<'_, L> {
    fn drop(&mut self) {
        if !self.is_done {
            let mut state = self
                .course
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            state
                .failed
                .get_or_insert_with(|| "it was stopped in the middle".to_owned());
        }
    }
}

impl<L: Line> Session<L> {
    /// Begins a transaction on a connection of its own.
    ///
    /// # Errors
    /// The database could not begin it.
    pub async fn begin(line: L, isolation: Isolation) -> Result<Session<L>, Problem> {
        // A session that is dropped takes back what may have begun.
        let session = Session {
            course: Arc::new(Course {
                line,
                state: Mutex::new(State::default()),
            }),
            depth: 0,
            is_kept: AtomicBool::new(false),
            has_ended: AtomicBool::new(false),
            turn: Arc::new(Lock::new(())),
            _outer: None,
            around: None,
        };
        session.course.line.begin(isolation).await?;
        Ok(session)
    }

    /// Whether this transaction or one around it has ended.
    fn check_live(&self) -> Result<(), Problem> {
        if self.has_ended.load(Ordering::Acquire) {
            return Err(ended("the transaction has ended"));
        }
        let mut around = self.around.clone();
        while let Some(session) = around {
            if session.has_ended.load(Ordering::Acquire) {
                return Err(ended("the transaction around this one has ended"));
            }
            around = session.around.as_ref().map(Arc::clone);
        }
        Ok(())
    }

    /// Waits until no other operation uses the transaction.
    async fn turn(&self) -> Result<OwnedMutexGuard<()>, Problem> {
        self.check_live()?;
        let limit = self.course.line.limit();
        let turn = time::timeout(limit, Arc::clone(&self.turn).lock_owned()).await;
        turn.map_err(|_| Problem::late(limit))
    }

    /// Begins a transaction inside of this one.
    async fn begin_inside(self: Arc<Self>, isolation: Isolation) -> Result<Session<L>, Problem> {
        if isolation != Isolation::Standard {
            return Err(Problem::Rejected {
                code: "25001".to_owned(),
                message:
                    "a transaction inside another one is as the one around it: only the outermost \
                          can have `isolation` or `read_only`"
                        .to_owned(),
            });
        }
        let turn = self.turn().await?;
        self.course.settle().await?;
        self.course.check_whole("no transaction can begin here")?;
        let depth = self.depth + 1;
        // One that is dropped goes back to the savepoint, so it is there before the command runs.
        let command = self.course.line.command(format!("savepoint s{depth}"));
        self.course.step(command).await?;
        Ok(Session {
            course: Arc::clone(&self.course),
            depth,
            is_kept: AtomicBool::new(false),
            has_ended: AtomicBool::new(false),
            turn: Arc::new(Lock::new(())),
            _outer: Some(turn),
            around: Some(self),
        })
    }

    async fn run_inside(&self, statement: Statement) -> Result<Answer, Problem> {
        let _turn = self.turn().await?;
        self.course.settle().await?;
        self.course.check_whole("no other statement can run")?;
        self.course.step(self.course.line.run(statement)).await
    }

    async fn open_inside(self: Arc<Self>, statement: Statement) -> Result<Reader<L>, Problem> {
        let _turn = self.turn().await?;
        self.course.settle().await?;
        self.course.check_whole("no other statement can run")?;
        let number = {
            let mut state = self.course.state();
            state.readers = state.readers.wrapping_add(1);
            state.readers
        };
        let opening = self.course.line.open_rows(number, statement);
        self.course.step(opening).await?;
        Ok(Reader {
            session: Arc::clone(&self),
            number,
            is_alone: false,
            has_ended: AtomicBool::new(false),
        })
    }

    /// Runs a statement whose rows come in parts, in a transaction only for it.
    ///
    /// # Errors
    /// The database did not begin the transaction, or refused the statement.
    pub async fn read(line: L, statement: Statement) -> Result<Reader<L>, Problem> {
        let session = Arc::new(Session::begin(line, Isolation::Reading).await?);
        let mut reader = session.open_inside(statement).await?;
        reader.is_alone = true;
        Ok(reader)
    }

    async fn copy_inside(&self, added: Added) -> Result<(), Problem> {
        let _turn = self.turn().await?;
        self.course.settle().await?;
        self.course.check_whole("no other statement can run")?;
        self.course.step(self.course.line.copy_rows(added)).await
    }

    async fn keep_changes(&self) -> Result<(), Problem> {
        let _turn = self.turn().await?;
        self.course.settle().await?;
        // Postgres would take the changes back without saying so.
        self.course.check_whole("the changes were taken back")?;
        if self.depth == 0 {
            self.course.step(self.course.line.commit()).await?;
        } else {
            let command = format!("release savepoint s{}", self.depth);
            self.course.step(self.course.line.command(command)).await?;
        }
        self.is_kept.store(true, Ordering::Release);
        Ok(())
    }
}

impl<L: Line> Transaction for Session<L> {
    fn run(self: Arc<Self>, statement: Statement) -> Waiting<Answer> {
        Box::pin(async move { self.run_inside(statement).await })
    }

    fn begin(self: Arc<Self>, isolation: Isolation) -> Waiting<Arc<dyn Transaction>> {
        Box::pin(async move {
            let session = self.begin_inside(isolation).await?;
            let session: Arc<dyn Transaction> = Arc::new(session);
            Ok(session)
        })
    }

    fn open_rows(self: Arc<Self>, statement: Statement) -> Waiting<Arc<dyn Rows>> {
        Box::pin(async move {
            let reader: Arc<dyn Rows> = Arc::new(self.open_inside(statement).await?);
            Ok(reader)
        })
    }

    fn copy_rows(self: Arc<Self>, added: Added) -> Waiting<()> {
        Box::pin(async move { self.copy_inside(added).await })
    }

    fn commit(self: Arc<Self>) -> Waiting<()> {
        Box::pin(async move { self.keep_changes().await })
    }

    fn wait(&self) -> Wait {
        self.course.line.wait()
    }

    /// One inside another did not wait for a connection.
    fn waited(&self) -> Duration {
        if self.depth == 0 {
            self.course.line.waited()
        } else {
            Duration::ZERO
        }
    }

    fn is_kept(&self) -> bool {
        self.is_kept.load(Ordering::Acquire)
    }

    fn end(&self) {
        self.has_ended.store(true, Ordering::Release);
    }
}

impl<L: Line> Drop for Session<L> {
    fn drop(&mut self) {
        if self.is_kept.load(Ordering::Acquire) {
            return;
        }
        // This does not wait, so it also works in a task that was cancelled.
        if self.depth > 0 {
            let mut state = self.course.state();
            let first = state.undo.map_or(self.depth, |other| other.min(self.depth));
            state.undo = Some(first);
            return;
        }
        let course = Arc::clone(&self.course);
        // The connection goes back when this has ended.
        let work = async move { course.line.roll_back().await };
        match self.wait() {
            Wait::Aside => drop(reactor::tokio().spawn(work)),
            // The next statement finds the connection free, and not only soon.
            Wait::Here => reactor::block_on(work),
        }
    }
}

/// The rows of a statement in a transaction.
pub struct Reader<L: Line> {
    session: Arc<Session<L>>,
    number: u32,
    /// The transaction is only for this statement.
    is_alone: bool,
    /// The last rows were read.
    has_ended: AtomicBool,
}

impl<L: Line> Reader<L> {
    async fn part(&self) -> Result<Option<Answer>, Problem> {
        if self.has_ended.load(Ordering::Acquire) {
            return Ok(None);
        }
        let session = &self.session;
        let part = {
            let _turn = session.turn().await?;
            session.course.settle().await?;
            session.course.check_whole("no other rows can be read")?;
            let next = session.course.line.next_rows(self.number);
            session.course.step(next).await?
        };
        if part.is_none() {
            self.has_ended.store(true, Ordering::Release);
            if self.is_alone {
                session.keep_changes().await?;
            }
        }
        Ok(part)
    }
}

impl<L: Line> Rows for Reader<L> {
    fn next(self: Arc<Self>) -> Waiting<Option<Answer>> {
        Box::pin(async move { self.part().await })
    }

    fn wait(&self) -> Wait {
        self.session.course.line.wait()
    }
}

impl<L: Line> Drop for Reader<L> {
    fn drop(&mut self) {
        // A transaction only for it ends with it.
        if !self.is_alone && !self.has_ended.load(Ordering::Acquire) {
            self.session.course.state().unread.push(self.number);
        }
    }
}

fn ended(message: &str) -> Problem {
    Problem::Rejected {
        code: "25P01".to_owned(),
        message: message.to_owned(),
    }
}
