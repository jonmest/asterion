//! The request that a task of a web server answers (PRG-19). While the request function of a
//! server runs, its task, and the tasks that it starts, know the request: `reading` reads its
//! body, and `response_stream` answers it in parts. A panic of the function ends only its request
//! (PRG-100).

use std::mem;

use asterion_abi::{PANICKED, SHAPE, Shape};
use asterion_runtime_fibers::calls;
use asterion_runtime_fibers::fibers::{self, Caught};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_panics::failure;
use asterion_runtime_panics::notes::{self, Level};
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::Answers;
use asterion_runtime_values::{bytes, handlers, text, values};

use super::answers;
use super::ending::finishing;
use crate::shapes::{self, Header};
use crate::streams;

/// The status of the answer to a request whose function failed or panicked.
const FAILED: u64 = 500;

/// `http_call_handler(request, handler)`: calls the request function `handler` with `request` and
/// `handlers`, while the task keeps its request (`tasks::keep`), with a mark for
/// whether `response_stream` answered it, so that the response of the function is not sent. The
/// request is shared only if the function starts tasks. Gives back `Some(response)`, `None`
/// if the function answered in parts and that answer has begun, or the stop signal of the function, after which the request
/// waits no more. A failure of the
/// function, which the closure gives as `Err` with its text, is an answer with the status 500, and
/// its text goes to the standard error output with the method and the path, except in tests. So does the text of one after an
/// answer in parts has begun, unless it failed because the client went away. A panic is such an answer as well,
/// and was written where it happened (PRG-100).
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
    let watch = answers::watch_of(number);
    if let Some(watch) = &watch {
        watch.answered_by(task);
    }
    let ended = border(|| calls::call(handler, handlers, &[request]));
    if let Some(watch) = &watch {
        watch.answered_by(0);
    }
    // An answer in parts whose headers could not be sent did not begin.
    let answered =
        tasks::keep(before).is_some_and(|after| after.flag) && !answers::is_waiting(number);
    streams::end_body(number);
    finishing::ended(number);
    let name = name_of(request);
    objects::release(request);
    match ended {
        Ended::Panicked if answered => answer_of(text::none()),
        Ended::Panicked => answer_of(text::some_object(failed())),
        Ended::Other(ended) if ended.status != 0 => {
            answers::forget(number);
            ended
        }
        Ended::Other(ended) if answered => {
            if !watch.is_some_and(|watch| watch.has_left()) {
                note_failure(&name, ended.value);
            }
            objects::release(ended.value);
            answer_of(text::none())
        }
        Ended::Other(ended) => answer_of(response(&name, ended.value)),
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
    failure::name_requests_with(name);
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

/// The method and the path of the request that runs, or the method of the call.
fn name() -> Option<String> {
    let mut answers = Answers::Request;
    let kept = tasks::find_kept(|kept| {
        answers = kept.answers;
        true
    })?;
    Some(match answers {
        Answers::Request => name_of(kept),
        Answers::Call => text::string(kept),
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
        notes::say(Level::Error, OUTSIDE);
        failure::go_on();
    }
}

/// Why a panic in a request ends the program.
const OUTSIDE: &str = "the program ends, because the panic was in a handler that all requests use: \
    what it keeps may be half changed";

/// A `Pair` with a value and no stop signal.
fn answer_of(value: u64) -> Pair {
    Pair { value, status: 0 }
}

/// `Some` of the response for the result of a request function, which it takes.
fn response(name: &str, result: u64) -> u64 {
    let inside = objects::field(result, 0);
    if tag(result) == 0 {
        objects::retain(inside);
        objects::release(result);
        return text::some_object(inside);
    }
    note_failure(name, result);
    objects::release(result);
    text::some_object(failed())
}

/// Writes the text of the failure of a request function, if its result is one.
fn note_failure(name: &str, result: u64) {
    if tag(result) != 0 {
        let reason = text::string(objects::field(result, 0));
        write_line(&format!("{name}: {reason}"));
    }
}

/// `http_write_failure(text)`: writes why a request or a connection failed to the standard error, as for
/// the failure of a request function. A test has nobody who reads it.
pub fn write_failure(text: u64) {
    write_line(&text::string(text));
}

fn write_line(text: &str) {
    if !failure::in_tests() {
        notes::say(Level::Error, &format!("error: {text}"));
    }
}

/// The variant of an object.
fn tag(object: u64) -> u16 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(0, |shape| shape.tag)
}

/// What the client learns when the request function failed or panicked.
const NO_ANSWER: &[u8] = b"{\"title\":\"Internal Server Error\",\"status\":500,\
    \"detail\":\"the server could not answer this request\"}";

/// The answer to a request whose function failed or panicked.
fn failed() -> u64 {
    let headers = shapes::headers(&[Header {
        name: "content-type".to_owned(),
        value: shapes::PROBLEM.to_owned(),
    }]);
    let made = [
        FAILED,
        headers,
        bytes::array(NO_ANSWER),
        text::new(""),
        text::none(),
    ];
    values::fields(0, &made, 0b1_1110)
}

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

#[cfg(test)]
mod tests_of_requests {
    use asterion_runtime_objects::objects;

    use super::failed;

    #[test]
    fn a_failed_request_is_answered_with_500() {
        let response = failed();
        assert_eq!(objects::field_count(response), 5);
        assert_eq!(objects::field(response, 0), 500);
        assert_eq!(objects::field_count(objects::field(response, 1)), 1);
        objects::release(response);
    }
}
