//! What servers and clients have to say, on its way to the log of the program (PRG-299).
//!
//! It comes from the threads of the runtime library, and from tasks that must not wait for a log that is
//! slow. So it is kept here until a task of the program takes it (`std/observe/inner/notices`). What is
//! about the same thing is said once a minute at most, and there is a limit to what waits.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::{self, Display, Formatter};
use std::mem;
use std::pin::pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::notes::Level;
use tokio::sync::Notify;

use super::values::{self, Part};
use crate::reactor::{self, Work};
use crate::results;

/// How long nothing is said again about the same thing, and how many such notices come in that time.
const QUIET: Duration = Duration::from_secs(60);
const MOST: usize = 30;

/// How many notices wait for the program, and how many bytes they have together.
const WAITING: usize = 1000;
const BYTES: usize = 4 << 20;

/// Something that whoever runs the program should hear of.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    /// How much it matters.
    pub level: Level,
    /// What it is about, or nothing. As long as that is the same, it is said once a minute at most.
    pub about: String,
    /// What happened, in the same words each time.
    pub message: String,
    /// What is different from time to time.
    pub fields: Vec<Named>,
}

/// A name with its value.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    /// The name.
    pub name: String,
    /// The value.
    pub value: Part,
}

impl Notice {
    /// A notice without fields.
    #[must_use]
    pub fn new(level: Level, about: &str, message: &str) -> Notice {
        Notice {
            level,
            about: about.to_owned(),
            message: message.to_owned(),
            fields: Vec::new(),
        }
    }

    /// Something that happens as expected.
    #[must_use]
    pub fn info(about: &str, message: &str) -> Notice {
        Notice::new(Level::Info, about, message)
    }

    /// Something that is wrong, and the program goes on.
    #[must_use]
    pub fn warning(about: &str, message: &str) -> Notice {
        Notice::new(Level::Warning, about, message)
    }

    /// Something that could not be done.
    #[must_use]
    pub fn error(about: &str, message: &str) -> Notice {
        Notice::new(Level::Error, about, message)
    }

    /// The notice with one more field.
    #[must_use]
    pub fn with(mut self, name: &str, value: impl Into<Part>) -> Notice {
        self.fields.push(Named {
            name: name.to_owned(),
            value: value.into(),
        });
        self
    }

    /// About how many bytes it takes.
    fn size(&self) -> usize {
        let fields = self.fields.iter();
        let fields = fields.map(|field| field.name.len() + field.value.size());
        self.about.len() + self.message.len() + fields.sum::<usize>()
    }
}

/// The message and the fields in one line.
impl Display for Notice {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)?;
        for Named { name, value } in &self.fields {
            write!(formatter, " {name}={value}")?;
        }
        Ok(())
    }
}

/// The notices of a server or a client that the program did not take yet.
#[derive(Default)]
pub struct Notices {
    said: Mutex<Said>,
    /// A notice came, or no more will.
    came: Notify,
}

/// Something that a notice was about, and when.
struct Lately {
    about: String,
    then: Instant,
}

#[derive(Default)]
struct Said {
    waiting: VecDeque<Notice>,
    /// The size of those that wait.
    bytes: usize,
    /// How many had no room since one had.
    without_room: usize,
    /// Whether nobody says anything any more.
    is_over: bool,
    /// What was said in the last minute. These are few, because there is a limit.
    about: Vec<Lately>,
    /// How many there were since `begin` that are about something, and how many were left out.
    count: usize,
    left_out: usize,
    begin: Option<Instant>,
}

impl Notices {
    fn lock(&self) -> MutexGuard<'_, Said> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Says something, unless something was said about the same thing a moment ago. The answer is whether that was not
    /// so. It never waits.
    pub fn say(&self, notice: Notice) -> bool {
        let is_new = self.lock().say(notice, Instant::now());
        self.came.notify_waiters();
        is_new
    }

    /// Nobody says anything any more: the program gets what waits, and then `None`.
    pub fn end(&self) {
        self.lock().is_over = true;
        self.came.notify_waiters();
    }

    /// The next notice that waits, if there is one.
    pub fn next_now(&self) -> Option<Notice> {
        self.lock().next()
    }

