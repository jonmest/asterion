//! The request that a task of a web server answers (PRG-19). While the request function of a
//! server runs, its task, and the tasks that it starts, know the request: `body_stream` reads its
//! body, and `response_stream` answers it in parts.

use std::collections::BTreeMap;
use std::mem;
use std::sync::Mutex;

use asterion_abi::{Kind, SHAPE, Shape};
use asterion_runtime_fibers::calls;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_panics::failure;
use asterion_runtime_tasks as tasks;
use asterion_runtime_values::bytes;
use asterion_runtime_values::{text, values};

use super::answers;
use crate::streams;

/// A request that a request function answers.
#[derive(Debug, Clone, Copy)]
struct Running {
    /// The value of `Asked`, which this holds a reference to.
    asked: u64,
    /// Whether `response_stream` answered it, so that the response of the function is not sent.
    answered: bool,
}

/// The requests whose function runs, by the task that runs it, or 0 outside of tasks.
static RUNNING: Mutex<BTreeMap<u64, Running>> = Mutex::new(BTreeMap::new());

/// The field of `Asked` with the request.
const REQUEST: u32 = 1;

/// The status of the answer to a request whose function failed.
const FAILED: u64 = 500;

/// `http_call_handler(asked, handler)`: calls the request function `handler` with the request of
/// `asked` and `handlers`, while the task knows its request. Gives back `Some(response)`, `None`
/// if the function answered in parts, or the stop signal of the function, after which the request
/// waits no more. A failure of the
/// function, which the closure gives as `Err` with its text, is an answer with the status 500, and
/// its text goes to the standard error output, except in tests.
#[must_use]
pub fn call_handler(asked: u64, handler: u64, handlers: u64) -> Pair {
    let task = tasks::running_task().unwrap_or(0);
    // The tasks that the function starts read `asked` too, on other threads: its counts change
    // atomically.
    objects::share(asked);
    objects::retain(asked);
    let before = lock(|running| {
        running.insert(
            task,
            Running {
                asked,
                answered: false,
            },
        )
    });
    let request = objects::field(asked, REQUEST);
    let watch = answers::watch_of(objects::field(asked, 0));
    if let Some(watch) = &watch {
        watch.answered_by(task);
    }
    let ended = calls::call(handler, handlers, &[request]);
    if let Some(watch) = &watch {
        watch.answered_by(0);
    }
    let after = lock(|running| match before.flatten() {
        Some(before) => running.insert(task, before),
        None => running.remove(&task),
    });
    let answered = after.flatten().is_some_and(|after| after.answered);
    let number = objects::field(asked, 0);
    streams::end_body(number);
    objects::release(asked);
    if ended.status != 0 {
        answers::forget(number);
        return ended;
    }
    if answered {
        objects::release(ended.value);
        return answer_of(text::none());
    }
    answer_of(response(ended.value))
}

/// A `Pair` with a value and no stop signal.
fn answer_of(value: u64) -> Pair {
    Pair { value, status: 0 }
}

/// `Some` of the response for the result of a request function, which it takes.
fn response(result: u64) -> u64 {
    let inside = objects::field(result, 0);
    if tag(result) == 0 {
        objects::retain(inside);
        objects::release(result);
        return text::some_object(inside);
    }
    if !failure::in_tests() {
        eprintln!("error: {}", text::string(inside));
    }
    objects::release(result);
    text::some_object(failed())
}

/// The variant of an object.
fn tag(object: u64) -> u16 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(0, |shape| shape.tag)
}

/// The answer to a request whose function failed: 500, without headers or a body.
fn failed() -> u64 {
    let headers = objects::new_array(0, Kind::Objects);
    let body = bytes::array(&[]);
    values::fields(0, &[FAILED, headers, body], 0b110)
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
    find(|running| !mem::replace(&mut running.answered, true)).map_or_else(text::none, |found| {
        objects::retain(found);
        text::some_object(found)
    })
}

/// The `Asked` of the nearest task with a request, if `take` agrees to give it.
fn find(take: impl FnOnce(&mut Running) -> bool) -> Option<u64> {
    let mut lineage = tasks::lineage();
    if lineage.is_empty() {
        lineage.push(0);
    }
    lock(|running| {
        let found = lineage
            .iter()
            .find_map(|task| running.get_mut(task).map(|_| *task))?;
        let entry = running.get_mut(&found)?;
        take(entry).then_some(entry.asked)
    })
    .flatten()
}

/// Does something with the requests that run.
fn lock<R>(change: impl FnOnce(&mut BTreeMap<u64, Running>) -> R) -> Option<R> {
    RUNNING.lock().ok().map(|mut running| change(&mut running))
}

#[cfg(test)]
mod tests_of_requests {
    use asterion_runtime_objects::objects;

    use super::failed;

    #[test]
    fn a_failed_request_is_answered_with_500() {
        let response = failed();
        assert_eq!(objects::field(response, 0), 500);
        assert_eq!(objects::field_count(objects::field(response, 1)), 0);
        objects::release(response);
    }
}
