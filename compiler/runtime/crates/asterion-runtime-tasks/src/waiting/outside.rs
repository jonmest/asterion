//! Tasks that wait for work outside of the program: the input and output that the threads of
//! Tokio do (decision 0029). This is the one place where the scheduler meets them.
//!
//! A task of `main` that waits for such work is put aside, as for a timer, until the work gives
//! its result to `Deliver`, which is called on any thread and makes the task ready at once, for
//! any thread of Tokio to go on with. Neither waiting nor `Deliver` takes the table: only the lock
//! of the work and that of the task. While the task waits, its scheduler counts the wait as busy,
//! so that it does not end and does not find every task waiting. If the task is cancelled first,
//! `Abort` stops the work. If the result came first, the task goes on with it and stops at its next
//! operation of `Async`: bytes of a connection come only once.

use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells::Cell;
use super::super::scopes::{Reason, State};
use super::super::{Id, Target, answer, cancel, current, look_for, stopping, suspend, with};
use super::deliver::{Deliver, Outside, Slot};

/// The result of work outside of the program, of any type.
pub(crate) type Outcome = Box<dyn Any + Send>;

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
    /// Something that a server or Kafka has to say.
    Log,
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
            Work::Log => "for something to write into the log",
            Work::Password => "for the key of a password",
            Work::Profile => "for a profile",
        }
    }
}

/// Whose code asks for work outside of the program.
pub enum Asker {
    /// A task of `main`, which [`park`] puts aside.
    Task,
    /// No task of `main`: the caller waits for the work itself.
    Main,
    /// Either of them was asked to stop, and does so before anything else: its stop signal (EFF-36).
    Stopped(Pair),
}

/// Finds out whose code asks. This makes nothing and takes no lock, so it comes before all work that may be done at
/// once.
#[must_use]
pub fn asker() -> Asker {
    match look_for(Target::Real, |running| running.cell.stop_if_cancelled()) {
        Some(stop) => stop.map_or(Asker::Task, Asker::Stopped),
        None => stopping::stop_main_here().map_or(Asker::Main, Asker::Stopped),
    }
}

/// How waiting for work outside of the program ended.
pub enum Parked<T = Outcome> {
    /// No task of `main` runs: the caller waits for the work itself.
    Outside,
    /// The work gave its result.
    Done(T),
    /// The task was cancelled: its stop signal (EFF-36).
    Stopped(Pair),
}

/// Puts the task of `main` that runs aside until the `work` that `start` begins gives its result.
/// `start` gets what gives the result, and gives back what stops the work. It runs without the
/// lock of the table, so the result may come before the task is put aside: then it goes on at once,
/// without a turn through its scheduler.
pub fn park<T: Send + 'static>(work: Work, start: impl FnOnce(Deliver<T>) -> Abort) -> Parked<T> {
    let Some(running) = current(Target::Real) else {
        return stopping::stop_main_here().map_or(Parked::Outside, Parked::Stopped);
    };
    let slot = Slot::new();
    let busy = &running.cell.counts.busy;
    busy.fetch_add(1, Ordering::AcqRel);
    if let Err(stop) = waits(&running.cell, work, Arc::<Slot<T>>::clone(&slot)) {
        busy.fetch_sub(1, Ordering::AcqRel);
        return Parked::Stopped(stop);
    }
    let abort = start(Deliver::new(&running.cell, &slot));
    slot.keep_abort(abort);
    let answer = if went_on(&running.cell) {
        answer(0)
    } else {
        suspend(&running)
    };
    // The task runs, so this does not make the count 0.
    busy.fetch_sub(1, Ordering::AcqRel);
    if answer.status != 0 {
        return Parked::Stopped(answer);
    }
    match slot.take_result() {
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
fn waits(cell: &Cell, work: Work, slot: Arc<dyn Outside>) -> Result<(), Pair> {
    let mut hot = cell.hot();
    if let Some(stop) = hot.stop() {
        return Err(stop);
    }
    hot.state = State::Waiting(Reason::Outside(work));
    hot.outside = Some(slot);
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
    hot.outside = None;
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
    use std::task::Poll;
    use std::thread;

    use asterion_runtime_fibers::fibers::{Caught, Results};
    use asterion_runtime_fibers::frames::Frame;
    use asterion_runtime_objects::pair::Pair;

    use super::super::super::cells::{self, Cell, NewTask};
    use super::super::super::scheduler::run;
    use super::super::super::scopes::{Cancel, Code, Outcome as Ended, Reason, State};
    use super::super::super::waking::wake_waiter;
    use super::super::super::{Clock, Target, current};
    use super::super::deliver::{Deliver, Slot};
    use super::{Asker, Outcome, Parked, Work, asker, park};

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
                deliver.give(outcome(7));
                noop()
            });
            let later = park(Work::File, |deliver| {
                thread::spawn(move || deliver.give(outcome(8)));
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
                deliver.give(outcome(7));
                noop()
            });
            vec![shown(parked)]
        });
        assert_eq!(kept, ["stopped"]);
    }

    // [EFF-36]
    #[test]
    fn a_task_that_was_cancelled_learns_so_before_it_asks_for_anything() {
        let kept = in_main(|| {
            let Some(running) = current(Target::Real) else {
                return Vec::new();
            };
            let asked = || match asker() {
                Asker::Task => "goes on".to_owned(),
                Asker::Main => "main".to_owned(),
                Asker::Stopped(_) => "stops".to_owned(),
            };
            let before = asked();
            super::cancel_task(running.cell.id);
            // It gets its signal once: what its deferred code asks for is done.
            vec![before, asked(), asked()]
        });
        assert_eq!(kept, ["goes on", "stops", "goes on"]);
        assert!(matches!(asker(), Asker::Main));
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
                deliver.give(outcome(7));
                super::cancel_task(task);
                noop()
            });
            let second = park(Work::Connection, |_| noop());
            vec![shown(first), shown(second)]
        });
        assert_eq!(kept, ["done 7", "stopped"]);
    }

    // [EFF-36]
    #[test]
    fn a_task_that_is_cancelled_in_a_step_of_its_work_gets_what_the_step_takes() {
        let kept = in_main(|| {
            let Some(running) = current(Target::Real) else {
                return Vec::new();
            };
            let task = running.cell.id;
            let first = park(Work::Connection, |deliver| {
                let ended = deliver.step(|| {
                    super::cancel_task(task);
                    Poll::Ready(outcome(7))
                });
                assert!(ended.is_ready());
                noop()
            });
            let second = park(Work::Connection, |_| noop());
            vec![shown(first), shown(second)]
        });
        assert_eq!(kept, ["done 7", "stopped"]);
    }

    // [EFF-36]
    #[test]
    fn a_task_that_is_cancelled_in_a_step_without_a_result_stops_after_it() {
        let kept = in_main(|| {
            let Some(running) = current(Target::Real) else {
                return Vec::new();
            };
            let task = running.cell.id;
            let parked = park(Work::Connection, |deliver| {
                let ended = deliver.step(|| {
                    super::cancel_task(task);
                    Poll::Pending
                });
                assert!(ended.is_ready());
                let mut runs_again = false;
                let ended = deliver.step(|| {
                    runs_again = true;
                    Poll::Ready(outcome(6))
                });
                assert!(ended.is_ready() && !runs_again);
                deliver.give(outcome(7));
                noop()
            });
            vec![shown(parked)]
        });
        assert_eq!(kept, ["stopped"]);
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
                Deliver::new(cell, &Slot::new()).give(outcome(7));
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
                        wake_waiter(cell, &ended, Ended::Value(3))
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
