//! What a person should hear of: one line each on the standard error, or in the log of the program if it
//! takes them (PRG-130, PRG-232).
//!
//! A line is about something, such as a server or a partition. As long as it stays as it is, it is said
//! once a minute at most, and there are at most `MOST` lines in a minute. Lines have topics, places,
//! and reasons, but never a key, a value, or a password.

use std::collections::{BTreeMap, VecDeque};
use std::mem;
use std::pin::pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::Notify;

use super::writing;

/// How long nothing is said again about the same thing, and how many lines come in that time.
const QUIET: Duration = Duration::from_secs(60);
const MOST: usize = 30;

/// How many notices wait for a program that takes them. The oldest ones go for new ones.
const WAITING: usize = 1000;

/// How much a notice matters, in the order of the variants of `LogLevel` of `std/observe/log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    Debug,
    Info,
    Warning,
    Error,
}

/// Something that a person should hear of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) level: Level,
    /// What it is about. As long as that is the same, it is said once a minute at most.
    pub(crate) about: String,
    pub(crate) text: String,
    /// The group, the topic, and the message that it is about, or nothing.
    pub(crate) group: String,
    pub(crate) topic: String,
    pub(crate) message: String,
}

impl Notice {
    pub(crate) fn new(level: Level, about: &str, text: &str) -> Notice {
        Notice {
            level,
            about: about.to_owned(),
            text: one_line(text),
            group: String::new(),
            topic: String::new(),
            message: String::new(),
        }
    }

    pub(crate) fn info(about: &str, text: &str) -> Notice {
        Notice::new(Level::Info, about, text)
    }

    pub(crate) fn warning(about: &str, text: &str) -> Notice {
        Notice::new(Level::Warning, about, text)
    }

    pub(crate) fn error(about: &str, text: &str) -> Notice {
        Notice::new(Level::Error, about, text)
    }

    pub(crate) fn of_group(self, group: &str) -> Notice {
        let group = group.to_owned();
        Notice { group, ..self }
    }

    pub(crate) fn of_topic(self, topic: &str) -> Notice {
        let topic = topic.to_owned();
        Notice { topic, ..self }
    }

    pub(crate) fn of_message(self, message: &str) -> Notice {
        let message = message.to_owned();
        Notice { message, ..self }
    }

    fn line(&self) -> String {
        format!("kafka: {}", self.text)
    }
}

/// The notices of a program.
pub(crate) struct Notices {
    said: Mutex<Said>,
    /// A notice came for the program, or it takes no more.
    came: Notify,
}

#[derive(Default)]
struct Said {
    /// Whether the program takes them, and those that it did not get yet.
    is_taken: bool,
    waiting: VecDeque<Notice>,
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
        Notices {
            said: Mutex::new(Said::default()),
            came: Notify::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Said> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says something, unless something was said about the same thing a moment ago. The answer is
    /// whether that was not so.
    pub(crate) fn say(&self, notice: Notice) -> bool {
        let mut said = self.lock();
        let Some(notices) = said.say(notice, Instant::now()) else {
            return false;
        };
        if said.is_taken {
            said.waiting.extend(notices);
            while said.waiting.len() > WAITING {
                said.waiting.pop_front();
            }
            drop(said);
            self.came.notify_waiters();
        } else {
            drop(said);
            for notice in notices {
                writing::line(notice.line());
            }
        }
        true
    }

    /// The program takes the notices from now on.
    pub(crate) fn take(&self) {
        self.lock().is_taken = true;
    }

    /// The program takes no more than those that wait.
    pub(crate) fn leave(&self) {
        self.lock().is_taken = false;
        self.came.notify_waiters();
    }

    /// Waits for a notice that the program takes. `None` when it takes no more, and has all of them.
    pub(crate) async fn next(&self) -> Option<Notice> {
        loop {
            let mut came = pin!(self.came.notified());
            came.as_mut().enable();
            let (next, is_taken) = {
                let mut said = self.lock();
                (said.waiting.pop_front(), said.is_taken)
            };
            if next.is_some() || !is_taken {
                return next;
            }
            came.await;
        }
    }

    /// Writes what the program did not take. It ends.
    pub(crate) fn end(&self) {
        let left = {
            let mut said = self.lock();
            said.is_taken = false;
            mem::take(&mut said.waiting)
        };
        for notice in left {
            writing::line(notice.line());
        }
    }

    /// The lines that were said, for a test.
    #[cfg(test)]
    pub(crate) fn all(&self) -> Vec<String> {
        self.lock().all.clone()
    }
}

impl Said {
    /// What to say for a notice. `None` if there was one about the same a moment ago.
    fn say(&mut self, notice: Notice, now: Instant) -> Option<Vec<Notice>> {
        let is_old = |then: Instant| now.saturating_duration_since(then) >= QUIET;
        self.about.retain(|_, then| !is_old(*then));
        if self.about.contains_key(&notice.about) {
            return None;
        }
        let mut notices = Vec::new();
        if self.begin.is_none_or(is_old) {
            if self.left_out > 0 {
                let text = format!("{} more notices were left out", self.left_out);
                notices.push(Notice::warning("left out", &text));
            }
            (self.begin, self.lines, self.left_out) = (Some(now), 0, 0);
        }
        if self.lines == MOST {
            self.left_out += 1;
            return Some(notices);
        }
        self.lines += 1;
        self.about.insert(notice.about.clone(), now);
        notices.push(notice);
        #[cfg(test)]
        self.all.extend(notices.iter().map(Notice::line));
        Some(notices)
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

    use asterion_runtime_io::reactor;

    use super::{MOST, Notice, Notices, QUIET, Said};

    /// The lines for a notice.
    fn lines(said: &mut Said, about: &str, text: &str, now: Instant) -> Vec<String> {
        let notices = said.say(Notice::warning(about, text), now);
        notices
            .unwrap_or_default()
            .iter()
            .map(Notice::line)
            .collect()
    }

    // [PRG-130]
    #[test]
    fn the_same_is_said_once_a_minute() {
        let start = Instant::now();
        let mut said = Said::default();
        let mut lines = |about, text, now| lines(&mut said, about, text, now);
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
        let mut lines = |about: &str, now| lines(&mut said, about, "text", now);
        let all = (0..1000).flat_map(|number| lines(&number.to_string(), start));
        assert_eq!(all.count(), MOST);
        let later = lines("a", start + QUIET);
        assert_eq!(
            later,
            ["kafka: 970 more notices were left out", "kafka: text"]
        );
    }

    // [PRG-232]
    #[test]
    fn a_program_that_takes_the_notices_gets_all_of_them() {
        let notices = Notices::new();
        let next = |notices: &Notices| {
            let next = reactor::tokio().block_on(notices.next());
            next.map(|notice| notice.text)
        };
        assert_eq!(next(&notices), None, "nobody takes them");
        notices.take();
        notices.say(Notice::info("a", "one"));
        notices.say(Notice::info("b", "two"));
        assert_eq!(next(&notices), Some("one".to_owned()));
        notices.leave();
        assert_eq!(next(&notices), Some("two".to_owned()));
        assert_eq!(next(&notices), None);
    }
}
