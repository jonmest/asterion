//! One connection to the server, and what is known about it.
//!
//! An operation that is stopped in the middle, because its time is up or its task was cancelled,
//! leaves a connection of which nobody knows what the server still sends. Such a connection is
//! never used again: the server is told to stop the statement, and the connection is closed, which
//! also takes back an open transaction.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_io::reactor;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::task::AbortHandle;
use tokio::time;
use tokio_postgres::types::ToSql;
use tokio_postgres::{CancelToken, Client, Connection, NoTls, Statement};

use crate::problems::Problem;
use crate::settings::Settings;
use crate::tls::{self, Tls};
use crate::value::{Answer, Column, Value, decode, encode};

/// How many statements a connection remembers.
const STATEMENTS: usize = 256;

/// How long to try to tell the server that it can stop.
const CANCEL: Duration = Duration::from_secs(5);

/// A connection to the server.
pub(crate) struct Link {
    client: Client,
    /// Ends the work of the driver for this connection.
    driver: AbortHandle,
    /// How connections to this server are encrypted, if they are.
    tls: Option<Tls>,
    limit: Duration,
    /// The statements that the server has prepared, by their text.
    statements: Mutex<BTreeMap<String, Statement>>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// An operation was stopped in the middle.
    is_broken: bool,
    /// Why a statement of the open transaction failed: Postgres takes no other one then.
    failed: Option<String>,
    /// The savepoint to go back to before the next statement.
    undo: Option<u32>,
    /// Whether the server said that a transaction is open on the connection.
    transaction: Transaction,
}

/// Whether a statement of the connection was in a transaction.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Transaction {
    /// Known to be outside a transaction.
    #[default]
    Outside,
    /// Known, or not known not, to be inside a transaction.
    Inside,
}

impl Link {
    /// Opens a connection.
    pub(crate) async fn open(settings: &Settings) -> Result<Link, Problem> {
        if settings.has_tls() {
            let tls = tls::tls()?;
            let connected = settings.config.connect(tls.clone()).await;
            let (client, connection) = connected.map_err(|error| Problem::of_connecting(&error))?;
            Ok(Link::new(client, connection, Some(tls), settings.limit))
        } else {
            let connected = settings.config.connect(NoTls).await;
            let (client, connection) = connected.map_err(|error| Problem::of_connecting(&error))?;
            Ok(Link::new(client, connection, None, settings.limit))
        }
    }

