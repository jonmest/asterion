//! Running a scheduler: a simulation runs its tasks one after the other on the stack that started
//! it, in a fixed order; the thread that started a scheduler of `main` waits until its first task
//! ended on the threads of Tokio.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::Instant;

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::{caught, failure};

use super::super::cells;
use super::super::scopes::{self, Code, NewTask, Outcome, State, Task};
use super::super::stopping;
use super::super::{After, Clock, Id, Numbered, World, answer, cancel, lines, outside, with};
use super::threads::step;
use super::timers::{Timer, TimerKey, advance};

/// A scheduler of tasks.
pub(crate) struct Scheduler {
    pub(crate) clock: Clock,
    /// When it started, for a real clock.
    pub(super) started: Instant,
    /// The time of a simulation, in milliseconds.
    pub(super) now: i64,
    /// The tasks that are ready, in the order in which they run.
    pub(super) ready: VecDeque<Id>,
    pub(super) timers: BTreeMap<TimerKey, Timer>,
    /// How many timers were set, which orders those that are due at the same moment.
    pub(super) set: u64,
    /// The task that it started with.
    pub(crate) root: Id,
    /// How many tasks `spawn` started, which numbers them (EFF-43).
    pub(crate) spawned: u64,
    /// How many channels were made for it, which numbers them.
    pub(crate) channels: u64,
    /// With the clock of the machine: how many of its tasks run on a thread or are about to.
    pub(crate) active: Arc<AtomicU64>,
    /// With the clock of the machine: tells the thread that started it how it ended.
    done: Option<SyncSender<Finish>>,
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
/// ended. Gives back the result of `root`.
pub(crate) fn run(clock: Clock, root: Box<dyn FnOnce() -> Pair + Send>) -> Pair {
    let (sender, receiver) = mpsc::sync_channel(1);
    let done = (clock == Clock::Real).then_some(sender);
    let scheduler = with(|world| {
        let scheduler = world.next();
        let task = world.next();
        let numbered = match clock {
            Clock::Real => world.numbered,
            Clock::Simulated => Numbered::default(),
        };
        world.schedulers.insert(
            scheduler,
            Scheduler {
                clock,
                started: Instant::now(),
                now: 0,
                ready: VecDeque::new(),
                timers: BTreeMap::new(),
                set: 0,
                root: task,
                spawned: numbered.tasks,
                channels: numbered.channels,
                active: Arc::new(AtomicU64::new(0)),
                done,
            },
        );
        let new = NewTask {
            scope: None,
            number: 0,
            code: Code::Rust(root),
            results: Results::Numbers,
        };
        let mut root = Task::new(world, task, scheduler, new);
        root.held = true;
        root.caught = scopes::caught_now();
        world.tasks.insert(task, root);
        ready(world, task, Place::Back);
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
    match stuck {
        Some(message) => {
            with(|world| world.drop_failure(ended));
            failure::raised(&message)
        }
        None if clock == Clock::Real => stopping::after_scope(ended),
        None => ended,
    }
}

/// Waits until the first task of a scheduler of `main` ended on the threads of Tokio.
fn wait_for_threads(scheduler: Id, receiver: &Receiver<Finish>) {
    match receiver.recv() {
        Ok(Finish::Ended) => {}
        Ok(Finish::Stuck) | Err(_) => failure::panic(&lines::stuck(scheduler)),
    }
}

/// Runs the tasks of a simulation one after the other on this stack, until the first one ended.
/// Gives back the message of a panic when every task waited and nothing could wake one, inside of
/// `catch_panic`: the tasks were stopped, and the panic goes on from `async.simulate`.
fn run_here(scheduler: Id) -> Option<String> {
    let mut stuck = None;
    loop {
        let next = with(|world| {
            let task = world.schedulers.get_mut(&scheduler)?.ready.pop_front()?;
            // A task that was cancelled before it started has ended already.
            Some(world.tasks.get(&task).map(|found| Arc::clone(&found.cell)))
        });
        if let Some(cell) = next {
            if let Some(cell) = cell {
                step(&cell);
            }
            continue;
        }
        if with(|world| root_ended(world, scheduler)) {
            return stuck;
        }
        if advance(scheduler) {
            continue;
        }
        let message = lines::stuck(scheduler);
        if stuck.is_some()
            || !caught::active()
            || !with(|world| cancel::stop_stuck(world, scheduler))
        {
            failure::panic(&message);
        }
        stuck = Some(message);
    }
}

/// Tells the thread that started a scheduler of `main` when its first task ended, or when every
/// task waits and nothing can wake one.
pub(super) fn check_end(world: &mut World, scheduler: Id) {
    let ended = root_ended(world, scheduler);
    let outside = outside::is_waiting(world, scheduler);
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        return;
    };
    let finish = if ended {
        Finish::Ended
    } else if found.active.load(Ordering::Acquire) == 0 && found.timers.is_empty() && !outside {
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
    let root = root.and_then(|root| world.tasks.get(&root));
    root.is_none_or(|root| matches!(root.cell.hot().state, State::Done))
}

/// Takes the scheduler and its first task out of the table, and gives back the result.
fn end(world: &mut World, scheduler: Id) -> Pair {
    let Some(ended) = world.schedulers.remove(&scheduler) else {
        return answer(0);
    };
    if ended.clock == Clock::Real {
        world.numbered = Numbered {
            tasks: ended.spawned,
            channels: ended.channels,
        };
    }
    let root = world.tasks.remove(&ended.root);
    match root.and_then(|root| root.outcome) {
        Some(Outcome::Value(value)) => answer(value),
        Some(Outcome::Failed(failed)) => failed,
        Some(Outcome::Cancelled) | None => answer(0),
    }
}

/// Schedules a task that is new and ready.
pub(crate) fn ready(world: &mut World, task: Id, place: Place) {
    let Some(found) = world.tasks.get(&task) else {
        return;
    };
    let cell = Arc::clone(&found.cell);
    let woken = cell.queue(&mut cell.hot(), place);
    cells::schedule_in(world, woken.into_iter().collect());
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
