//! What the program has of a member: joining, the next message, what is done, and leaving.

use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use asterion_runtime_values::text;
use rdkafka::consumer::Consumer as _;
use tokio::sync::oneshot;
use tokio::time;

use super::shared::{Shared, lock};
use crate::client::Client;
use crate::messages::{Place, Received};
use crate::problems::Problem;
use crate::settings::Group;

/// How long the program waits for the end of a membership.
const LEAVE: Duration = Duration::from_secs(15);

/// A member of a group.
pub(crate) struct Member {
    shared: Arc<Shared>,
    /// Hears when the thread of the member has ended.
    left: Mutex<Option<oneshot::Receiver<()>>>,
}

/// A message on its way to the program. If it does not get there, because its task was cancelled,
/// it is given again.
pub(crate) struct Given {
    shared: Arc<Shared>,
    message: Option<Received>,
}

impl Given {
    /// A new `Some(Received)` of the program, which has the message now.
    pub(crate) fn object(mut self) -> u64 {
        match self.message.take() {
            Some(message) => text::some_object(message.object()),
            None => text::none(),
        }
    }

    /// The message, for a test, which has it now.
    #[cfg(test)]
    pub(crate) fn into_message(mut self) -> Option<Received> {
        self.message.take()
    }
}

impl Drop for Given {
    fn drop(&mut self) {
        if let Some(message) = self.message.take() {
            let partition = message.place.partition();
            lock(&self.shared.state).lines.put_back(&partition, message);
            self.shared.came.notify_waiters();
        }
    }
}

impl Member {
    /// Joins a group. The first messages come when the group has shared out its partitions.
    pub(crate) async fn join(client: &Client, group: Group) -> Result<Member, Problem> {
        let shared = Arc::new(Shared::new());
        let (joined, has_joined) = oneshot::channel();
        let (left, has_left) = oneshot::channel();
        // It ends the membership if this function is not waited for any longer.
        let member = Member {
            shared: Arc::clone(&shared),
            left: Mutex::new(Some(has_left)),
        };
        let settings = client.settings.clone();
        let thread = thread::Builder::new().name("kafka-member".to_owned());
        let started = thread.spawn(move || {
            shared.live(&settings, &group, joined);
            // Nobody waits if the program ended.
            left.send(()).ok();
        });
        let refused =
            |reason: String| Problem::refused(format!("no thread for a member: {reason}"));
        started.map_err(|error| refused(error.to_string()))?;
        let has_joined = has_joined.await;
        has_joined.unwrap_or_else(|_| Err(refused("it stopped".to_owned())))?;
        Ok(member)
    }

    /// Waits for a message of a partition of which none is being handled.
    pub(crate) async fn next(&self) -> Result<Given, Problem> {
        loop {
            let mut came = pin!(self.shared.came.notified());
            came.as_mut().enable();
            // First, so that the messages of other partitions cannot hide it.
            let problem = lock(&self.shared.problem).clone();
            if let Some(problem) = problem {
                return Err(problem);
            }
            if let Some(message) = self.shared.take() {
                return Ok(Given {
                    shared: Arc::clone(&self.shared),
                    message: Some(message),
                });
            }
            came.await;
        }
    }

    /// Notes that a message is done.
    pub(crate) fn done(&self, place: &Place) {
        let mut state = lock(&self.shared.state);
        let is_ours = state.lines.end(&place.partition(), place.offset);
        // Noted under the lock, so that a partition cannot go between the end and the note.
        if let (true, Some(consumer)) = (is_ours, &state.consumer) {
            // It fails only if the partition has gone, and then the message comes again.
            let noted = consumer.store_offset(&place.topic, place.partition, place.offset);
            drop(noted);
        }
        drop(state);
        self.shared.ended.notify_all();
        self.shared.came.notify_waiters();
    }

    /// Ends the membership: tells the servers what is done, and gives the partitions to the other
    /// members at once.
    pub(crate) async fn leave(&self) {
        self.shared.end();
        let left = lock(&self.left).take();
        if let Some(left) = left {
            drop(time::timeout(LEAVE, left).await);
        }
    }
}

impl Drop for Member {
    fn drop(&mut self) {
        self.shared.end();
    }
}
