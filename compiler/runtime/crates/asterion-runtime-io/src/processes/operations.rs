//! The operations of `Processes`.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_tasks::Work;
use asterion_runtime_values::{bytes, text, values};
use tokio::time;

use super::child::{self, Answer, Child, Exit, Launched};
use super::command::{self, Command, Destination, Use};
use super::pipes::{Pipes, Which};
use super::problems::Problem;
use crate::handles::{self, Handle};
use crate::reactor::{self, Waited};
use crate::results;

/// The programs of a command, each of which reads what the one before it writes.
struct Line {
    names: Vec<String>,
    children: Vec<Arc<Child>>,
}

/// What went wrong with one of several programs: its position.
struct Failure {
    position: usize,
    problem: Problem,
}

/// A command that was started and not stopped.
struct Open {
    line: Arc<Line>,
    pipes: Pipes,
    /// How many bytes of each output `wait` keeps.
    most: u64,
    limit: Option<Duration>,
    /// Whether it was stopped after `limit`.
    is_late: AtomicBool,
}

/// The commands that were started and not stopped, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Open>>> = Mutex::new(BTreeMap::new());

/// What a program gave.
struct Finished {
    exit: Exit,
    output: Vec<u8>,
    errors: Vec<u8>,
}

impl Line {
    /// Starts every program.
    fn launch(programs: Vec<Command>) -> (Line, Vec<Answer>) {
        let names = programs.iter().map(|one| one.program.clone()).collect();
        let (children, answers) = programs.into_iter().map(child::launch).unzip();
        (Line { names, children }, answers)
    }

    fn end(&self) {
        for child in &self.children {
            child.end();
        }
    }

    /// The program whose output is that of all.
    fn last(&self) -> Option<&Arc<Child>> {
        self.children.last()
    }

    /// Waits until nothing of the programs is left.
    async fn gone(self: Arc<Self>) {
        for child in &self.children {
            child.gone().await;
        }
    }

    async fn exits(&self) -> Vec<Exit> {
        let mut exits = Vec::with_capacity(self.children.len());
        for child in &self.children {
            exits.push(child.exit().await);
        }
        exits
    }

    /// The `Err` for a failure of one of the programs.
    fn failure(&self, failure: &Failure) -> u64 {
        let name = self.names.get(failure.position);
        failure
            .problem
            .failure(name.map(String::as_str).unwrap_or_default())
    }

    /// The same for all of them, which has the name of the last one.
    fn failure_of_all(&self, problem: Problem) -> Failure {
        let position = self.names.len().saturating_sub(1);
        Failure { position, problem }
    }
}

/// The failure of a command whose pipes the system could not make.
fn no_pipe(command: u64, error: &io::Error) -> Pair {
    let program = text::string(objects::field(command, 0));
    let problem = Problem::Other(error.to_string());
    results::answer(Waited::Done(problem), |problem| problem.failure(&program))
}

/// Waits until all programs were started. Those that were are stopped if another one was not, or if
/// this future is dropped.
async fn launched(answers: Vec<Answer>) -> Result<Vec<Launched>, Failure> {
    let mut all = Vec::with_capacity(answers.len());
    for (position, answer) in answers.into_iter().enumerate() {
        let launched = child::launched(answer).await;
        all.push(launched.map_err(|problem| Failure { position, problem })?);
    }
    Ok(all)
}

/// `Processes.run_to_end(command)`.
#[must_use]
pub fn run(command: u64) -> Pair {
    let (programs, rest) = match command::read(command) {
        Ok(read) => read,
        Err(error) => return no_pipe(command, &error),
    };
    let (line, answers) = Line::launch(programs);
    let line = Arc::new(line);
    let waited = reactor::wait_there(Work::Program, finish(answers, Arc::clone(&line), rest));
    results::answer(gone_if_stopped(waited, &line), |finished| match finished {
        Ok(finished) => {
            let all: Vec<u64> = finished.iter().map(finished_object).collect();
            results::ok_object(values::object_array(&all))
        }
        Err(failure) => line.failure(&failure),
    })
}

fn finished_object(finished: &Finished) -> u64 {
    let fields = [
        exit_object(finished.exit),
        bytes::array(&finished.output),
        bytes::array(&finished.errors),
    ];
    values::fields(0, &fields, 0b111)
}

/// If the task was cancelled, waits until nothing of its programs is left, so that the scope of the
/// task does not end before.
fn gone_if_stopped<T>(waited: Waited<T>, line: &Arc<Line>) -> Waited<T> {
    if matches!(waited, Waited::Stopped(_)) {
        reactor::wait(Work::Program, Arc::clone(line).gone());
    }
    waited
}

