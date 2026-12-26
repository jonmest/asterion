//! What other programs send with `notify`. The connection for it is one of its own, and when it is
//! lost, another one takes its place. What was sent meanwhile is lost, so a program that listens
//! also has to look for itself, and is told when.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_database::{Problem, UNSUPPORTED};
use asterion_runtime_io::reactor;
use tokio::sync::Notify;
use tokio::task::AbortHandle;
use tokio::time::{self, Instant};

use crate::address::Target;
use crate::connection::{Command, Connection, Memory, Work};
use crate::login::{self, Unopened};
use crate::problems::{Case, Place, Stage, Trouble};

/// How often to ask the server whether it is still there.
const ASK: Duration = Duration::from_secs(30);

/// How long it has to answer.
const ANSWER: Duration = Duration::from_secs(5);

/// How often a program looks for itself.
const LOOK: Duration = Duration::from_secs(60);

/// How long to wait before the first new connection, and at most.
const PAUSE: Duration = Duration::from_millis(100);
const LONGEST_PAUSE: Duration = Duration::from_secs(10);

/// How long a server has to take a new connection.
const OPEN: Duration = Duration::from_secs(10);

/// How many texts wait for a program that does not take them. With more, all of them go, and the
/// program is told to look for itself: a server keeps what nobody reads, for all its programs.
const MOST: usize = 1000;

/// How many bytes of a name Postgres keeps.
const LONGEST_NAME: usize = 63;

/// What other programs send to a channel.
pub(crate) struct Listening {
    shared: Arc<Shared>,
    work: AbortHandle,
}

#[derive(Default)]
struct Shared {
    /// The texts that nobody took yet. `None` stands for the wish that the program looks for
    /// itself.
    waiting: Mutex<VecDeque<Option<String>>>,
    added: Notify,
}

impl Shared {
    fn waiting(&self) -> MutexGuard<'_, VecDeque<Option<String>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, text: Option<String>) {
        let mut waiting = self.waiting();
        if waiting.len() >= MOST {
            waiting.clear();
            waiting.push_back(None);
        }
        // To look once is enough.
        if text.is_some() || waiting.back() != Some(&None) {
            waiting.push_back(text);
        }
        self.added.notify_one();
    }
}

impl Listening {
    /// Listens to a channel of the database at `address`.
    ///
    /// # Errors
    /// The address is wrong, no connection was opened within `wait`, or something stands between
    /// the program and the database that passes no notifications on.
    pub(crate) async fn open(
        address: &str,
        channel: &str,
        wait: Duration,
    ) -> Result<Listening, Problem> {
        check_name(channel)?;
        let target = Target::read(address)?;
        let until = Instant::now() + wait;
        let connection = connected(&target, channel, until).await?;
        let shared = Arc::new(Shared::default());
        let work = listen(target, channel.to_owned(), connection, Arc::clone(&shared));
        Ok(Listening {
            shared,
            work: reactor::tokio().spawn(work).abort_handle(),
        })
    }

    /// Waits for the next text. `None` says that the program has to look for itself: at first,
    /// after each new connection, and once a minute.
    pub(crate) async fn next(&self) -> Option<String> {
        loop {
            if let Some(next) = self.shared.waiting().pop_front() {
                return next;
            }
            self.shared.added.notified().await;
        }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.work.abort();
    }
}

/// Listens until nobody wants to hear it any more.
async fn listen(target: Target, channel: String, connection: Connection, shared: Arc<Shared>) {
    let mut connection = Some(connection);
    let mut pause = PAUSE;
    loop {
        if let Some(open) = connection.take() {
            pause = PAUSE;
            hear(open, &shared).await;
        }
        time::sleep(pause).await;
        pause = (pause * 2).min(LONGEST_PAUSE);
        connection = connected(&target, &channel, Instant::now() + OPEN)
            .await
            .ok();
    }
}

/// Passes on what comes until the connection is lost.
async fn hear(mut connection: Connection, shared: &Shared) {
    shared.add(None);
    let mut look = Instant::now() + LOOK;
    loop {
        match time::timeout(ASK, connection.wait_for_notified()).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return,
            Err(_) => {
                if time::timeout(ANSWER, connection.is_there()).await != Ok(true) {
                    return;
                }
            }
        }
        if connection.notified.has_missed || look <= Instant::now() {
            connection.notified.has_missed = false;
            look = Instant::now() + LOOK;
            shared.add(None);
        }
        for text in connection.notified.texts.drain(..) {
            shared.add(Some(text));
        }
    }
}

/// Refuses a name that Postgres would cut, so that the program would listen to another channel than the one it means.
fn check_name(channel: &str) -> Result<(), Problem> {
    let bytes = channel.len();
    if (1..=LONGEST_NAME).contains(&bytes) {
        return Ok(());
    }
    Err(Problem::BadValue(format!(
        "the name of a channel has 1 to {LONGEST_NAME} bytes, and `{channel}` has {bytes}"
    )))
}

/// A connection that listens to a channel.
async fn connected(target: &Target, channel: &str, until: Instant) -> Result<Connection, Problem> {
    let late = || Problem::NotConnected("the server did not answer in time".to_owned());
    let mut connection = login::open(target, until)
        .await
        .map_err(|error| match error {
            Unopened::Never(problem) => problem,
            Unopened::NotYet(why) | Unopened::Full(why) | Unopened::Late(why) => {
                Problem::NotConnected(why)
            }
        })?;
    let text = format!("listen \"{}\"", channel.replace('"', "\"\""));
    let begun = time::timeout_at(until, begin(&mut connection, &text)).await;
    begun.map_err(|_| late())??;
    Ok(connection)
}

/// Checks that notifications can arrive, and begins to listen.
async fn begin(connection: &mut Connection, text: &str) -> Result<(), Problem> {
    let memory = Memory::new();
    let is_direct = connection.is_direct(&memory).await;
    if !is_direct.map_err(|error| problem(error, text))? {
        return Err(Problem::Rejected {
            code: UNSUPPORTED.to_owned(),
            message: "something between the program and the database shares its connections, and \
                      passes no notifications on: use the address of the database itself"
                .to_owned(),
        });
    }
    let mut listen = Command {
        text,
        memory: &memory,
    };
    listen
        .run(connection)
        .await
        .map_err(|error| problem(error, text))
}

fn problem(trouble: Trouble, text: &str) -> Problem {
    let case = Case {
        place: Place::Inside,
        stage: Stage::Asked,
        late: None,
        only_reads: false,
        text,
        values: &[],
    };
    case.problem(Some(trouble))
}

#[cfg(test)]
mod tests {
    use asterion_runtime_database::Problem;

    use super::check_name;

    // [PRG-224]
    #[test]
    fn a_channel_whose_name_the_server_would_cut_is_refused() {
        assert!(check_name(&"x".repeat(63)).is_ok());
        for name in [String::new(), "x".repeat(64), "é".repeat(32)] {
            assert!(matches!(check_name(&name), Err(Problem::BadValue(_))));
        }
    }
}
