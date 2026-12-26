//! What a server says when it takes no more connections.

use std::io;
use std::time::Instant;

use asterion_runtime_panics::notes::{self, Level};

use super::quiet;

/// Says the reasons of one server, each at most once in a minute.
#[derive(Debug, Default)]
pub(super) struct Full {
    most: Option<Instant>,
    system: Option<Instant>,
}

impl Full {
    /// As many connections are open as `most` says.
    pub(super) fn reached(&mut self, address: &str, most: usize) {
        if quiet::is_due(&mut self.most, Instant::now()) {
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

    /// The system gave no connection. A client that left before it was taken is nothing to say. Gives back whether the
    /// program has as many files open as it may, so that somebody waits.
    pub(super) fn refused(&mut self, address: &str, error: &io::Error) -> bool {
        let is_ours = matches!(
            error.raw_os_error(),
            Some(libc::EMFILE | libc::ENFILE | libc::ENOBUFS | libc::ENOMEM)
        );
        if is_ours && quiet::is_due(&mut self.system, Instant::now()) {
            say(&format!(
                "{address}: the system gives the program no more connections, and others wait: {error}"
            ));
        }
        is_ours
    }
}

fn say(text: &str) {
    notes::say(Level::Warning, &format!("warning: {text}"));
}
