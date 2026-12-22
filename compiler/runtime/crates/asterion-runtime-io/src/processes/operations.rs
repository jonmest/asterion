//! The operations of `Processes`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_tasks::Work;
use asterion_runtime_values::{bytes, text, values};
use tokio::time;

use super::child::{self, Answer, Child, Exit, Launched};
use super::command;
use super::pipes::{Pipes, Source};
use super::problems::Problem;
use crate::handles::{self, Handle};
use crate::reactor::{self, Waited};
use crate::results;

/// A program that was started and not stopped.
struct Open {
    program: String,
    child: Arc<Child>,
    pipes: Pipes,
}

/// The programs that were started and not stopped, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Open>>> = Mutex::new(BTreeMap::new());

/// What `run` gives.
struct Finished {
    exit: Exit,
    output: Vec<u8>,
    errors: Vec<u8>,
}

/// `Processes.run(command)`.
#[must_use]
pub fn run(command: u64) -> Pair {
    let (start, rest) = command::read(command);
    let program = start.program.clone();
    let (child, answer) = child::launch(start);
    let waited = reactor::wait_there(Work::Program, finish(answer, Arc::clone(&child), rest));
    results::answer(gone_if_stopped(waited, &child), |finished| match finished {
        Ok(finished) => {
            let fields = [
                exit_object(finished.exit),
                bytes::array(&finished.output),
                bytes::array(&finished.errors),
            ];
            results::ok_object(values::fields(0, &fields, 0b111))
        }
        Err(problem) => problem.failure(&program),
    })
}

/// If the task was cancelled, waits until nothing of its program is left, so that the scope of the
/// task does not end before.
fn gone_if_stopped<T>(waited: Waited<T>, child: &Arc<Child>) -> Waited<T> {
    if matches!(waited, Waited::Stopped(_)) {
        let child = Arc::clone(child);
        reactor::wait(Work::Program, async move { child.gone().await });
    }
    waited
}

/// Waits for a program and what it writes. The program is stopped if this future is dropped.
async fn finish(
    answer: Answer,
    child: Arc<Child>,
    rest: command::Use,
) -> Result<Finished, Problem> {
    let Launched {
        guard: _guard,
        pipes,
    } = child::launched(answer).await?;
    pipes.input.begin(rest.input, &child);
    pipes.input.end();
    let pipes = Arc::new(pipes);
    let read = |source: Source| {
        let (child, pipes) = (Arc::clone(&child), Arc::clone(&pipes));
        reactor::tokio().spawn(async move {
            let all = pipes
                .output_of(source)
                .lock()
                .await
                .all(rest.most, &child)
                .await;
            if all.is_none() {
                child.end();
            }
            all
        })
    };
    let (output, errors) = (read(Source::Output), read(Source::Errors));
    let exit = within(rest.within, &child).await;
    let too_much = || Problem::TooMuchOutput(rest.most);
    let output = output.await.ok().flatten().ok_or_else(too_much);
    let errors = errors.await.ok().flatten().ok_or_else(too_much);
    child.gone().await;
    match exit {
        Ok(exit) => Ok(Finished {
            exit,
            output: output?,
            errors: errors?,
        }),
        Err(limit) => Err(Problem::TookTooLong(limit)),
    }
}

/// Waits until a program has ended, or stops it after `limit`, which is then the error.
async fn within(limit: Option<Duration>, child: &Arc<Child>) -> Result<Exit, Duration> {
    let Some(limit) = limit else {
        return Ok(child.exit().await);
    };
    let ended = time::timeout(limit, child.exit()).await;
    ended.map_err(|_| {
        child.end();
        limit
    })
}

/// `Processes.start(command)`.
#[must_use]
pub fn start(command: u64) -> Pair {
    let (start, rest) = command::read(command);
    let program = start.program.clone();
    let (child, answer) = child::launch(start);
    let waited = gone_if_stopped(
        reactor::wait(Work::Program, child::launched(answer)),
        &child,
    );
    results::answer(waited, |launched| match launched {
        Ok(Launched { guard, pipes }) => {
            pipes.input.begin(rest.input, &child);
            let number = handles::number(Handle::Process);
            let open = Open {
                program,
                child,
                pipes,
            };
            opened(|all| all.insert(number, Arc::new(open)));
            guard.take();
            let held = handles::held(Handle::Process, number);
            results::ok_object(values::fields(0, &[number, held], 0b10))
        }
        Err(problem) => problem.failure(&program),
    })
}

