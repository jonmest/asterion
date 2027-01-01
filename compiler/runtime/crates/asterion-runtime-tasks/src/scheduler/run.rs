//! Running a scheduler: a simulation runs its tasks one after the other on the stack that started
//! it, in a fixed order; the thread that started a scheduler of `main` waits until its first task
//! ended on the threads of Tokio.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, SyncSender};

use asterion_abi::PANICKED;
use asterion_runtime_fibers::fibers::{Caught, Results};
use asterion_runtime_fibers::frames::Frame;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::reuse;
use asterion_runtime_panics::{caught, failure};
use tokio::sync::watch;

use super::super::cells::{self, Cell, Counts, NewTask, Origin};
use super::super::lines::With;
use super::super::scopes::{Code, Outcome, State};
use super::super::stopping;
use super::super::{After, Clock, Id, Numbered, World, answer, cancel, lines, registry, with};
use super::threads::step;
use super::timers::{Timer, TimerKey, advance};

/// A scheduler of tasks.
pub(crate) struct Scheduler {
    pub(crate) clock: Clock,
    /// The time of a simulation, in microseconds.
    pub(super) now: i64,
    /// The tasks that are ready, in the order in which they run.
    pub(super) ready: VecDeque<Id>,
    pub(super) timers: BTreeMap<TimerKey, Timer>,
    /// With the clock of the machine: the timers that a timer of Tokio waits for each, from the one
    /// that is due last to the one that is due first. Each was the first of all when it was set, and
    /// may have been taken away since.
    pub(super) armed: Vec<TimerKey>,
    /// Ends the timers of Tokio when the scheduler goes. There is none before the first of them.
    pub(super) waiting: Option<watch::Sender<()>>,
    /// How many timers were set, which orders those that are due at the same moment.
    pub(super) set: u64,
    /// The task that it started with.
    pub(crate) root: Id,
    /// How many channels were made for it, which numbers them.
    pub(crate) channels: u64,
    /// What its tasks count together: how many `spawn` started, and with the clock of the
    /// machine, how many are busy.
    pub(crate) counts: Arc<Counts>,
    /// With the clock of the machine: tells the thread that started it how it ended.
    done: Option<SyncSender<Finish>>,
}

impl Scheduler {
    /// A scheduler that starts now with the task `root`, and numbers its channels from `channels`.
    pub(super) fn new(
        clock: Clock,
        root: Id,
        channels: u64,
        counts: Arc<Counts>,
        done: Option<SyncSender<Finish>>,
    ) -> Scheduler {
        Scheduler {
            clock,
            now: 0,
            ready: VecDeque::new(),
            timers: BTreeMap::new(),
            armed: Vec::new(),
            waiting: None,
            set: 0,
            root,
            channels,
            counts,
            done,
        }
    }
}

/// How the tasks of `main` ended.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Finish {
    /// The first task ended.
    Ended,
    /// Every task waits, and nothing can wake one.
    Stuck,
}

/// Where a task that becomes ready goes in the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Front,
    Back,
}

/// Runs `root` as the first task of a new scheduler, and every task that it starts, until `root`
/// ended. Gives back the result of `root`. `opener` is the call of the program that does this.
pub(crate) fn run(clock: Clock, opener: Frame, root: Box<dyn FnOnce() -> Pair + Send>) -> Pair {
    let (sender, receiver) = mpsc::sync_channel(1);
    let done = (clock == Clock::Real).then_some(sender);
    let scheduler = with(|world| {
        let scheduler = registry::next();
        let task = registry::next();
        let numbered = match clock {
            Clock::Real => world.numbered,
            Clock::Simulated => Numbered::default(),
        };
        let counts = Arc::new(Counts::new(opener));
        counts.spawned.store(numbered.tasks, Ordering::Relaxed);
        let origin = Origin {
            scheduler,
            clock,
            counts: Arc::clone(&counts),
        };
        let new = Scheduler::new(clock, task, numbered.channels, counts, done);
        world.schedulers.insert(scheduler, new);
        let new = NewTask {
            scope: None,
            number: 0,
            code: Code::Rust(root),
            results: Results::Numbers,
            caught: caught::now(),
            held: true,
        };
        let root = Cell::new(task, &origin, new);
        registry::add_task(&root);
        ready(world, &root, Place::Back);
        // A request to stop that came before this scheduler was in the table did not find it.
        if clock == Clock::Real && stopping::must_stop() {
            cancel::cancel_task(world, task);
        }
        scheduler
    });
    let stuck = match clock {
        Clock::Real => {
            wait_for_threads(scheduler, &receiver);
            None
        }
        Clock::Simulated => run_here(scheduler),
    };
    let ended = with(|world| end(world, scheduler));
    if ended.status == PANICKED && caught::now() == Caught::No {
        failure::go_on();
    }
    match stuck {
        Some(message) => {
            with(|world| world.drop_failure(ended));
            failure::raised(&message)
        }
        None => ended,
    }
}

