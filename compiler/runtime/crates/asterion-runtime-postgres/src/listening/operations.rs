//! The operations of `Postgres` for what other programs send.

use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_database as database;
use asterion_runtime_io::handles::{self, Handle, HasHandle};
use asterion_runtime_io::reactor::{self, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{text, values};

use crate::listening::Listening;

/// How long the first connection may take.
const OPEN: Duration = Duration::from_secs(10);

impl HasHandle for Listening {
    const HANDLE: Handle = Handle::Listening;
    const FIELD: u32 = 1;
}

/// `Postgres.start_listening(url, channel)`.
#[must_use]
pub fn start_listening(url: u64, channel: u64) -> Pair {
    let (url, channel) = (text::string(url), text::string(channel));
    let work = async move { Listening::open(&url, &channel, OPEN).await };
    let waited = reactor::wait(Work::Database, work);
    results::answer(waited, |opened| match opened {
        Ok(listening) => results::ok_object(database::keep_opened(Arc::new(listening), &[])),
        Err(problem) => problem.failure(),
    })
}

/// `Postgres.next_notification(listening)`: a text, or `None` if the program has to look for itself.
#[must_use]
pub fn next_notification(listening: u64) -> Pair {
    let Some(listening) = handles::find::<Listening>(listening) else {
        return failure::raised("the program does not listen any more");
    };
    let work = async move { listening.next().await };
    let waited = reactor::wait(Work::Database, work);
    results::answer(waited, |next| match next {
        Some(next) => values::some_object(text::new(&next)),
        None => values::none_object(),
    })
}

/// `Postgres.stop_listening(listening)`.
#[must_use]
pub fn stop_listening(listening: u64) -> Pair {
    drop(handles::close::<Listening>(listening));
    results::unit()
}

/// Stops listening when the last value that stands for it went.
pub fn unused(held: u64) {
    drop(handles::take_back::<Listening>(held));
}
