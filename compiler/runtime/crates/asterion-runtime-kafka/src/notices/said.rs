//! What a person should hear of: one line each on the standard error (PRG-130).
//!
//! A line is about something, such as a server or a partition. As long as it stays as it is, it is said
//! once a minute at most, and there are at most `MOST` lines in a minute. Lines have topics, places,
//! and reasons, but never a key, a value, or a password.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::writing;

/// How long nothing is said again about the same thing, and how many lines come in that time.
const QUIET: Duration = Duration::from_secs(60);
const MOST: usize = 30;

/// The lines of a program.
pub(crate) struct Notices(Mutex<Said>);

#[derive(Default)]
struct Said {
    /// What was said in the last minute, and when.
    about: BTreeMap<String, Instant>,
    /// How many lines there were since `begin`, and how many were left out.
    lines: usize,
    left_out: usize,
    begin: Option<Instant>,
    #[cfg(test)]
    all: Vec<String>,
}

impl Notices {
    pub(crate) fn new() -> Notices {
        Notices(Mutex::new(Said::default()))
    }

    fn lock(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says something, unless something was said about the same thing a moment ago. The answer is
    /// whether that was not so.
    pub(crate) fn say(&self, about: &str, text: &str) -> bool {
        let Some(lines) = self.lock().lines_for(about, text, Instant::now()) else {
            return false;
        };
        for line in lines {
            writing::line(line);
        }
        true
    }

    /// The lines that were said, for a test.
    #[cfg(test)]
    pub(crate) fn all(&self) -> Vec<String> {
        self.lock().all.clone()
    }
}

impl Said {
    /// The lines to write for a notice. `None` if there was one about the same a moment ago.
    fn lines_for(&mut self, about: &str, text: &str, now: Instant) -> Option<Vec<String>> {
        let is_old = |then: Instant| now.saturating_duration_since(then) >= QUIET;
        self.about.retain(|_, then| !is_old(*then));
        if self.about.contains_key(about) {
            return None;
        }
        let mut lines = Vec::new();
        if self.begin.is_none_or(is_old) {
            if self.left_out > 0 {
                lines.push(format!(
                    "kafka: {} more notices were left out",
                    self.left_out
                ));
            }
            (self.begin, self.lines, self.left_out) = (Some(now), 0, 0);
        }
        if self.lines == MOST {
            self.left_out += 1;
            return Some(lines);
        }
        self.lines += 1;
        self.about.insert(about.to_owned(), now);
        lines.push(format!("kafka: {}", one_line(text)));
        #[cfg(test)]
        self.all.extend(lines.iter().cloned());
        Some(lines)
    }
}

/// The text without line breaks and other signs that would change what a terminal or a log shows: some
/// of it can come from a server.
fn one_line(text: &str) -> String {
    let shown = |sign: char| if sign.is_control() { ' ' } else { sign };
    text.chars().map(shown).collect()
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{MOST, QUIET, Said};

    // [PRG-130]
    #[test]
    fn the_same_is_said_once_a_minute() {
        let start = Instant::now();
        let mut said = Said::default();
        let mut lines = |about, text, now| said.lines_for(about, text, now).unwrap_or_default();
        assert_eq!(lines("a", "one\n\u{1b}two", start), ["kafka: one  two"]);
        assert!(lines("a", "again", start + QUIET / 2).is_empty());
        assert_eq!(lines("b", "other", start).len(), 1);
        assert_eq!(lines("a", "later", start + QUIET), ["kafka: later"]);
    }

    // [PRG-130]
    #[test]
    fn many_notices_do_not_become_a_flood() {
        let start = Instant::now();
        let mut said = Said::default();
        let mut lines = |about: &str, now| said.lines_for(about, "text", now).unwrap_or_default();
        let all = (0..1000).flat_map(|number| lines(&number.to_string(), start));
        assert_eq!(all.count(), MOST);
        let later = lines("a", start + QUIET);
        assert_eq!(
            later,
            ["kafka: 970 more notices were left out", "kafka: text"]
        );
    }
}
