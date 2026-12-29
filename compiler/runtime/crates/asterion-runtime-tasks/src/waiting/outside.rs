//! Tasks that wait for work outside of the program: the input and output that the threads of
//! Tokio do (decision 0029). This is the one place where the scheduler meets them.
//!
//! A task of `main` that waits for such work is put aside, as for a timer, until the work gives
//! its result to `Deliver`, which is called on any thread and makes the task ready at once, for
//! any thread of Tokio to go on with. Neither waiting nor `Deliver` takes the table: only the lock
//! of the work and that of the task. While the task waits, its scheduler counts the wait as busy,
//! so that it does not end and does not find every task waiting. If the task is cancelled first,
//! `Abort` stops the work, and its result, if one still comes, is dropped. If the result came first, the task
//! goes on with it and stops at its next operation of `Async`: bytes of a connection come only once.

use std::any::Any;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells::{self, Cell};
use super::super::scopes::{Reason, State};
use super::super::{Id, Target, answer, cancel, current, stopping, suspend, with};

/// The result of work outside of the program.
pub(crate) type Outcome = Box<dyn Any + Send>;

/// Gives the result of the work to the task that waits for it. It can be called on any thread.
pub(crate) type Deliver = Box<dyn FnOnce(Outcome) + Send>;

/// Stops the work, because the task that waits for it was cancelled.
pub(crate) type Abort = Box<dyn FnOnce() + Send>;

/// What kind of work outside of the program a task waits for, for a person who asks what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    /// A file or folder.
    File,
    /// A change of a file or folder.
    Change,
    /// The standard input.
    Input,
    /// Room in the standard output or the standard error.
    Output,
    /// A connection of `std/net/tcp`.
    Connection,
    /// The next request of a web server.
    Request,
    /// The answer to a request that the program sent.
    Answer,
    /// Bytes of a body that is read in parts.
    BodyRead,
    /// Room for bytes of a body that is written in parts.
    BodyWritten,
    /// The database.
    Database,
    /// The other side of a call of gRPC.
    Call,
    /// Kafka.
    Kafka,
    /// The key of a password.
    Password,
    /// The end of a profile.
    Profile,
    /// Another program.
    Program,
}

impl Work {
    /// What a task waits for, after "it waits".
    pub(super) fn text(self) -> &'static str {
        match self {
            Work::File => "for a file",
            Work::Change => "for a change of a file",
            Work::Program => "for another program",
            Work::Input => "for the standard input",
            Work::Output => "for the reader of what it writes",
            Work::Connection => "for a network connection",
            Work::Request => "for a request",
            Work::Answer => "for the answer to a request",
            Work::BodyRead => "for a part of a body",
            Work::BodyWritten => "to send a part of a body",
            Work::Database => "for the database",
            Work::Call => "for the other side of a call of gRPC",
            Work::Kafka => "for Kafka",
            Work::Password => "for the key of a password",
            Work::Profile => "for a profile",
        }
    }
}

/// How waiting for work outside of the program ended.
pub enum Parked {
    /// No task of `main` runs: the caller waits for the work itself.
    Outside,
    /// The work gave its result.
    Done(Outcome),
    /// The task was cancelled: its stop signal (EFF-36).
    Stopped(Pair),
}

/// What the work and the task that waits for it share.
pub(crate) struct Slot(Mutex<Shared>);

struct Shared {
    result: Option<Outcome>,
    /// Stops the work, once `start` gave it and until the result came.
    abort: Option<Abort>,
    /// The task was cancelled, so a result that comes is dropped.
    phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Waits,
    Cancelled,
}