    /// Waits for the next notice. `None` when no more will come.
    pub async fn next(&self) -> Option<Notice> {
        loop {
            let mut came = pin!(self.came.notified());
            came.as_mut().enable();
            {
                let mut said = self.lock();
                let next = said.next();
                if next.is_some() || said.is_over {
                    return next;
                }
            }
            came.await;
        }
    }
}

/// Says how many notices were left out, and why.
fn left_out(count: usize, reason: &str) -> Notice {
    Notice::warning("", "entries were left out")
        .with("count", count)
        .with("reason", reason)
}

impl Said {
    /// Whether there was no notice about the same a moment ago. If there are too many, it is not kept.
    fn say(&mut self, notice: Notice, now: Instant) -> bool {
        if notice.about.is_empty() {
            self.keep(notice);
            return true;
        }
        let is_old = |then: Instant| now.saturating_duration_since(then) >= QUIET;
        self.about.retain(|lately| !is_old(lately.then));
        if self.about.iter().any(|lately| lately.about == notice.about) {
            return false;
        }
        if self.begin.is_none_or(is_old) {
            if self.left_out > 0 {
                self.keep(left_out(self.left_out, "too many came in a minute"));
            }
            (self.begin, self.count, self.left_out) = (Some(now), 0, 0);
        }
        if self.count == MOST {
            self.left_out += 1;
            return true;
        }
        self.count += 1;
        self.about.push(Lately {
            about: notice.about.clone(),
            then: now,
        });
        self.keep(notice);
        true
    }

    /// Keeps a notice for the program, if there is room.
    fn keep(&mut self, notice: Notice) {
        if self.is_over {
            return;
        }
        let size = notice.size();
        let has_room = self.waiting.len() < WAITING && self.bytes.saturating_add(size) <= BYTES;
        if !has_room && !self.waiting.is_empty() {
            self.without_room += 1;
            return;
        }
        if let Some(lost) = self.without_room() {
            self.push(lost);
        }
        self.push(notice);
    }

    fn push(&mut self, notice: Notice) {
        self.bytes += notice.size();
        self.waiting.push_back(notice);
    }

    /// What to say about those that had no room, once.
    fn without_room(&mut self) -> Option<Notice> {
        let count = mem::take(&mut self.without_room);
        (count > 0).then(|| left_out(count, "the log is slow"))
    }

    fn next(&mut self) -> Option<Notice> {
        let Some(next) = self.waiting.pop_front() else {
            return self.without_room();
        };
        self.bytes = self.bytes.saturating_sub(next.size());
        Some(next)
    }
}

/// The notices that programs take, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Notices>>> = Mutex::new(BTreeMap::new());

fn open() -> MutexGuard<'static, BTreeMap<u64, Arc<Notices>>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Those with the number of a `Notices` of the program. What is said to those that ended goes nowhere.
#[must_use]
pub fn of(notices: u64) -> Arc<Notices> {
    let number = objects::field(notices, 0);
    open().get(&number).map(Arc::clone).unwrap_or_default()
}

/// `notices_begin()`: the number of new notices.
#[must_use]
pub fn begin() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    open().insert(number, Arc::default());
    number
}

/// `notices_say(notices, notice)`.
pub fn say(notices: u64, notice: u64) {
    of(notices).say(values::notice(notice));
}

/// `notices_next(notices)`: waits for the next notice, and gives an `Option` of it. `None` says that no more will come.
#[must_use]
pub fn next(notices: u64) -> Pair {
    let notices = of(notices);
    let waited = reactor::wait(Work::Log, async move { notices.next().await });
    results::answer(waited, values::some_notice)
}

/// `notices_next_now(notices)`: the same without waiting. `None` says that there is none now.
#[must_use]
pub fn next_now(notices: u64) -> u64 {
    values::some_notice(of(notices).next_now())
}

/// `notices_end(notices)`: nobody says anything any more.
pub fn end(notices: u64) {
    of(notices).end();
}

