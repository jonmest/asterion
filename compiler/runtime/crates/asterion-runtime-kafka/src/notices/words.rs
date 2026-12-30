//! Lengths of time as a person reads them.

use std::time::Duration;

/// A length of time for a person.
pub(crate) fn seconds(time: Duration) -> String {
    match time.as_secs() {
        1 => "1 second".to_owned(),
        count @ 0..120 => format!("{count} seconds"),
        count => format!("{} minutes", count / 60),
    }
}