impl Slot {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Puts the task of `main` that runs aside until the `work` that `start` begins gives its result.
/// `start` gets what gives the result, and gives back what stops the work. It runs without the
/// lock of the table, so the result may come before the task is put aside: then it goes on at once,
/// without a turn through its scheduler.
pub fn park(work: Work, start: impl FnOnce(Deliver) -> Abort) -> Parked {
    let Some(running) = current(Target::Real) else {
        return stopping::stop_main_here().map_or(Parked::Outside, Parked::Stopped);
    };
    let slot = Arc::new(Slot(Mutex::new(Shared {
        result: None,
        abort: None,
        phase: Phase::Waits,
    })));
    let busy = &running.cell.counts.busy;
    busy.fetch_add(1, Ordering::AcqRel);
    if let Err(stop) = waits(&running.cell, work, &slot) {
        busy.fetch_sub(1, Ordering::AcqRel);
        return Parked::Stopped(stop);
    }
    let abort = start(deliver(Arc::clone(&running.cell), Arc::clone(&slot)));
    keep_abort(&slot, abort);
    let answer = if went_on(&running.cell) {
        answer(0)
    } else {
        suspend(&running)
    };
    running.cell.hot().outside = None;
    // The task runs, so this does not make the count 0.
    busy.fetch_sub(1, Ordering::AcqRel);
    if answer.status != 0 {
        return Parked::Stopped(answer);
    }
    let result = slot.lock().result.take();
    match result {
        Some(result) => Parked::Done(result),
        // A bug of the runtime library, which a `catch_panic` around it catches as well.
        None => Parked::Stopped(failure::raised(
            "a task went on before the work that it waited for ended",
        )),
    }
}

/// Notes that the task waits for the work, unless it was cancelled: then it gets its stop signal
/// instead. Both under the lock of the task, so that a cancel either finds the work or makes the
/// task stop here.
fn waits(cell: &Cell, work: Work, slot: &Arc<Slot>) -> Result<(), Pair> {
    let mut hot = cell.hot();
    if let Some(stop) = hot.stop() {
        return Err(stop);
    }
    hot.state = State::Waiting(Reason::Outside(work));
    hot.outside = Some(Arc::clone(slot));
    Ok(())
}

/// Takes up the task again if the result of the work came while it started the work. Only the
/// result makes a task that waits for work outside ready without a stop signal, and a task that
/// runs is not scheduled when it is woken, so no thread of Tokio has it.
fn went_on(cell: &Cell) -> bool {
    let mut hot = cell.hot();
    if !matches!(hot.state, State::Ready) || hot.answer.status != 0 {
        return false;
    }
    hot.state = State::Running;
    hot.answer = answer(0);
    true
}

/// What gives the result of the work to the task, from any thread.
fn deliver(cell: Arc<Cell>, slot: Arc<Slot>) -> Deliver {
    Box::new(move |outcome| {
        let phase = {
            let mut shared = slot.lock();
            shared.abort = None;
            if shared.phase == Phase::Waits {
                shared.result = Some(outcome);
            }
            shared.phase
        };
        if phase == Phase::Cancelled {
            return;
        }
        let woken = cell.wake_if(|hot| {
            let for_this = hot
                .outside
                .as_ref()
                .is_some_and(|on| Arc::ptr_eq(on, &slot));
            let waits = matches!(hot.state, State::Waiting(_)) && for_this;
            waits.then_some((answer(0), Results::Numbers))
        });
        cells::schedule(woken.into_iter().collect());
    })
}

/// Keeps what stops the work, unless the result came or the task was cancelled meanwhile: then it
/// is not needed, or the work stops now.
fn keep_abort(slot: &Slot, abort: Abort) {
    let late = {
        let mut shared = slot.lock();
        match (shared.phase, &shared.result) {
            (Phase::Cancelled, _) => Some(abort),
            (Phase::Waits, Some(_)) => None,
            (Phase::Waits, None) => {
                shared.abort = Some(abort);
                None
            }
        }
    };
    if let Some(abort) = late {
        abort();
    }
}

/// Takes a task that is cancelled away from the work that it waits for, and stops the work. Gives back `false` if the
/// result came already: then the task goes on with it.
pub(crate) fn unhook(work: &Slot) -> bool {
    let abort = {
        let mut shared = work.lock();
        if shared.result.is_some() {
            return false;
        }
        shared.phase = Phase::Cancelled;
        shared.abort.take()
    };
    if let Some(abort) = abort {
        abort();
    }
    true
}

/// Cancels a task from anywhere, as when the client of its request went away (EFF-36).
pub fn cancel_task(task: Id) {
    with(|world| cancel::cancel_task(world, task));
}

#[cfg(test)]
mod tests {
    use std::mem;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread;

    use asterion_runtime_fibers::fibers::{Caught, Results};
    use asterion_runtime_fibers::frames::Frame;
    use asterion_runtime_objects::pair::Pair;

    use super::super::super::cells::{self, Cell, NewTask};
    use super::super::super::scheduler::run;
    use super::super::super::scopes::{Cancel, Code, Outcome as Ended, Reason, State};
    use super::super::super::waking::wake_waiter;
    use super::super::super::{Clock, Target, current};
    use super::{Outcome, Parked, Phase, Shared, Slot, Work, deliver, park};

