//! What a server says when it takes no more connections.

use std::io;
use std::time::{Duration, Instant};

use asterion_runtime_panics::notes::{self, Level};

/// How long the same is not said again.
const QUIET: Duration = Duration::from_secs(60);

/// Says the reasons of one server, each at most once in a minute.
#[derive(Debug, Default)]
pub(super) struct Full {
    most: Option<Instant>,
    system: Option<Instant>,
}

impl Full {
    /// As many connections are open as `most` says.
    pub(super) fn reached(&mut self, address: &str, most: usize) {
        if is_due(&mut self.most, Instant::now()) {
            let open = if most == 1 {
                "1 connection is open".to_owned()
            } else {
                format!("{most} connections are open")
            };
            say(&format!(
                "{address}: {open}, which is `most` of the server, and others wait: those \
                 without a request are closed, the longest idle first"
            ));
        }
    }

    /// The system gave no connection. A client that left before it was taken is nothing to say.
    pub(super) fn refused(&mut self, address: &str, error: &io::Error) {
        let is_ours = matches!(
            error.raw_os_error(),
            Some(libc::EMFILE | libc::ENFILE | libc::ENOBUFS | libc::ENOMEM)
        );
        if is_ours && is_due(&mut self.system, Instant::now()) {
            say(&format!(
                "{address}: the system gives the program no more connections, and others wait: {error}"
            ));
        }
    }
}

/// Whether something can be said again at `now`, which is then the last time that it was.
fn is_due(last: &mut Option<Instant>, now: Instant) -> bool {
    let is_due = last.is_none_or(|last| now.saturating_duration_since(last) >= QUIET);
    if is_due {
        *last = Some(now);
    }
    is_due
}

fn say(text: &str) {
    notes::say(Level::Warning, &format!("warning: {text}"));
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    // [PRG-182]
    #[test]
    fn the_same_is_said_once_in_a_minute() {
        let start = Instant::now();
        let mut last = None;
        let said = [0, 1, 59, 60, 61, 125]
            .map(|seconds| super::is_due(&mut last, start + Duration::from_secs(seconds)));
        assert_eq!(said, [true, false, false, true, false, true]);
    }
}