/// Waits for some programs and what they write. They are stopped if this future is dropped.
async fn finish(
    answers: Vec<Answer>,
    line: Arc<Line>,
    rest: Use,
) -> Result<Vec<Finished>, Failure> {
    let mut guards = Vec::new();
    let mut readers = Vec::new();
    let mut input = Some(rest.input);
    for (launched, child) in launched(answers).await?.into_iter().zip(&line.children) {
        guards.push(launched.guard);
        if let Some(input) = input.take() {
            launched.pipes.input.begin(input, child);
        }
        launched.pipes.input.end();
        let pipes = Arc::new(launched.pipes);
        let read = |which: Which| {
            let (line, child, pipes) = (Arc::clone(&line), Arc::clone(child), Arc::clone(&pipes));
            reactor::tokio().spawn(async move {
                let mut output = pipes.output_of(which).lock().await;
                let all = output.all(rest.most, &child).await;
                if all.is_none() {
                    line.end();
                }
                all
            })
        };
        readers.push((read(Which::Output), read(Which::Errors)));
    }
    let exits = within(rest.within, &line).await;
    let mut finished = Vec::with_capacity(readers.len());
    let mut wrong = None;
    for (position, (output, errors)) in readers.into_iter().enumerate() {
        let output = output.await.ok().flatten();
        let errors = errors.await.ok().flatten();
        let exit = exits.as_ref().ok().and_then(|exits| exits.get(position));
        match (output, errors) {
            (Some(output), Some(errors)) => finished.push(Finished {
                exit: exit.copied().unwrap_or(Exit::Code(-1)),
                output,
                errors,
            }),
            _ => {
                wrong.get_or_insert(Failure {
                    position,
                    problem: Problem::TooMuchOutput(rest.most),
                });
            }
        }
    }
    Arc::clone(&line).gone().await;
    if let Err(limit) = exits {
        return Err(line.failure_of_all(Problem::TimedOut(limit)));
    }
    wrong.map_or(Ok(finished), Err)
}

/// Waits until all programs have ended, or stops them after `limit`, which is then the error.
async fn within(limit: Option<Duration>, line: &Line) -> Result<Vec<Exit>, Duration> {
    let Some(limit) = limit else {
        return Ok(line.exits().await);
    };
    let ended = time::timeout(limit, line.exits()).await;
    ended.map_err(|_| {
        line.end();
        limit
    })
}

/// `Processes.start(command)`.
#[must_use]
pub fn start(command: u64) -> Pair {
    let read = command::read(command).and_then(|(mut programs, rest)| {
        // The errors of several programs come together in one pipe.
        let is_several = programs.len() > 1;
        let errors = is_several.then(io::pipe).transpose()?;
        if let Some((_, writer)) = &errors {
            for program in &mut programs {
                if matches!(program.errors, Destination::Kept) {
                    program.errors = Destination::Program(writer.try_clone()?);
                }
            }
        }
        Ok((programs, rest, errors.map(|(reader, _)| reader)))
    });
    let (programs, rest, errors) = match read {
        Ok(read) => read,
        Err(error) => return no_pipe(command, &error),
    };
    let (line, answers) = Line::launch(programs);
    let line = Arc::new(line);
    let waited = reactor::wait(Work::Program, launched(answers));
    results::answer(gone_if_stopped(waited, &line), |launched| match launched {
        Ok(all) => {
            let mut pipes = Vec::with_capacity(all.len());
            for Launched { guard, pipes: own } in all {
                guard.take();
                pipes.push(own);
            }
            let last = pipes.pop();
            let first = pipes.into_iter().next();
            let pipes = match (first, last, errors) {
                (Some(first), Some(last), Some(errors)) => Pipes::joined(first, last, errors),
                (_, Some(only), _) => only,
                (_, None, _) => return line.failure(&line.failure_of_all(Problem::NotFound)),
            };
            opened(Arc::clone(&line), pipes, rest)
        }
        Err(failure) => line.failure(&failure),
    })
}

/// `Ok` of the `Process` for programs that run.
fn opened(line: Arc<Line>, pipes: Pipes, rest: Use) -> u64 {
    if let Some(first) = line.children.first() {
        pipes.input.begin(rest.input, first);
    }
    let number = handles::number(Handle::Process);
    let open = Arc::new(Open {
        line,
        pipes,
        most: rest.most,
        limit: rest.within,
        is_late: AtomicBool::new(false),
    });
    if let Some(limit) = rest.within {
        let open = Arc::clone(&open);
        drop(reactor::tokio().spawn(async move {
            if time::timeout(limit, open.line.exits()).await.is_err() {
                open.is_late.store(true, Ordering::Release);
                open.line.end();
            }
        }));
    }
    change_open(|all| all.insert(number, open));
    let held = handles::held(Handle::Process, number);
    results::ok_object(values::fields(0, &[number, held], 0b10))
}

impl Open {
    /// What is wrong if a program does not go on: its time is over, or `usual`.
    fn problem(&self, usual: Problem) -> Problem {
        match self.limit {
            Some(limit) if self.is_late.load(Ordering::Acquire) => Problem::TimedOut(limit),
            _ => usual,
        }
    }

    fn is_late(&self) -> bool {
        self.is_late.load(Ordering::Acquire)
    }

