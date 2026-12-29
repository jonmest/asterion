//! The open pages, which wait for news of the builds (PKG-22). Each keeps one request open, whose
//! answer is a stream of events: the format that `EventSource` reads in a browser.

use std::io::Write;
use std::net::TcpStream;

/// How the last build went.
pub(crate) enum Outcome {
    Good,
    /// It failed, with these messages.
    Failed(String),
}

/// The open pages.
#[derive(Default)]
pub(crate) struct Pages {
    streams: Vec<TcpStream>,
    /// How many good builds were told, by which a page that comes back finds that it is an old one.
    builds: u64,
}

/// The start of the answer that stays open. A page that lost it asks again after half a second.
const HEAD: &str = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\
                    cache-control: no-store\r\n\r\nretry: 500\n\n";

impl Pages {
    /// Keeps `stream` open as a page that waits for events, and tells it about a failed build. Our
    /// script asks at `target` with `?builds` for the number of good ones as well.
    pub(crate) fn add(&mut self, mut stream: TcpStream, target: &str, outcome: &Outcome) {
        let mut start = HEAD.to_owned();
        if target.ends_with("?builds") {
            let builds = format!("event: builds\ndata: {}\n\n", self.builds);
            start.push_str(&builds);
        }
        if let Outcome::Failed(_) = outcome {
            start.push_str(&event(outcome));
        }
        if stream.write_all(start.as_bytes()).is_ok() {
            self.streams.push(stream);
        }
    }

    /// Tells every page how the build went. A page that was closed is forgotten.
    pub(crate) fn tell(&mut self, outcome: &Outcome) {
        if let Outcome::Good = outcome {
            self.builds = self.builds.saturating_add(1);
        }
        self.send(&event(outcome));
    }

    /// Sends a comment, which a page ignores, to find the pages that were closed.
    pub(crate) fn check(&mut self) {
        self.send(":\n\n");
    }

    fn send(&mut self, text: &str) {
        self.streams
            .retain_mut(|stream| stream.write_all(text.as_bytes()).is_ok());
    }
}

/// The event for `outcome`: `reload`, or `errors` with the messages, one line of data for each of
/// their lines.
fn event(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Good => "event: reload\ndata:\n\n".to_owned(),
        Outcome::Failed(messages) => {
            let mut event = "event: errors\n".to_owned();
            for line in messages.trim_end().lines() {
                event.push_str("data: ");
                event.push_str(line);
                event.push('\n');
            }
            event.push('\n');
            event
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Outcome, event};

    // [PKG-22]
    #[test]
    fn each_line_of_the_messages_is_a_line_of_data() {
        let failed = Outcome::Failed("error: one\n  --> two\n".to_owned());
        assert_eq!(
            event(&failed),
            "event: errors\ndata: error: one\ndata:   --> two\n\n"
        );
        assert_eq!(event(&Outcome::Good), "event: reload\ndata:\n\n");
    }
}
