//! How much of the connections to a database is used, for a person who looks into the program.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The connections to a database, as they are used now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    /// Where the database is, without the user and the password.
    pub address: String,
    /// How many connections are open.
    pub connections: usize,
    /// How many of them a statement or a transaction uses.
    pub busy: usize,
    /// How many tasks wait for one.
    pub waiting: usize,
    /// How many can be open.
    pub most: usize,
}

/// Counts the tasks that wait for a connection.
#[derive(Debug, Default)]
pub struct Waiters(AtomicUsize);

/// A task that waits until this is dropped, also when the task is cancelled.
#[derive(Debug)]
pub struct Waits<'pool>(&'pool AtomicUsize);

impl Waiters {
    /// Counts one more, until the value is dropped.
    #[must_use]
    pub fn one_more(&self) -> Waits<'_> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Waits(&self.0)
    }

    /// How many wait now.
    #[must_use]
    pub fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

impl Drop for Waits<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}