    /// Runs `body` as the first task of a scheduler of `main`, and gives back what it kept.
    fn in_main(body: impl FnOnce() -> Vec<String> + Send + 'static) -> Vec<String> {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let into = Arc::clone(&kept);
        let ended = run(
            Clock::Real,
            Frame::here(),
            Box::new(move || {
                *into.lock().unwrap_or_else(PoisonError::into_inner) = body();
                Pair {
                    value: 0,
                    status: 0,
                }
            }),
        );
        assert_eq!(ended.status, 0);
        kept.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn shown(parked: Parked) -> String {
        match parked {
            Parked::Done(outcome) => outcome.downcast::<u32>().map_or_else(
                |_| "another type".to_owned(),
                |value| format!("done {value}"),
            ),
            Parked::Stopped(_) => "stopped".to_owned(),
            Parked::Outside => "outside".to_owned(),
        }
    }

    fn noop() -> Box<dyn FnOnce() + Send> {
        Box::new(|| {})
    }

    fn outcome(value: u32) -> Outcome {
        Box::new(value)
    }

    // [EFF-36]
    #[test]
    fn a_result_that_comes_while_the_work_starts_or_later_is_given_back() {
        let kept = in_main(|| {
            let at_once = park(Work::File, |deliver| {
                deliver(outcome(7));
                noop()
            });
            let later = park(Work::File, |deliver| {
                thread::spawn(move || deliver(outcome(8)));
                noop()
            });
            vec![shown(at_once), shown(later)]
        });
        assert_eq!(kept, ["done 7", "done 8"]);
    }

    // [EFF-36]
    #[test]
    fn a_task_that_is_cancelled_stops_at_work_that_would_be_done_at_once() {
        let kept = in_main(|| {
            if let Some(running) = current(Target::Real) {
                running.cell.hot().cancel = Cancel::Asked;
            }
            let parked = park(Work::File, |deliver| {
                deliver(outcome(7));
                noop()
            });
            vec![shown(parked)]
        });
        assert_eq!(kept, ["stopped"]);
    }

    // [EFF-36]
    #[test]
    fn a_task_that_is_cancelled_after_its_work_was_done_gets_the_result_and_stops_then() {
        let kept = in_main(|| {
            let Some(running) = current(Target::Real) else {
                return Vec::new();
            };
            let task = running.cell.id;
            let first = park(Work::Connection, |deliver| {
                deliver(outcome(7));
                super::cancel_task(task);
                noop()
            });
            let second = park(Work::Connection, |_| noop());
            vec![shown(first), shown(second)]
        });
        assert_eq!(kept, ["done 7", "stopped"]);
    }

    /// What the running task does if `wake` comes while it waits for `reason`.
    fn after(reason: Reason, wake: impl FnOnce(&Arc<Cell>)) -> String {
        let Some(running) = current(Target::Real) else {
            return "no task".to_owned();
        };
        running.cell.waits(reason);
        wake(&running.cell);
        let state = mem::replace(&mut running.cell.hot().state, State::Running);
        format!("{state:?}")
    }

    // A task is cancelled, and its deferred code waits for something else by the time at which the
    // work or the other task says that it ended.
    // [EFF-36]
    #[test]
    fn what_a_task_no_longer_waits_for_does_not_wake_it() {
        let kept = in_main(|| {
            let work = after(Reason::Turn, |cell| {
                let slot = Arc::new(Slot(Mutex::new(Shared {
                    result: None,
                    abort: None,
                    phase: Phase::Waits,
                })));
                deliver(Arc::clone(cell), slot)(outcome(7));
            });
            let task = |on: u64| {
                after(Reason::Task(on), |cell| {
                    let new = NewTask {
                        scope: None,
                        number: 1,
                        code: Code::Ended,
                        results: Results::Numbers,
                        caught: Caught::No,
                        held: true,
                    };
                    let ended = Cell::new(7, &cell.origin(), new);
                    cells::schedule(
                        wake_waiter(cell.id, &ended, Ended::Value(3))
                            .into_iter()
                            .collect(),
                    );
                })
            };
            vec![work, task(8), task(7)]
        });
        assert_eq!(kept, ["Waiting(Turn)", "Waiting(Task(8))", "Ready"]);
    }
}
