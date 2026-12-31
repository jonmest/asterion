//! The request that a task of a web server answers (PRG-19). While the request function of a
//! server runs, its task, and the tasks that it starts, know the request: `reading` reads its
//! body, and `response_stream` answers it in parts. A panic of the function ends only its request
//! (PRG-100).

use std::mem;

use asterion_abi::PANICKED;
use asterion_runtime_fibers::calls;
use asterion_runtime_fibers::fibers::{self, Caught};
use asterion_runtime_io::handles;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_panics::notes::{self, Level};
use asterion_runtime_panics::requests::{self, Of, Running};
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::Answers;
use asterion_runtime_values::{handlers, text, values};

use super::answers::Asked;
use super::ending::finishing;
use crate::shapes;

/// How a request function ended, in the order of the variants of `Handled` in `std/net/http/serving`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handled {
    /// Nothing of an answer was sent.
    Waits,
    /// It answered in parts, and the client has the head of that answer.
    Begun,
    /// It answered in parts, and the client has left.
    Left,
}

impl Handled {
    /// The value of the program.
    fn object(self) -> u64 {
        let tag = match self {
            Handled::Waits => 0,
            Handled::Begun => 1,
            Handled::Left => 2,
        };
        values::fields(tag, &[], 0)
    }
}

/// `http_call_handler(request, handler)`: calls the request function `handler` with `request` and
/// `handlers`, while the task keeps its request (`tasks::keep`), with a mark for whether
/// `response_stream` answered it. The request is shared only if the function starts tasks. Gives back how it ended,
/// or its stop signal, after which the request waits no more. A panic of it is one of `http_panic` then (PRG-100).
#[must_use]
pub fn call_handler(request: u64, handler: u64, handlers: u64) -> Pair {
    let task = tasks::running_task().unwrap_or(0);
    let number = shapes::number_of(request);
    objects::retain(request);
    let before = tasks::keep(Some(tasks::Kept {
        answers: Answers::Request,
        value: request,
        handlers,
        flag: false,
    }));
    // A request that a program made waits for no answer.
    let asked = shapes::arrival_of(request).and_then(handles::find::<Asked>);
    let watch = asked.as_ref().and_then(|asked| asked.watch());
    if let Some(watch) = &watch {
        watch.answered_by(task);
    }
    let ended = border(|| calls::call(handler, handlers, &[request]));
    if let Some(watch) = &watch {
        watch.answered_by(0);
    }
    let is_in_parts = tasks::keep(before).is_some_and(|after| after.flag);
    if let Some(watch) = &watch {
        finishing::ended(number, watch);
    }
    if let Some(asked) = &asked {
        asked.body.end();
    }
    objects::release(request);
    let forget = || {
        if let Some(asked) = &asked {
            asked.forget();
        }
    };
    if let Ended::Other(ended) = ended
        && ended.status != 0
    {
        forget();
        return ended;
    }
    let has_left = || watch.is_some_and(|watch| watch.has_left());
    let outcome = if is_in_parts && has_left() {
        forget();
        Handled::Left
    } else if is_in_parts && !asked.as_ref().is_some_and(|asked| asked.is_waiting()) {
        // One whose headers could not be sent did not begin.
        Handled::Begun
    } else {
        Handled::Waits
    };
    Pair {
        value: outcome.object(),
        status: 0,
    }
}

/// How the function for a request or a call ended.
pub enum Ended {
    /// A panic ended it, and the server goes on.
    Panicked,
    /// It gave its result, or stopped.
    Other(Pair),
}

