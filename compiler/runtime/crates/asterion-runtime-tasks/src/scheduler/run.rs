//! Running a scheduler: a simulation runs its tasks one after the other on the stack that started
//! it, in a fixed order; the thread that started a scheduler of `main` waits until its first task
//! ended on the threads of Tokio.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::mem;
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
    pub(super) ready: VecDeque<Arc<Cell>>,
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
        ready(world, root, Place::Back);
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

thread_local! {
    /// The ready lines of the simulations that run on this thread.
    static READY_HERE: RefCell<Vec<Active>> = const { RefCell::new(Vec::new()) };
}

/// A simulation's ready line while it runs on this thread.
struct Active {
    scheduler: Id,
    ready: VecDeque<Arc<Cell>>,
}

/// Takes a simulation's ready line off this thread when it stops running there.
struct OnThread(Id);

impl Drop for OnThread {
    fn drop(&mut self) {
        READY_HERE.with(|here| {
            let mut here = here.borrow_mut();
            if let Some(at) = here.iter().rposition(|active| active.scheduler == self.0) {
                here.remove(at);
            }
        });
    }
}

/// Puts a ready task of a simulation into its line on this thread. Gives it back if that
/// simulation does not run on this thread.
pub(crate) fn line_up_here(scheduler: Id, cell: Arc<Cell>, place: Place) -> Result<(), Arc<Cell>> {
    READY_HERE.with(|here| {
        let mut here = here.borrow_mut();
        let Some(active) = here
            .iter_mut()
            .rev()
            .find(|active| active.scheduler == scheduler)
        else {
            return Err(cell);
        };
        match place {
            Place::Front => active.ready.push_front(cell),
            Place::Back => active.ready.push_back(cell),
        }
        Ok(())
    })
}

/// Takes the next ready task of the simulation that runs here.
fn take_here(scheduler: Id) -> Option<Arc<Cell>> {
    READY_HERE.with(|here| {
        let mut here = here.borrow_mut();
        let active = here
            .iter_mut()
            .rev()
            .find(|active| active.scheduler == scheduler)?;
        active.ready.pop_front()
    })
}

/// Moves ready tasks that came from another thread into the line on this thread. Gives back
/// whether there was one.
fn refill_here(scheduler: Id) -> bool {
    let taken = with(|world| {
        let found = world.schedulers.get_mut(&scheduler)?;
        (!found.ready.is_empty()).then(|| mem::take(&mut found.ready))
    });
    let Some(taken) = taken else {
        return false;
    };
    READY_HERE.with(|here| {
        let mut here = here.borrow_mut();
        let Some(active) = here
            .iter_mut()
            .rev()
            .find(|active| active.scheduler == scheduler)
        else {
            return false;
        };
        active.ready.extend(taken);
        true
    })
}

/// Runs the tasks of a simulation one after the other on this stack, until the first one ended.
/// Gives back the message of a panic when every task waited and nothing could wake one, inside of
/// `catch_panic`: the tasks were stopped, and the panic goes on from `async.simulated`.
fn run_here(scheduler: Id) -> Option<String> {
    let ready = with(|world| {
        let Some(found) = world.schedulers.get_mut(&scheduler) else {
            return VecDeque::new();
        };
        mem::take(&mut found.ready)
    });
    READY_HERE.with(|here| here.borrow_mut().push(Active { scheduler, ready }));
    let _guard = OnThread(scheduler);
    run_ready(scheduler)
}

/// Runs what is ready for a simulation that has its line on this thread.
fn run_ready(scheduler: Id) -> Option<String> {
    let mut stuck = None;
    loop {
        if let Some(cell) = take_here(scheduler) {
            drop(step(cell));
            continue;
        }
        if refill_here(scheduler) {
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
pub(crate) fn ready(world: &mut World, cell: Arc<Cell>, place: Place) {
    let woken = cell.queue_owned(place);
    cells::schedule_in(world, woken);
}

/// Puts a task of a simulation into the line of those that are ready.
pub(crate) fn line_up(world: &mut World, scheduler: Id, cell: Arc<Cell>, place: Place) {
    let cell = match line_up_here(scheduler, cell, place) {
        Ok(()) => return,
        Err(cell) => cell,
    };
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        return;
    };
    match place {
        Place::Front => found.ready.push_front(cell),
        Place::Back => found.ready.push_back(cell),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;

    use asterion_runtime_fibers::fibers::{Caught, Results};
    use asterion_runtime_fibers::frames::Frame;

    use super::super::super::Clock;
    use super::super::super::cells::{Cell, Counts, NewTask, Origin};
    use super::super::super::scopes::Code;
    use super::{Active, Place, READY_HERE, line_up_here};

    fn task(id: u64, origin: &Origin) -> Arc<Cell> {
        Cell::new(
            id,
            origin,
            NewTask {
                scope: None,
                number: 0,
                code: Code::Ended,
                results: Results::Numbers,
                caught: Caught::No,
                held: false,
            },
        )
    }

    // [EFF-24]
    #[test]
    fn a_simulation_keeps_its_ready_tasks_on_the_thread_that_runs_it() {
        let origin = Origin {
            scheduler: 7,
            clock: Clock::Simulated,
            counts: Arc::new(Counts::new(Frame::here())),
        };
        let [first, second, front] = [1, 2, 3].map(|id| task(id, &origin));
        READY_HERE.with(|here| {
            here.borrow_mut().push(Active {
                scheduler: 7,
                ready: VecDeque::new(),
            });
        });
        assert!(line_up_here(7, first, Place::Back).is_ok());
        assert!(line_up_here(7, second, Place::Back).is_ok());
        assert!(line_up_here(7, front, Place::Front).is_ok());
        let ids: Vec<u64> = READY_HERE.with(|here| {
            let mut here = here.borrow_mut();
            let active = here.last_mut().expect("the line of the simulation");
            active.ready.drain(..).map(|cell| cell.id).collect()
        });
        assert_eq!(ids, [3, 1, 2]);
        let old = task(4, &origin);
        match line_up_here(8, old, Place::Back) {
            Ok(()) => panic!("a simulation that does not run here took a task"),
            Err(cell) => assert_eq!(cell.id, 4),
        }
    }
}