/// Waits until the first task of a scheduler of `main` ended on the threads of Tokio.
fn wait_for_threads(scheduler: Id, receiver: &Receiver<Finish>) {
    reuse::rests();
    let finish = receiver.recv();
    reuse::goes_on();
    match finish {
        Ok(Finish::Ended) => {}
        Ok(Finish::Stuck) | Err(_) => failure::panic_of_all(&lines::stuck(scheduler, With::Calls)),
    }
}

/// Runs the tasks of a simulation one after the other on this stack, until the first one ended.
/// Gives back the message of a panic when every task waited and nothing could wake one, inside of
/// `catch_panic`: the tasks were stopped, and the panic goes on from `async.simulated`.
fn run_here(scheduler: Id) -> Option<String> {
    let mut stuck = None;
    loop {
        let next = with(|world| {
            let task = world.schedulers.get_mut(&scheduler)?.ready.pop_front()?;
            // A task that was cancelled before it started has ended already.
            Some(registry::task(task))
        });
        if let Some(cell) = next {
            if let Some(cell) = cell {
                drop(step(cell));
            }
            continue;
        }
        if with(|world| root_ended(world, scheduler)) {
            return stuck;
        }
        if advance(scheduler) {
            continue;
        }
        if stuck.is_some() || caught::now() == Caught::No {
            failure::panic_of_all(&lines::stuck(scheduler, With::Calls));
        }
        let message = lines::stuck(scheduler, With::Nothing);
        if !with(|world| cancel::stop_stuck(world, scheduler)) {
            failure::panic(&message);
        }
        stuck = Some(message);
    }
}

/// Tells the thread that started a scheduler of `main` when its first task ended, or when every
/// task waits and nothing can wake one.
///
/// No task is busy and no timer is set only when nothing can wake a task: the timers change only
/// under the table, and a task counts as busy from the moment it is woken until it waits, as does
/// its wait for work outside of the program until it goes on.
pub(crate) fn check_end(world: &mut World, scheduler: Id) {
    let ended = root_ended(world, scheduler);
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        return;
    };
    let finish = if ended {
        Finish::Ended
    } else if found.counts.busy.load(Ordering::Acquire) == 0 && found.timers.is_empty() {
        Finish::Stuck
    } else {
        return;
    };
    if let Some(sender) = found.done.take() {
        world.after.push(After::Done(sender, finish));
    }
}

fn root_ended(world: &World, scheduler: Id) -> bool {
    let root = world.schedulers.get(&scheduler).map(|found| found.root);
    let root = root.and_then(registry::task);
    root.is_none_or(|root| matches!(root.hot().state, State::Done))
}

/// Takes the scheduler and its first task out of the table, and gives back the result.
fn end(world: &mut World, scheduler: Id) -> Pair {
    let Some(ended) = world.schedulers.remove(&scheduler) else {
        return answer(0);
    };
    if ended.clock == Clock::Real {
        world.numbered = Numbered {
            tasks: ended.counts.spawned.load(Ordering::Relaxed),
            channels: ended.channels,
        };
    }
    let root = registry::task(ended.root);
    registry::remove_task(ended.root);
    match root.and_then(|root| root.hot().outcome.take()) {
        Some(Outcome::Value(value)) => answer(value),
        Some(Outcome::Failed(failed)) => failed,
        Some(Outcome::Cancelled) if ended.clock == Clock::Real => stopping::stop_main(),
        Some(Outcome::Cancelled) | None => answer(0),
    }
}

/// Schedules a task that is new and ready.
pub(crate) fn ready(world: &mut World, cell: &Arc<Cell>, place: Place) {
    let woken = cell.queue(&mut cell.hot(), place);
    cells::schedule_in(world, woken);
}

/// Puts a task of a simulation into the line of those that are ready.
pub(crate) fn line_up(world: &mut World, scheduler: Id, task: Id, place: Place) {
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        return;
    };
    match place {
        Place::Front => found.ready.push_front(task),
        Place::Back => found.ready.push_back(task),
    }
}