/// Runs the function for a request or a call so that a panic of it ends only the function (PRG-100),
/// except in a test, which a panic ends. The compiler gives a program with a server the ways out for
/// that. The task keeps what it answers meanwhile (`tasks::keep`).
pub fn border(call: impl FnOnce() -> Pair) -> Ended {
    // 0 for code outside of every task, whose panic ends the program.
    let fiber = fibers::current();
    if fiber == 0 || failure::in_tests() {
        return Ended::Other(call());
    }
    failure::find_requests_with(running);
    let defers = tasks::defers_now();
    let outside = fibers::set_caught(fiber, Caught::Request);
    let ended = call();
    let _request = fibers::set_caught(fiber, outside);
    if ended.status != PANICKED || outside != Caught::No {
        return Ended::Other(ended);
    }
    if ended.value == 0 {
        // The panic of a task of the function that could not let go of what it held, such as one
        // that ran out of stack.
        failure::go_on();
    }
    objects::release(ended.value);
    // The panic may have left deferred code whose end the task never saw.
    tasks::restore_defers(defers);
    Ended::Panicked
}

/// The request or the call that runs, with the method and the path of the request, or the method of the call.
fn running() -> Option<Running> {
    let mut answers = Answers::Request;
    let kept = tasks::find_kept(|kept| {
        answers = kept.answers;
        true
    })?;
    Some(match answers {
        Answers::Request => Running {
            of: Of::Request(shapes::number_of(kept)),
            name: name_of(kept),
        },
        Answers::Call(number) => Running {
            of: Of::Call(number),
            name: text::string(kept),
        },
    })
}

/// The method and the path of a `Request`, without the query, which can hold what nobody else should
/// read.
fn name_of(request: u64) -> String {
    let method = shapes::method(objects::field(request, shapes::METHOD));
    let url = text::string(objects::field(request, shapes::URL));
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let path: String = path
        .chars()
        .map(|character| {
            if character.is_control() {
                '?'
            } else {
                character
            }
        })
        .collect();
    format!("{method} {path}")
}

/// `http_panic(request)`: the first panic of a request that nobody took yet, as an `Option` of `Panic`.
#[must_use]
pub fn panic_of(request: u64) -> u64 {
    some_panic(Of::Request(shapes::number_of(request)))
}

/// The first panic of a request or a call that nobody took yet, as an `Option` of `Panic` of
/// `std/observe/inner/notices`.
#[must_use]
pub fn some_panic(of: Of) -> u64 {
    requests::take(of).map_or_else(text::none, |panicked| {
        let calls: Vec<u64> = panicked.calls.iter().map(|call| text::new(call)).collect();
        let made = [text::new(&panicked.message), values::object_array(&calls)];
        text::some_object(values::fields(0, &made, 0b11))
    })
}

/// Called when the clause of an operation stopped with `signal`. After a panic in a clause of a
/// `handle` outside of the request, what the clause changes can be half changed, and all requests
/// use it, so the program ends (PRG-100).
pub fn clause_stopped(clause: u64, signal: u64) {
    if signal != PANICKED {
        return;
    }
    let mut outside = 0;
    tasks::find_kept(|kept| {
        outside = kept.handlers;
        false
    });
    if outside != 0 && handlers::have_clause(outside, clause) {
        requests::write_left();
        notes::say(Level::Error, OUTSIDE);
        failure::go_on();
    }
}

/// Why a panic in a request ends the program.
const OUTSIDE: &str = "the program ends, because the panic was in a handler that all requests use: \
    what it keeps may be half changed";

/// `http_asked()`: the request of the task, or of a task that waits for the scope that it is in.
pub fn asked() -> u64 {
    find(|_| true).map_or_else(text::none, |found| {
        objects::retain(found);
        text::some_object(found)
    })
}

/// `http_answering()`: the same, if it is not answered in parts yet; it is from now on.
pub fn answering() -> u64 {
    find(|kept| !mem::replace(&mut kept.flag, true)).map_or_else(text::none, |found| {
        objects::retain(found);
        text::some_object(found)
    })
}

/// The `Request` of the nearest task with one, if `take` agrees to give it.
fn find(take: impl FnOnce(&mut tasks::Kept) -> bool) -> Option<u64> {
    tasks::find_kept(|kept| kept.answers == Answers::Request && take(kept))
}
