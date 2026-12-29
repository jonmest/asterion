//! Numbers as a person reads them.

use std::time::Duration;

/// A number of messages for a person.
pub(crate) fn messages(count: i64) -> String {
    match count {
        1 => "1 message".to_owned(),
        count => format!("{count} messages"),
    }
}

/// A length of time for a person.
pub(crate) fn seconds(time: Duration) -> String {
    match time.as_secs() {
        1 => "1 second".to_owned(),
        count @ 0..120 => format!("{count} seconds"),
        count => format!("{} minutes", count / 60),
    }
}
