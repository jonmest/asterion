//! The connections of a program to one database: at most as many as its options say, opened when
//! they are needed, and used again.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{self, Instant};

use crate::link::Link;
use crate::problems::Problem;
use crate::settings::Settings;

/// Connections to one database.
pub(crate) struct Pool {
    settings: Settings,
    /// One place for each connection that can be open.
    places: Arc<Semaphore>,
    /// The connections that nobody uses. The one that was used last is taken first.
    idle: Mutex<Vec<Arc<Link>>>,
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
        let place = time::timeout_at(until, Arc::clone(&self.places).acquire_owned()).await;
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

    /// Closes the connections that nobody uses, and the others when they come back.
    pub(crate) fn close(&self) {
        self.places.close();
        self.idle().clear();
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
