//! Transactions, and those inside of them, which are savepoints of Postgres.
//!
//! While a transaction inside another one is open, statements of the outer one, which another task
//! may run, wait for its end: Postgres would count them to the inner one.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use asterion_runtime_io::reactor;
use tokio::sync::{Mutex as Lock, OwnedMutexGuard};
use tokio::time::{self, Duration};

use crate::link;
use crate::pool::{Pool, Taken};
use crate::problems::Problem;
use crate::value::{Answer, Value};

/// What a transaction sees of others: the variants of `Isolation`, in the order of its
/// declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Isolation {
    AsSet,
    RepeatableRead,
    Serializable,
}

/// A transaction that has begun. Dropping it takes its changes back, unless it was committed.
pub(crate) struct Session {
    taken: Arc<Taken>,
    /// How many transactions are around it. Its savepoint has this number.
    depth: u32,
    limit: Duration,
    is_kept: AtomicBool,
    /// Held by the one operation that runs, or by an open transaction inside of this one.
    turn: Arc<Lock<()>>,
    /// The turn of the transaction around this one.
    _outer: Option<OwnedMutexGuard<()>>,
}

impl Session {
    /// Begins a transaction on a connection of its own.
    pub(crate) async fn begin(pool: &Arc<Pool>, isolation: Isolation) -> Result<Session, Problem> {
        let taken = Arc::new(pool.take().await?);
        let command = match isolation {
            Isolation::AsSet => "begin",
            Isolation::RepeatableRead => "begin isolation level repeatable read",
            Isolation::Serializable => "begin isolation level serializable",
        };
        // A session that is dropped takes back what may have begun.
        let session = Session::new(taken, 0, None);
        session.taken.link.command_inside(command).await?;
        Ok(session)
    }

    fn new(taken: Arc<Taken>, depth: u32, outer: Option<OwnedMutexGuard<()>>) -> Session {
        Session {
            limit: taken.link.limit(),
            taken,
            depth,
            is_kept: AtomicBool::new(false),
            turn: Arc::new(Lock::new(())),
            _outer: outer,
        }
    }

    /// Whether its changes were kept, so that it has ended.
    pub(crate) fn is_kept(&self) -> bool {
        self.is_kept.load(Ordering::Acquire)
    }

    /// Waits until no other operation uses the transaction.
    async fn turn(&self) -> Result<OwnedMutexGuard<()>, Problem> {
        let turn = Arc::clone(&self.turn).lock_owned();
        let turn = time::timeout(self.limit, turn).await;
        turn.map_err(|_| link::late(self.limit))
    }

    /// Begins a transaction inside of this one.
    pub(crate) async fn begin_inside(&self, isolation: Isolation) -> Result<Session, Problem> {
        if isolation != Isolation::AsSet {
            return Err(Problem::Rejected {
                code: "25001".to_owned(),
                message: "a transaction inside another one cannot have an isolation level of its \
                          own"
                .to_owned(),
                detail: None,
            });
        }
        let turn = self.turn().await?;
        let depth = self.depth + 1;
        let command = format!("savepoint s{depth}");
        self.taken.link.command_inside(&command).await?;
        Ok(Session::new(Arc::clone(&self.taken), depth, Some(turn)))
    }

    /// Runs a statement in the transaction.
    pub(crate) async fn run(&self, text: &str, values: &[Value]) -> Result<Answer, Problem> {
        let _turn = self.turn().await?;
        self.taken.link.run_inside(text, values).await
    }

    /// Keeps the changes.
    pub(crate) async fn commit(&self) -> Result<(), Problem> {
        let _turn = self.turn().await?;
        let command = if self.depth == 0 {
            "commit".to_owned()
        } else {
            format!("release savepoint s{}", self.depth)
        };
        self.taken.link.commit(&command).await?;
        self.is_kept.store(true, Ordering::Release);
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.is_kept() {
            return;
        }
        if self.depth > 0 {
            self.taken.link.go_back_to(self.depth);
            return;
        }
        let taken = Arc::clone(&self.taken);
        // The connection goes back to the pool when this has ended.
        drop(reactor::tokio().spawn(async move { taken.link.roll_back().await }));
    }
}