    fn new<S, T>(
        client: Client,
        connection: Connection<S, T>,
        tls: Option<Tls>,
        limit: Duration,
    ) -> Link
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
        T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        // An error here ends the operation that waits as well, which reports it.
        let driver = reactor::tokio().spawn(async move { connection.await.ok() });
        Link {
            client,
            driver: driver.abort_handle(),
            tls,
            limit,
            statements: Mutex::new(BTreeMap::new()),
            state: Mutex::new(State::default()),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn statements(&self) -> MutexGuard<'_, BTreeMap<String, Statement>> {
        self.statements
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// How long one statement can take.
    pub(crate) fn limit(&self) -> Duration {
        self.limit
    }

    /// Whether the next user of the pool can have it.
    pub(crate) fn is_usable(&self) -> bool {
        !self.state().is_broken && !self.client.is_closed()
    }

    /// Whether the connection is known to be outside a transaction and has nothing left to undo.
    pub(crate) fn is_clean(&self) -> bool {
        let state = self.state();
        !state.is_broken
            && state.transaction == Transaction::Outside
            && state.undo.is_none()
            && state.failed.is_none()
            && !self.client.is_closed()
    }

    /// Notes that a transaction is open on this connection.
    pub(crate) fn begin_transaction(&self) {
        self.state().transaction = Transaction::Inside;
    }

    /// Notes that the connection is outside a transaction, after its commit.
    pub(crate) fn outside_transaction(&self) {
        let mut state = self.state();
        state.transaction = Transaction::Outside;
        state.failed = None;
        state.undo = None;
    }

    /// Closes the connection at once.
    pub(crate) fn close(&self) {
        self.driver.abort();
    }

    /// Does `work` on the connection within the time limit of a statement.
    async fn limited<T>(
        &self,
        work: impl Future<Output = Result<T, Problem>>,
    ) -> Result<T, Problem> {
        if self.state().is_broken {
            let message = "an earlier statement on it was stopped in the middle";
            return Err(Problem::ConnectionLost(message.to_owned()));
        }
        let mut busy = Busy {
            link: self,
            is_done: false,
        };
        match time::timeout(self.limit, work).await {
            Ok(result) => {
                busy.is_done = true;
                if matches!(result, Err(Problem::ConnectionLost(_))) {
                    self.state().is_broken = true;
                }
                result
            }
            Err(_) => Err(late(self.limit)),
        }
    }

    /// Runs a statement on its own.
    pub(crate) async fn run(&self, text: &str, values: &[Value]) -> Result<Answer, Problem> {
        let answer = self
            .limited(async {
                let answer = self.ask(text, values).await;
                let code = answer.as_ref().err().and_then(Problem::code);
                // The tables changed since the statement was prepared, or the server forgot it. It
                // did nothing yet, so it can be prepared and run again.
                if matches!(code, Some("0A000" | "26000")) && self.forget(text) {
                    return self.ask(text, values).await;
                }
                answer
            })
            .await;
        if changes_transaction(text) {
            if answer.is_ok() && self.is_outside().await == Some(true) {
                self.state().transaction = Transaction::Outside;
            } else {
                // An error or an unclear answer leaves the connection unsafe to reuse.
                self.state().transaction = Transaction::Inside;
            }
        }
        answer
    }

    /// Asks the server whether it is outside a transaction. `Some(false)` means inside one, and
    /// `None` means that the server did not answer clearly.
    async fn is_outside(&self) -> Option<bool> {
        let probe = self
            .client
            .batch_execute("ROLLBACK TO SAVEPOINT asterion_status");
        match time::timeout(self.limit, probe).await {
            Ok(Ok(())) => Some(false),
            Ok(Err(error)) => match error.as_db_error().map(|error| error.code().code()) {
                Some("25P01") => Some(true),
                Some("3B001" | "25P02") => Some(false),
                _ => None,
            },
            Err(_) => None,
        }
    }

    /// Runs a statement in the open transaction.
    pub(crate) async fn run_inside(&self, text: &str, values: &[Value]) -> Result<Answer, Problem> {
        self.limited(async {
            self.go_back().await?;
            self.noted(self.ask(text, values).await)
        })
        .await
    }

    /// Runs a command without an answer in the open transaction, such as `savepoint s1`.
    pub(crate) async fn command_inside(&self, command: &str) -> Result<(), Problem> {
        self.limited(async {
            self.go_back().await?;
            self.noted(self.command(command).await)
        })
        .await
    }

    /// Commits, unless a statement of the transaction failed: Postgres would take the changes back
    /// without saying so.
    pub(crate) async fn commit(&self, command: &str) -> Result<(), Problem> {
        self.limited(async {
            self.go_back().await?;
            let failed = self.state().failed.clone();
            if let Some(failed) = failed {
                return Err(Problem::Rejected {
                    code: "25P02".to_owned(),
                    message: format!(
                        "the changes were taken back, because a statement of the transaction \
                         failed: {failed}"
                    ),
                    detail: None,
                });
            }
            self.command(command).await
        })
        .await
    }

    /// Takes back the open transaction. If that does not work, the connection is not used again.
    pub(crate) async fn roll_back(&self) {
        let taken = self.limited(self.command("rollback")).await;
        let mut state = self.state();
        let broken = state.is_broken || taken.is_err();
        *state = State {
            is_broken: broken,
            ..State::default()
        };
    }

    /// Notes that the changes since a savepoint are taken back before the next statement. This
    /// does not wait, so it also works in a task that was cancelled.
    pub(crate) fn go_back_to(&self, savepoint: u32) {
        let mut state = self.state();
        let first = state.undo.map_or(savepoint, |other| other.min(savepoint));
        state.undo = Some(first);
    }

    /// Goes back to the savepoint that was noted.
    async fn go_back(&self) -> Result<(), Problem> {
        let undo = self.state().undo;
        let Some(savepoint) = undo else {
            return Ok(());
        };
        let command = format!("rollback to savepoint s{savepoint}; release savepoint s{savepoint}");
        self.command(&command).await?;
        let mut state = self.state();
        state.undo = None;
        state.failed = None;
        Ok(())
    }

    /// Remembers that a statement of the transaction failed.
    fn noted<T>(&self, result: Result<T, Problem>) -> Result<T, Problem> {
        if let Err(problem) = &result
            && !matches!(problem, Problem::BadValue(_))
        {
            let mut state = self.state();
            state
                .failed
                .get_or_insert_with(|| problem.message().to_owned());
        }
        result
    }

    async fn command(&self, command: &str) -> Result<(), Problem> {
        let done = self.client.batch_execute(command).await;
        done.map_err(|error| Problem::of(&error))
    }

    /// Prepares a statement if the server does not have it yet, runs it, and reads its answer.
    async fn ask(&self, text: &str, values: &[Value]) -> Result<Answer, Problem> {
        let known = self.statements().get(text).cloned();
        let statement = match known {
            Some(statement) => statement,
            None => self.prepare(text).await?,
        };
        let parameters = encode::parameters(values, statement.params())?;
        let parameters: Vec<&(dyn ToSql + Sync)> = parameters
            .iter()
            .map(|parameter| {
                let parameter: &(dyn ToSql + Sync) = parameter;
                parameter
            })
            .collect();
        if statement.columns().is_empty() {
            let count = self.client.execute(&statement, &parameters).await;
            let count = count.map_err(|error| Problem::of(&error))?;
            return Ok(Answer {
                count,
                ..Answer::default()
            });
        }
        let rows = self.client.query(&statement, &parameters).await;
        let rows = rows.map_err(|error| Problem::of(&error))?;
        let columns: Vec<Column> = statement
            .columns()
            .iter()
            .map(|column| Column {
                name: column.name().to_owned(),
                kind: decode::kind(column.type_()),
            })
            .collect();
        let read = rows.iter().map(|row| {
            let values = (0..columns.len()).map(|position| row.try_get(position));
            values.map(|value| value.unwrap_or(Value::Unread)).collect()
        });
        Ok(Answer {
            count: u64::try_from(rows.len()).unwrap_or(u64::MAX),
            rows: read.collect(),
            columns,
        })
    }

    async fn prepare(&self, text: &str) -> Result<Statement, Problem> {
        let statement = self.client.prepare(text).await;
        let statement = statement.map_err(|error| Problem::of(&error))?;
        let mut statements = self.statements();
        // A program that makes ever new texts would fill the memory of the server.
        if statements.len() >= STATEMENTS {
            statements.clear();
        }
        statements.insert(text.to_owned(), statement.clone());
        Ok(statement)
    }

    /// Forgets a prepared statement. Gives back whether there was one.
    fn forget(&self, text: &str) -> bool {
        self.statements().remove(text).is_some()
    }

    /// Tells the server to stop, and closes the connection.
    fn give_up(&self) {
        self.state().is_broken = true;
        let token = self.client.cancel_token();
        let driver = self.driver.clone();
        let tls = self.tls.clone();
        // The end of the connection stops a transaction even if the server does not hear this.
        drop(reactor::tokio().spawn(async move {
            time::timeout(CANCEL, stop(token, tls)).await.ok();
            driver.abort();
        }));
    }
}

/// Asks the server to stop the statement of a connection.
async fn stop(token: CancelToken, tls: Option<Tls>) {
    match tls {
        Some(tls) => token.cancel_query(tls).await.ok(),
        None => token.cancel_query(NoTls).await.ok(),
    };
}

impl Drop for Link {
    fn drop(&mut self) {
        self.driver.abort();
    }
}

/// An operation that has begun. If it is dropped before it is done, the connection is given up.
struct Busy<'link> {
    link: &'link Link,
    is_done: bool,
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        if !self.is_done {
            self.link.give_up();
        }
    }
}

/// Whether `text` begins with a command that can open or close a transaction.
fn changes_transaction(text: &str) -> bool {
    let first = text
        .trim_start()
        .split(|character: char| character.is_whitespace() || character == ';')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        first.as_str(),
        "begin" | "start" | "commit" | "end" | "rollback" | "abort" | "savepoint" | "release"
    )
}

/// The problem of a statement that took too long.
pub(crate) fn late(limit: Duration) -> Problem {
    Problem::TimedOut(format!("a statement took longer than {limit:?}"))
}
