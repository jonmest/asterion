//! What happens to connections that nobody uses: those that the server closed go, those that are
//! not needed go, and old ones are replaced, so that all of them find a server that has moved.

use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::time::{self, Instant};

use super::places::Pool;
use crate::connection::Connection;
use crate::login;

/// How long to try to open a connection in the place of an old one.
const REPLACE: Duration = Duration::from_secs(5);

/// Looks at the connections of a pool now and then, as long as there is one.
pub(super) async fn look_after(pool: Weak<Pool>) {
    loop {
        let Some(every) = pool.upgrade().map(|pool| pool.settings.care.every) else {
            return;
        };
        time::sleep(every).await;
        let Some(pool) = pool.upgrade().filter(|pool| !pool.places.is_closed()) else {
            return;
        };
        pool.sort_out();
        pool.replace().await;
    }
}

impl Pool {
    /// Closes connections that do not work any more, and those that were not needed for long. One
    /// stays, so that the next statement does not wait for a login.
    fn sort_out(&self) {
        let care = self.settings.care;
        let mut closed = Vec::new();
        {
            let mut idle = self.idle();
            idle.retain_mut(Connection::is_open);
            // The one that was not used for longest is the first.
            while idle.len() > 1
                && idle
                    .first()
                    .is_some_and(|connection| connection.last.elapsed() >= care.idle)
            {
                closed.push(idle.remove(0));
            }
        }
        for connection in closed {
            connection.close();
        }
    }

    /// Opens a connection for each one that is old, and closes that one only then. If the server
    /// does not take a new one, because it is full or its password was changed, the old ones go on.
    async fn replace(self: &Arc<Pool>) {
        while let Ok(place) = Arc::clone(&self.places).try_acquire_owned() {
            let Some(old) = self.take_old() else {
                return;
            };
            let last = old.last;
            let until = Instant::now() + REPLACE;
            if let Ok(mut new) = login::open(&self.settings.target, until).await {
                // It has not been used more than the one before it.
                new.last = last;
                old.close();
                self.put(new);
            } else {
                self.put(old);
                return;
            }
            drop(place);
        }
    }

    /// The first connection that is too old. The ages differ, so that not all end at once.
    fn take_old(&self) -> Option<Connection> {
        // Nine tenths of the age, and up to two more.
        let least = self.settings.care.age * 9 / 10;
        let part = self.settings.care.age / 1000;
        let mut idle = self.idle();
        let old = idle.iter().position(|idle| {
            let spread = part * (idle.key.process.unsigned_abs() % 200);
            idle.opened.elapsed() >= least + spread
        });
        old.map(|position| idle.remove(position))
    }

    /// Puts a connection where it was: those that were not used for longest are first.
    fn put(&self, connection: Connection) {
        if self.places.is_closed() {
            connection.close();
            return;
        }
        let mut idle = self.idle();
        let place = idle.iter().position(|other| other.last > connection.last);
        let place = place.unwrap_or(idle.len());
        idle.insert(place, connection);
    }
}