/// `notices_forget(notices)`: the program has all of them.
pub fn forget(notices: u64) {
    open().remove(&objects::field(notices, 0));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{BYTES, MOST, Notice, Notices, QUIET, Said, WAITING};
    use crate::reactor;

    /// The lines that the program gets for a notice that is said now.
    fn lines(said: &mut Said, about: &str, message: &str, now: Instant) -> Vec<String> {
        said.say(Notice::warning(about, message), now);
        taken(said)
    }

    fn taken(said: &mut Said) -> Vec<String> {
        let mut lines = Vec::new();
        while let Some(next) = said.next() {
            lines.push(next.to_string());
        }
        lines
    }

    // [PRG-130] [PRG-182]
    #[test]
    fn the_same_is_said_once_in_a_minute() {
        let mut said = Said::default();
        let start = Instant::now();
        assert_eq!(lines(&mut said, "a", "one", start), ["one"]);
        assert!(!said.say(Notice::warning("a", "two"), start + QUIET / 2));
        assert_eq!(taken(&mut said), Vec::<String>::new());
        assert_eq!(lines(&mut said, "b", "two", start + QUIET / 2), ["two"]);
        assert_eq!(lines(&mut said, "a", "three", start + QUIET), ["three"]);
    }

    // [PRG-130]
    #[test]
    fn many_notices_do_not_become_a_flood() {
        let mut said = Said::default();
        let start = Instant::now();
        let count = (0..1000)
            .map(|number| lines(&mut said, &number.to_string(), "text", start).len())
            .sum::<usize>();
        assert_eq!(count, MOST);
        assert_eq!(
            lines(&mut said, "new", "text", start + QUIET),
            [
                "entries were left out count=970 reason=too many came in a minute",
                "text"
            ]
        );
    }

    // [PRG-299]
    #[test]
    fn failures_are_said_each_time() {
        let mut said = Said::default();
        let start = Instant::now();
        for _ in 0..100 {
            assert_eq!(lines(&mut said, "", "failed", start), ["failed"]);
        }
    }

    // [PRG-299]
    #[test]
    fn a_log_that_is_slow_gets_a_thousand_and_the_number_of_the_others() {
        let mut said = Said::default();
        let now = Instant::now();
        for _ in 0..WAITING + 5 {
            said.say(Notice::warning("", "failed"), now);
        }
        let first = said.next().map(|notice| notice.to_string());
        assert_eq!(first.as_deref(), Some("failed"));
        // There is room again: what was left out comes before what is new.
        said.say(Notice::warning("", "new"), now);
        let lines = taken(&mut said);
        assert_eq!(lines.len(), WAITING - 1 + 2);
        assert_eq!(
            lines.get(WAITING - 1..),
            Some(
                &[
                    "entries were left out count=5 reason=the log is slow".to_owned(),
                    "new".to_owned()
                ][..]
            )
        );
    }

    // [PRG-299]
    #[test]
    fn what_waits_has_a_limit_in_bytes_as_well() {
        let mut said = Said::default();
        let now = Instant::now();
        let long = "x".repeat(BYTES / 2);
        // One alone is always kept.
        said.say(
            Notice::warning("", "failed").with("failure", &*"x".repeat(BYTES * 2)),
            now,
        );
        assert_eq!(taken(&mut said).len(), 1);
        for _ in 0..3 {
            said.say(Notice::warning("", "failed").with("failure", &*long), now);
        }
        let lines = taken(&mut said);
        assert_eq!(lines.len(), 2);
        assert_eq!(
            lines.last().map(String::as_str),
            Some("entries were left out count=2 reason=the log is slow")
        );
        assert_eq!(said.bytes, 0);
    }

    // [PRG-299]
    #[test]
    fn a_program_gets_all_that_was_said_before_the_end() {
        let notices = Notices::default();
        let next = || {
            let next = reactor::tokio().block_on(notices.next());
            next.map(|notice| notice.message)
        };
        notices.say(Notice::info("a", "one"));
        notices.say(Notice::info("b", "two"));
        assert_eq!(next(), Some("one".to_owned()));
        notices.end();
        notices.say(Notice::info("c", "three"));
        assert_eq!(next(), Some("two".to_owned()));
        assert_eq!(next(), None);
    }

    // [PRG-299]
    #[test]
    fn a_program_that_waits_hears_of_the_next_one_and_of_the_end() {
        let notices = Arc::new(Notices::default());
        let saying = Arc::clone(&notices);
        let said = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            saying.say(Notice::info("", "one"));
            thread::sleep(Duration::from_millis(20));
            saying.end();
        });
        let all = reactor::tokio().block_on(async {
            let first = notices.next().await.map(|notice| notice.message);
            (first, notices.next().await)
        });
        assert_eq!(all, (Some("one".to_owned()), None));
        assert!(said.join().is_ok());
    }
}