    /// Reads what an output has until its end, and keeps it for who reads it later.
    async fn keep(&self, which: Which) -> bool {
        let Some(last) = self.line.last() else {
            return true;
        };
        loop {
            let more = self
                .pipes
                .output_of(which)
                .lock()
                .await
                .keep(self.most, last)
                .await;
            match more {
                Ok(true) => {}
                Ok(false) => return true,
                Err(_) => {
                    self.line.end();
                    return false;
                }
            }
        }
    }
}

fn change_open<T>(change: impl FnOnce(&mut BTreeMap<u64, Arc<Open>>) -> T) -> T {
    change(&mut OPEN.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The message of the panic for the use of a process that was stopped.
const STOPPED: &str = "the process was stopped";

/// The programs of a `Process`, or `None` if it was stopped.
fn open_of(process: u64) -> Option<Arc<Open>> {
    let number = objects::field(process, 0);
    change_open(|all| all.get(&number).cloned())
}

/// `Processes.read_part(process, errors, count)`: at most `count` bytes, and none at the end.
#[must_use]
pub fn read(process: u64, errors: u64, count: u64) -> Pair {
    let Some(open) = open_of(process) else {
        return failure::raised(STOPPED);
    };
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let which = if errors == 0 {
        Which::Output
    } else {
        Which::Errors
    };
    let own = Arc::clone(&open);
    let waited = reactor::wait(Work::Program, async move {
        let Some(last) = own.line.last() else {
            return Vec::new();
        };
        let mut output = own.pipes.output_of(which).lock().await;
        output.read(count, last).await
    });
    results::answer(waited, |bytes| {
        if bytes.is_empty() && open.is_late() {
            let problem = open.problem(Problem::InputEnded);
            return open.line.failure(&open.line.failure_of_all(problem));
        }
        results::ok_object(bytes::array(&bytes))
    })
}

/// `Processes.write_part(process, bytes)`: writes all bytes.
#[must_use]
pub fn write(process: u64, bytes: u64) -> Pair {
    let Some(open) = open_of(process) else {
        return failure::raised(STOPPED);
    };
    let bytes = bytes::to_vec(bytes);
    let own = Arc::clone(&open);
    let waited = reactor::wait(Work::Program, async move {
        match own.line.children.first() {
            Some(first) => own.pipes.input.write(&bytes, first).await,
            None => Ok(()),
        }
    });
    results::answer(waited, |written| match written {
        Ok(()) => results::ok_number(0),
        Err(problem) => open.line.failure(&Failure {
            position: 0,
            problem: open.problem(problem),
        }),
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

/// `Processes.send_signal(process, signal)`.
#[must_use]
pub fn signal(process: u64, signal: u64) -> Pair {
    let Some(open) = open_of(process) else {
        return failure::raised(STOPPED);
    };
    let number = match command::tag(signal) {
        1 => libc::SIGINT,
        2 => libc::SIGHUP,
        3 => libc::SIGUSR1,
        4 => libc::SIGUSR2,
        5 => libc::SIGKILL,
        _ => libc::SIGTERM,
    };
    for child in &open.line.children {
        child.signal(number);
    }
    results::unit()
}

/// `Processes.wait_for_end(process)`.
#[must_use]
pub fn wait(process: u64) -> Pair {
    let Some(open) = open_of(process) else {
        return failure::raised(STOPPED);
    };
    let own = Arc::clone(&open);
    let waited = reactor::wait(Work::Program, async move {
        let keep = |which: Which| {
            let own = Arc::clone(&own);
            reactor::tokio().spawn(async move { own.keep(which).await })
        };
        let (output, errors) = (keep(Which::Output), keep(Which::Errors));
        let exits = own.line.exits().await;
        let is_kept = output.await.unwrap_or(true) && errors.await.unwrap_or(true);
        (is_kept, exits)
    });
    results::answer(waited, |(is_kept, exits)| {
        if open.is_late() || !is_kept {
            let problem = open.problem(Problem::TooMuchOutput(open.most));
            return open.line.failure(&open.line.failure_of_all(problem));
        }
        let exits: Vec<u64> = exits.into_iter().map(exit_object).collect();
        results::ok_object(values::object_array(&exits))
    })
}

/// `Processes.stop(process)`. Stopping a process twice is a panic.
#[must_use]
pub fn stop(process: u64) -> Pair {
    let Some(open) = change_open(|all| all.remove(&objects::field(process, 0))) else {
        return failure::raised(STOPPED);
    };
    let line = Arc::clone(&open.line);
    line.end();
    let waited = reactor::wait(Work::Program, Arc::clone(&line).gone());
    results::answer(gone_if_stopped(waited, &line), |()| 0)
}

/// Stops the program with a number if it was not, when the last reference to its `Process` went.
/// Does not wait for its end.
pub fn unused(number: u64) {
    if let Some(open) = change_open(|all| all.remove(&number)) {
        open.line.end();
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
