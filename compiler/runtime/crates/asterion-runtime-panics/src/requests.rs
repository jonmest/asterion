//! Panics that ended a request of a web server or a call of gRPC (PRG-100). They are for the log of the program, which
//! takes them from here. The program can end before it does, as when the handler of its log is what panicked: then they
//! are on the standard error.

use std::mem;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::notes::{self, Level};

/// What a task of a server answers, with its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    /// A request of HTTP.
    Request(u64),
    /// A call of gRPC.
    Call(u64),
}

/// What runs now, and how a person calls it, such as `GET /orders`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    /// What it is.
    pub of: Of,
    /// The method and the path, or the method of a call.
    pub name: String,
}

/// A panic that ended a request or a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panicked {
    running: Option<Running>,
    /// What went wrong.
    pub message: String,
    /// The calls that led there, the innermost first.
    pub calls: Vec<String>,
}

impl Panicked {
    /// `calls` has a line for each call, each after a line end.
    pub(crate) fn new(running: Option<Running>, message: &str, calls: &str) -> Panicked {
        let calls = calls.lines().map(str::trim).filter(|line| !line.is_empty());
        Panicked {
            running,
            message: message.to_owned(),
            calls: calls.map(str::to_owned).collect(),
        }
    }

    fn text(&self) -> String {
        let name = self.running.as_ref();
        let name = name.map_or_else(String::new, |running| {
            format!(" in the request {}", running.name)
        });
        let calls = self.calls.iter().map(|call| format!("\n  {call}"));
        let calls: String = calls.collect();
        format!("panic{name}: {}{calls}", self.message)
    }
}

/// Those that nobody took yet, the first one first.
static UNTAKEN: Mutex<Vec<Panicked>> = Mutex::new(Vec::new());

fn untaken() -> MutexGuard<'static, Vec<Panicked>> {
    UNTAKEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps a panic until the program takes it. One in code that answers nothing is written at once.
pub(crate) fn note(panicked: Panicked) {
    if panicked.running.is_some() {
        untaken().push(panicked);
    } else {
        notes::say(Level::Error, &panicked.text());
    }
}

/// Takes the first panic of a request or a call, if there is one that nobody took.
#[must_use]
pub fn take(of: Of) -> Option<Panicked> {
    let mut untaken = untaken();
    let is_of = |one: &Panicked| {
        let running = one.running.as_ref();
        running.is_some_and(|running| running.of == of)
    };
    let place = untaken.iter().position(is_of)?;
    Some(untaken.remove(place))
}

/// Writes those that nobody took to the standard error. The program ends.
pub fn write_left() {
    let left = mem::take(&mut *untaken());
    for panicked in left {
        notes::say(Level::Error, &panicked.text());
    }
}

#[cfg(test)]
mod tests {
    use super::{Of, Panicked, Running, note, take};

    // [PRG-100]
    #[test]
    fn the_program_takes_the_panics_of_a_request_in_their_order() {
        let panicked = |of, message| {
            let name = "GET /share/0".to_owned();
            let running = Some(Running { of, name });
            Panicked::new(
                running,
                message,
                "\n  src/a.ast:8 in share\n  src/a.ast:16 in main",
            )
        };
        note(panicked(Of::Request(7), "one"));
        note(panicked(Of::Call(7), "of a call"));
        note(panicked(Of::Request(7), "two"));
        let message = |of| take(of).map(|panicked| panicked.message);
        assert_eq!(message(Of::Request(8)), None);
        assert_eq!(message(Of::Request(7)).as_deref(), Some("one"));
        assert_eq!(message(Of::Request(7)).as_deref(), Some("two"));
        assert_eq!(message(Of::Request(7)), None);
        let last = take(Of::Call(7));
        assert_eq!(
            last.map(|panicked| panicked.text()).as_deref(),
            Some(
                "panic in the request GET /share/0: of a call\n  src/a.ast:8 in share\n  \
                 src/a.ast:16 in main"
            )
        );
    }
}
