//! The connections of a program to one database: at most as many as its options say, opened when
//! they are needed, and used again.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_database::{
    Answer, Database, Isolation, Line, Problem, Session, Statement, Transaction, Usage, Wait,
    Waiters, Waiting,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{self, Duration, Instant};

use crate::link::Link;
use crate::settings::Settings;

/// Connections to one database.
pub(crate) struct Pool {
    settings: Settings,
    /// One place for each connection that can be open.
    places: Arc<Semaphore>,
    /// The connections that nobody uses. The one that was used last is taken first.
    idle: Mutex<Vec<Arc<Link>>>,
    /// How many tasks wait for a connection.
    waiting: Waiters,
}

/// A connection that somebody uses. It goes back to the pool when it is dropped.
pub(crate) struct Taken {
    pub(crate) link: Arc<Link>,
    pool: Arc<Pool>,
    _place: OwnedSemaphorePermit,
}

impl Pool {
    /// A pool with a first connection, so that a wrong address or password shows at once.
    pub(crate) async fn open(settings: Settings) -> Result<Arc<Pool>, Problem> {
        let pool = Arc::new(Pool {
            places: Arc::new(Semaphore::new(settings.connections)),
            settings,
            idle: Mutex::new(Vec::new()),
            waiting: Waiters::default(),
        });
        drop(pool.take().await?);
        Ok(pool)
    }

    fn idle(&self) -> MutexGuard<'_, Vec<Arc<Link>>> {
        self.idle.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a connection that is free, or opens one if there is a place for it, or waits.
    pub(crate) async fn take(self: &Arc<Pool>) -> Result<Taken, Problem> {
        let wait = self.settings.wait;
        let until = Instant::now() + wait;
        let place = {
            let _waits = self.waiting.one_more();
            time::timeout_at(until, Arc::clone(&self.places).acquire_owned()).await
        };
        let place = match place {
            Ok(Ok(place)) => place,
            Ok(Err(_)) => return Err(Problem::NotConnected("the pool was closed".to_owned())),
            Err(_) => {
                return Err(Problem::TimedOut(format!(
                    "all {} connections were in use for {wait:?}",
                    self.settings.connections
                )));
            }
        };
        let link = match self.free() {
            Some(link) => link,
            None => match time::timeout_at(until, Link::open(&self.settings)).await {
                Ok(opened) => Arc::new(opened?),
                Err(_) => {
                    return Err(Problem::NotConnected(format!(
                        "the server did not answer within {wait:?}"
                    )));
                }
            },
        };
        Ok(Taken {
            link,
            pool: Arc::clone(self),
            _place: place,
        })
    }

    /// A connection that nobody uses, that still works, and that is known outside a transaction.
    fn free(&self) -> Option<Arc<Link>> {
        let mut idle = self.idle();
        while let Some(link) = idle.pop() {
            if link.is_usable() && link.is_clean() {
                return Some(link);
            }
        }
        None
    }
}

impl Database for Pool {
    fn wait(&self) -> Wait {
        Wait::Aside
    }

    fn run(self: Arc<Self>, statement: Statement) -> Waiting<Answer> {
        Box::pin(async move { self.take().await?.link.run(&statement).await })
    }

    fn begin(self: Arc<Self>, isolation: Isolation) -> Waiting<Arc<dyn Transaction>> {
        Box::pin(async move {
            let session = Session::begin(self.take().await?, isolation).await?;
            let session: Arc<dyn Transaction> = Arc::new(session);
            Ok(session)
        })
    }

    fn usage(&self) -> Option<Usage> {
        let most = self.settings.connections;
        let busy = most.saturating_sub(self.places.available_permits());
        Some(Usage {
            address: self.settings.address(),
            connections: busy + self.idle().len(),
            busy,
            waiting: self.waiting.count(),
            most,
        })
    }

    /// Closes the connections that nobody uses, and the others when they come back.
    fn close(&self) {
        self.places.close();
        self.idle().clear();
    }
}

impl Line for Taken {
    fn wait(&self) -> Wait {
        Wait::Aside
    }

    fn limit(&self) -> Duration {
        self.link.limit()
    }

    async fn begin(&self, isolation: Isolation) -> Result<(), Problem> {
        self.link.begin(isolation).await
    }

    async fn run(&self, statement: Statement) -> Result<Answer, Problem> {
        self.link.run_inside(&statement).await
    }

    async fn command(&self, command: String) -> Result<(), Problem> {
        self.link.command_inside(&command).await
    }

    async fn commit(&self) -> Result<(), Problem> {
        self.link.commit().await
    }

    async fn roll_back(&self) {
        self.link.roll_back().await;
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        if self.link.is_usable() && self.link.is_clean() && !self.pool.places.is_closed() {
            self.pool.idle().push(Arc::clone(&self.link));
        } else {
            // A connection that may be inside a transaction or still have work to undo is closed.
            self.link.close();
        }
    }
}
