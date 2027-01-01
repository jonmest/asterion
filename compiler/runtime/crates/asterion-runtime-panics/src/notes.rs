//! What the runtime library itself says on the standard error, which is why the program ends, such as a
//! panic, or that texts were lost (PRG-299). While the program writes its log as JSON, these are entries of it too, so that a program that
//! reads the log does not meet lines that it cannot read (PRG-33).

use std::fmt::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use asterion_runtime_values::{numbers, text};

use crate::console;

/// How much a line matters, in the order of the variants of `LogLevel` of `std/observe/log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Only for somebody who looks for a mistake.
    Debug,
    /// What was expected.
    Info,
    /// Something is wrong, and the program goes on.
    Warning,
    /// Something could not be done.
    Error,
}

/// How an entry of `std/observe/log` begins that is JSON.
const ENTRY: &[u8] = b"{\"time\":\"";

/// How such a line ends.
pub(crate) const END: &str = "\",\"fields\":{}}\n";

/// Whether the log of the program is JSON.
static IS_JSON: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_json() -> bool {
    IS_JSON.load(Ordering::Relaxed)
}

/// Notes the style of what the program writes to the standard error.
pub fn follow(text: &[u8]) {
    if text.starts_with(ENTRY) {
        IS_JSON.store(true, Ordering::Relaxed);
    }
}

/// Writes a line to the standard error, which begins with `error: ` or `warning: ` if a person should see
/// that at once. An entry of a log has the level instead.
pub fn say(level: Level, line: &str) {
    if is_json() {
        console::print_error(entry(level, line, SystemTime::now()).as_bytes());
    } else {
        console::print_error_line(line.as_bytes());
    }
}

/// A line in the style of the log, with its end.
pub(crate) fn shown(level: Level, line: &str) -> String {
    if is_json() {
        entry(level, line, SystemTime::now())
    } else {
        format!("{line}\n")
    }
}

/// A line as an entry of a log.
fn entry(level: Level, line: &str, now: SystemTime) -> String {
    let line = ["error: ", "warning: "]
        .iter()
        .find_map(|start| line.strip_prefix(start))
        .unwrap_or(line);
    let mut entry = String::new();
    begin(&mut entry, level, now).ok();
    let mut message = Vec::new();
    text::escape_json(line.as_bytes(), |part| message.extend_from_slice(part));
    entry.push_str(&String::from_utf8_lossy(&message));
    entry.push_str(END);
    entry
}

/// Writes an entry up to its message. It takes no memory, because a signal handler writes panics as well.
pub(crate) fn begin(output: &mut impl Write, level: Level, now: SystemTime) -> fmt::Result {
    let since = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = since.as_secs();
    let (year, month, day) = numbers::date(i64::try_from(seconds / 86_400).unwrap_or(0));
    let (hours, minutes) = (seconds / 3600 % 24, seconds / 60 % 60);
    let level = match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    };
    write!(
        output,
        "{{\"time\":\"{year:04}-{month:02}-{day:02}T{hours:02}:{minutes:02}:{:02}.{:06}Z\",\
         \"level\":\"{level}\",\"message\":\"",
        seconds % 60,
        since.subsec_micros()
    )
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::{Level, entry};

    // [PRG-33]
    #[test]
    fn a_line_is_an_entry_with_its_level() {
        let now = UNIX_EPOCH + Duration::from_micros(1_798_151_512_004_000);
        assert_eq!(
            entry(Level::Warning, "warning: \"a\"\n  main.ast:1", now),
            "{\"time\":\"2026-12-24T22:31:52.004000Z\",\"level\":\"warning\",\
             \"message\":\"\\\"a\\\"\\n  main.ast:1\",\"fields\":{}}\n"
        );
    }
}
