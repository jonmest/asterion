//! Connections with TLS that are being made. The server chooses during the handshake whether it speaks HTTP/2, and then
//! one connection carries many requests. So requests wait for one that is made already, and do not each make their own:
//! a hundred at once would make a hundred, of which all but one are closed after an answer. A server of HTTP/1.1 is
//! known after its first connection, and each request makes its own from then on.
//!
//! A connection is made in a task of its own, so that it goes on when the request leaves that needed it first. If it takes
//! long, another one is tried beside it, because behind one name can be several machines, of which one is gone.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_io::reactor;
use tokio::sync::watch;
use tokio::time::{self, Instant};

use super::opening::{self, Connection};
use crate::client::pool::{self, Origin, Wanted};
use crate::client::target::Target;
use crate::problems::HttpProblem;

/// How long it is tried to make a connection. A request with less time leaves before that.
const LONGEST: Duration = Duration::from_secs(30);

/// How long requests wait for a connection before another one is tried as well.
const SLOW: Duration = Duration::from_millis(500);

/// How many servers are remembered.
const MOST_SERVERS: usize = 10_000;

/// What is known of the servers that were asked with TLS.
static SERVERS: Mutex<BTreeMap<Origin, Server>> = Mutex::new(BTreeMap::new());

struct Server {
    /// How many requests a connection carries at once: one with HTTP/1.1. Before the first one, nobody knows.
    carries: Option<usize>,
    /// How many requests wait for a connection, and how many connections are made.
    waiting: usize,
    making: usize,
    /// When it was begun to make the last one.
    begun: Instant,
    /// Has the reason if the connection that was made last could not be.
    ends: watch::Sender<Option<HttpProblem>>,
}

fn servers() -> MutexGuard<'static, BTreeMap<Origin, Server>> {
    SERVERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a request does that needs a connection.
enum Step {
    /// It makes one for itself.
    Alone,
    /// It waits until one is made.
    Wait,
    /// None could be made, and nobody makes another one.
    Failed(HttpProblem),
}

/// A connection for a request: a kept one, or one that it makes or that is made for all who wait.
pub(in crate::client) async fn connection(
    origin: &Origin,
    target: &Target,
    wanted: Wanted,
) -> Result<Connection, HttpProblem> {
    if let Some(kept) = pool::take_ready(origin, wanted).await {
        return Ok(kept);
    }
    let mut waiting = Waiting::begin(origin);
    let mut problem = None;
    loop {
        // One can have been made since the last look. Whatever ends from here on, `ends` tells.
        waiting.ends.mark_unchanged();
        if let Some(kept) = pool::take_ready(origin, wanted).await {
            return Ok(kept);
        }
        match waiting.step(target, problem.take()) {
            Step::Alone => return opening::open(target).await,
            Step::Failed(problem) => return Err(problem),
            Step::Wait => {}
        }
        if let Ok(Ok(())) = time::timeout(SLOW, waiting.ends.changed()).await {
            problem.clone_from(&waiting.ends.borrow());
        }
    }
}

/// A request that waits, until this is dropped.
struct Waiting<'origin> {
    origin: &'origin Origin,
    ends: watch::Receiver<Option<HttpProblem>>,
}

impl Waiting<'_> {
    fn begin(origin: &Origin) -> Waiting<'_> {
        let mut servers = servers();
        if servers.len() >= MOST_SERVERS {
            servers.retain(|_, server| server.waiting + server.making > 0);
        }
        let server = servers.entry(origin.clone()).or_insert_with(|| Server {
            carries: None,
            waiting: 0,
            making: 0,
            begun: Instant::now(),
            ends: watch::Sender::new(None),
        });
        server.waiting += 1;
        let ends = server.ends.subscribe();
        Waiting { origin, ends }
    }

    /// What the request does now, after it heard that no connection could be made because of `problem`.
    fn step(&self, target: &Target, problem: Option<HttpProblem>) -> Step {
        let mut servers = servers();
        let Some(server) = servers.get_mut(self.origin) else {
            return Step::Alone;
        };
        let carries = server.carries.unwrap_or(usize::MAX);
        if carries == 1 {
            return Step::Alone;
        }
        if let Some(problem) = problem {
            // Another one that is made can still be for this request.
            return if server.making == 0 {
                Step::Failed(problem)
            } else {
                Step::Wait
            };
        }
        let is_slow = server.begun.elapsed() >= SLOW;
        if is_slow || server.making.saturating_mul(carries) < server.waiting {
            server.making += 1;
            server.begun = Instant::now();
            let made = make(self.origin.clone(), target.clone());
            drop(reactor::tokio().spawn(made));
        }
        Step::Wait
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if let Some(server) = servers().get_mut(self.origin) {
            server.waiting -= 1;
        }
    }
}

/// Makes a connection, and keeps it for those who wait.
async fn make(origin: Origin, target: Target) {
    let made = time::timeout(LONGEST, opening::open(&target)).await;
    let late = || HttpProblem::NotConnected("the server did not answer".to_owned());
    let (carries, problem) = match made.unwrap_or_else(|_| Err(late())) {
        Ok(connection) => {
            let carries = connection.carries();
            // The place that it has for a first request is free again.
            let connection = connection.for_others().unwrap_or(connection);
            pool::put(origin.clone(), connection);
            (Some(carries), None)
        }
        Err(problem) => (None, Some(problem)),
    };
    if let Some(server) = servers().get_mut(&origin) {
        server.making -= 1;
        server.carries = carries.or(server.carries);
        server.ends.send_replace(problem);
    }
}
