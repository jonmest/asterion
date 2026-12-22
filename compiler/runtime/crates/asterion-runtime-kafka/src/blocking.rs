//! Calls of `librdkafka` that block their thread, on the threads of Tokio for such work.

use asterion_runtime_io::reactor;

use crate::problems::Problem;

/// Runs `work` on a thread that may block, and waits for it.
pub(crate) async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Problem> + Send + 'static,
) -> Result<T, Problem> {
    let ended = reactor::tokio().spawn_blocking(work).await;
    ended.unwrap_or_else(|_| Err(Problem::refused("the client of Kafka stopped".to_owned())))
}

/// Something of `librdkafka` whose end blocks its thread, so that it ends on one that may block,
/// whoever drops it.
pub(crate) struct EndsElsewhere<T: Send + 'static>(Option<T>);

impl<T: Send + 'static> EndsElsewhere<T> {
    pub(crate) fn new(thing: T) -> EndsElsewhere<T> {
        EndsElsewhere(Some(thing))
    }

    /// The thing, which is there until this is dropped.
    pub(crate) fn get(&self) -> Option<&T> {
        self.0.as_ref()
    }
}

impl<T: Send + 'static> Drop for EndsElsewhere<T> {
    fn drop(&mut self) {
        if let Some(thing) = self.0.take() {
            drop(reactor::tokio().spawn_blocking(move || drop(thing)));
        }
    }
}