fn opened<T>(change: impl FnOnce(&mut BTreeMap<u64, Arc<Open>>) -> T) -> T {
    change(&mut OPEN.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The message of the panic for the use of a process that was stopped.
const STOPPED: &str = "the process was stopped";

/// The program of a `Process`, or `None` for one that was stopped.
fn open_of(process: u64) -> Option<Arc<Open>> {
    let number = objects::field(process, 0);
    opened(|all| all.get(&number).cloned())
}

/// The output that a `Source` names.
fn source_of(source: u64) -> Source {
    if command::tag(source) == 1 {
        Source::Errors
    } else {
        Source::Output
    }
}

/// `Processes.read(process, from, count)`: at most `count` bytes, and none at the end.
#[must_use]
pub fn read(process: u64, from: u64, count: u64) -> Pair {
    let Some(open) = open_of(process) else {
        return failure::raised(STOPPED);
    };
    let source = source_of(from);
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let waited = reactor::wait(Work::Program, async move {
        let mut output = open.pipes.output_of(source).lock().await;
        output.read(count, &open.child).await
    });
    results::answer(waited, |bytes| results::ok_object(bytes::array(&bytes)))
}

/// `Processes.read_line(process, from)`.
#[must_use]
pub fn read_line(process: u64, from: u64) -> Pair {
    let Some(open) = open_of(process) else {
        return failure::raised(STOPPED);
    };
    let program = open.program.clone();
    let source = source_of(from);
    let waited = reactor::wait(Work::Program, async move {
        let mut output = open.pipes.output_of(source).lock().await;
        output.read_line(&open.child).await
    });
    results::answer(waited, |line| match line.map(String::from_utf8) {
        None => results::ok_object(text::none()),
        Some(Ok(line)) => results::ok_object(text::some_object(text::new(&line))),
        Some(Err(_)) => Problem::NotText.failure(&program),
    })
}

/// `Processes.write(process, bytes)`: writes all bytes.
#[must_use]
pub fn write(process: u64, bytes: u64) -> Pair {
    let Some(open) = open_of(process) else {
        return failure::raised(STOPPED);
    };
    let program = open.program.clone();
    let bytes = bytes::to_vec(bytes);
    let waited = reactor::wait(Work::Program, async move {
        open.pipes.input.write(&bytes, &open.child).await
    });
    results::answer(waited, |written| match written {
        Ok(()) => results::ok_number(0),
        Err(problem) => problem.failure(&program),
    })
}

/// `Processes.end_input(process)`.
#[must_use]
pub fn end_input(process: u64) -> Pair {
    let Some(open) = open_of(process) else {
        return failure::raised(STOPPED);
    };
    open.pipes.input.end();
    results::unit()
}

/// `Processes.wait(process)`.
#[must_use]
pub fn wait(process: u64) -> Pair {
    let Some(open) = open_of(process) else {
        return failure::raised(STOPPED);
    };
    let child = Arc::clone(&open.child);
    let waited = reactor::wait(Work::Program, async move { child.exit().await });
    results::answer(waited, exit_object)
}

/// `Processes.stop(process)`. Stopping a process twice is a panic.
#[must_use]
pub fn stop(process: u64) -> Pair {
    let Some(open) = opened(|all| all.remove(&objects::field(process, 0))) else {
        return failure::raised(STOPPED);
    };
    let child = Arc::clone(&open.child);
    child.end();
    let waited = reactor::wait(Work::Program, async move { child.gone().await });
    results::answer(gone_if_stopped(waited, &open.child), |()| 0)
}

/// Stops the program with a number if it was not, when the last reference to its `Process` went.
/// Does not wait for its end.
pub fn unused(number: u64) {
    if let Some(open) = opened(|all| all.remove(&number)) {
        open.child.end();
    }
}

/// The value of `Exit`.
fn exit_object(exit: Exit) -> u64 {
    let (tag, number) = match exit {
        Exit::Code(code) => (0, code),
        Exit::Signal(signal) => (1, signal),
    };
    values::fields(tag, &[i64::from(number).cast_unsigned()], 0)
}
