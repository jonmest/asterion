//! The threads of the reactor as the executor of hyper, which an HTTP/2 connection needs for the
//! work of its streams.

use std::future::Future;

use asterion_runtime_io::reactor;
use hyper::rt::Executor;

/// Starts the work of hyper on the threads of the reactor.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reactor;

impl<F> Executor<F> for Reactor
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    fn execute(&self, work: F) {
        drop(reactor::tokio().spawn(work));
    }
}
