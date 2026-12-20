//! A scheduler: the tasks that are ready, the timers, and what runs them (EFF-24, EFF-32).
//!
//! A simulation runs its tasks one after the other on the stack that started it, in a fixed order.
//! The scheduler of `main` gives each task that becomes ready to a thread of Tokio, and each timer
//! to the timers of Tokio; the thread that started it waits until its first task ended.

use std::collections::{BTreeMap, VecDeque};
use std::mem;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use asterion_runtime_fibers::fibers::{self, Results, Step};
use asterion_runtime_fibers::stack;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::{caught, failure};
use tokio::runtime::{Builder, Runtime};
use tokio::time;

use super::cells::{self, Cell, Hot, Thread};
use super::scopes::{self, Code, NewTask, Outcome, State, Task};
use super::stopping;
use super::{
    After, Clock, Id, Numbered, Running, World, answer, cancel, enter, leave, lines, outside, with,
};

/// A scheduler of tasks.
pub(super) struct Scheduler {
    pub(super) clock: Clock,
    /// When it started, for a real clock.
    started: Instant,
    /// The time of a simulation, in milliseconds.
    now: i64,
    /// The tasks that are ready, in the order in which they run.
    ready: VecDeque<Id>,
    timers: BTreeMap<TimerKey, Timer>,
    /// How many timers were set, which orders those that are due at the same moment.
    set: u64,
    /// The task that it started with.
    pub(super) root: Id,
    /// How many tasks `spawn` started, which numbers them (EFF-43).
    pub(super) spawned: u64,
    /// How many channels were made for it, which numbers them.
    pub(super) channels: u64,
    /// With the clock of the machine: how many of its tasks run on a thread or are about to.
    pub(super) active: Arc<AtomicU64>,
    /// With the clock of the machine: tells the thread that started it how it ended.
    done: Option<SyncSender<Finish>>,
}

/// How the tasks of `main` ended.
#[derive(Debug, Clone, Copy)]
pub(super) enum Finish {
    /// The first task ended.
    Ended,
    /// Every task waits, and nothing can wake one.
    Stuck,
}

/// When a timer is due, and the order of timers that are due at the same moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TimerKey {
    due: i64,
    set: u64,
}

/// What a timer does when it is due.
#[derive(Debug, Clone, Copy)]
pub(super) enum Timer {
    /// Wakes a task that sleeps.
    Wake(Id),
    /// Ends the time of `async.timeout` for a scope.
    Timeout(Id),
}

/// Where a task that becomes ready goes in the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Front,
    Back,
}

/// Runs `root` as the first task of a new scheduler, and every task that it starts, until `root`
/// ended. Gives back the result of `root`.
pub(super) fn run(clock: Clock, root: Box<dyn FnOnce() -> Pair + Send>) -> Pair {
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

/// The runtime of Tokio, with a thread for each processor core, or as many as
/// `TOKIO_WORKER_THREADS` says.
/// Input and output run on it as well (`system/reactor.rs`).
pub(crate) fn tokio() -> &'static Runtime {
    static TOKIO: OnceLock<Runtime> = OnceLock::new();
    TOKIO.get_or_init(|| {
        Builder::new_multi_thread()
            .enable_time()
            .enable_io()
            .on_thread_start(stack::guard_fibers_of_this_thread)
            .build()
            .unwrap_or_else(|_| failure::panic("the threads for tasks could not start"))
    })
}

/// Hands a task of `main` that is ready to a thread of Tokio.
pub(super) fn spawn(cell: Arc<Cell>) {
    tokio().spawn(async move { run_on_thread(&cell) });
}

/// Does what the table put aside for the time after its lock.
pub(super) fn after(action: After) {
    match action {
        After::Timer {
            scheduler,
            key,
            millis,
        } => {
            tokio().spawn(async move {
                time::sleep(Duration::from_millis(millis)).await;
                with(|world| {
                    let now = now(world, scheduler).max(key.due);
                    fire(world, scheduler, now);
                    check_end(world, scheduler);
                });
            });
        }
        After::Done(sender, finish) => {
            sender.send(finish).ok();
        }
    }
}

/// Runs a task of `main` on the thread of Tokio that this is. A task that was woken while it ran
/// goes back into the queue; when the last task that runs stops, the scheduler may have ended.
fn run_on_thread(cell: &Arc<Cell>) {
    step(cell);
    let again = {
        let mut hot = cell.hot();
        let again = matches!(hot.state, State::Ready);
        hot.thread = if again { Thread::Queued } else { Thread::Off };
        again
    };
    if again {
        spawn(Arc::clone(cell));
        return;
    }
    if cell.active.fetch_sub(1, Ordering::AcqRel) == 1 {
        with(|world| check_end(world, cell.scheduler));
    }
}

/// Tells the thread that started a scheduler of `main` when its first task ended, or when every
/// task waits and nothing can wake one.
fn check_end(world: &mut World, scheduler: Id) {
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
pub(super) fn ready(world: &mut World, task: Id, place: Place) {
    let Some(found) = world.tasks.get(&task) else {
        return;
    };
    let cell = Arc::clone(&found.cell);
    let woken = cell.queue(&mut cell.hot(), place);
    cells::schedule_in(world, woken.into_iter().collect());
}

/// Puts a task of a simulation into the line of those that are ready.
pub(super) fn line_up(world: &mut World, scheduler: Id, task: Id, place: Place) {
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        return;
    };
    match place {
        Place::Front => found.ready.push_front(task),
        Place::Back => found.ready.push_back(task),
    }
}

/// Sets a timer that is due after `millis` milliseconds.
pub(super) fn set_timer(world: &mut World, scheduler: Id, millis: i64, timer: Timer) -> TimerKey {
    let id = scheduler;
    let now = now(world, scheduler);
    let Some(scheduler) = world.schedulers.get_mut(&scheduler) else {
        failure::panic("a timer of a scheduler that has ended")
    };
    let key = TimerKey {
        due: now.saturating_add(millis.max(0)),
        set: scheduler.set,
    };
    scheduler.set += 1;
    scheduler.timers.insert(key, timer);
    if scheduler.clock == Clock::Real {
        let millis = u64::try_from(millis).unwrap_or(0);
        world.after.push(After::Timer {
            scheduler: id,
            key,
            millis,
        });
    }
    key
}

/// Takes a timer away before it is due.
pub(super) fn remove_timer(world: &mut World, scheduler: Id, key: TimerKey) {
    if let Some(scheduler) = world.schedulers.get_mut(&scheduler) {
        scheduler.timers.remove(&key);
    }
}

/// The time of a scheduler, in milliseconds since it started.
fn now(world: &World, scheduler: Id) -> i64 {
    let Some(scheduler) = world.schedulers.get(&scheduler) else {
        return 0;
    };
    match scheduler.clock {
        Clock::Simulated => scheduler.now,
        Clock::Real => i64::try_from(scheduler.started.elapsed().as_millis()).unwrap_or(i64::MAX),
    }
}

/// Runs a task that is ready until it ends or waits. A wait for a scheduler further out puts this
/// one aside as a whole.
fn step(cell: &Arc<Cell>) {
    let Some((fiber, answer)) = start(cell) else {
        return;
    };
    let running = Running {
        scheduler: cell.scheduler,
        task: cell.id,
        clock: cell.clock,
        cell: Arc::clone(cell),
    };
    let mut answer = answer;
    loop {
        enter(running.clone());
        let stepped = fibers::step(fiber, answer);
        leave();
        match stepped {
            Step::Ended(ended) => {
                with(|world| scopes::ended(world, cell.id, ended));
                fibers::free(fiber);
                return;
            }
            Step::Waits(target) if target == cell.scheduler => return,
            Step::Waits(target) => {
                answer = fibers::wait(target).unwrap_or_else(|| {
                    failure::panic(
                        "code inside `async.simulate` waited on a task or handler from outside",
                    )
                });
            }
        }
    }
}

/// Marks a task that is ready as running, and gives back its fiber and its answer. A task that
/// starts takes its code from the table, so that a cancel finds it either ready or running.
fn start(cell: &Cell) -> Option<(u64, Pair)> {
    {
        let mut hot = cell.hot();
        if !matches!(hot.state, State::Ready) {
            return None;
        }
        if hot.fiber != 0 {
            return Some((hot.fiber, running(&mut hot)));
        }
    }
    let (code, caught, answer) = with(|world| {
        let found = world.tasks.get_mut(&cell.id)?;
        let mut hot = found.cell.hot();
        if !matches!(hot.state, State::Ready) {
            return None;
        }
        let code: Box<dyn FnOnce() -> Pair + Send> =
            match mem::replace(&mut found.code, Code::Started) {
                Code::Rust(code) => code,
                Code::Closure(closure) => Box::new(move || closure.call()),
                Code::Started | Code::Ended => return None,
            };
        Some((code, found.caught, running(&mut hot)))
    })?;
    let fiber = fibers::task(code, caught);
    cell.hot().fiber = fiber;
    Some((fiber, answer))
}

/// Marks a task as running on this thread, and takes its answer.
fn running(hot: &mut Hot) -> Pair {
    hot.state = State::Running;
    hot.thread = Thread::On;
    mem::replace(&mut hot.answer, answer(0))
}

/// Lets the clock of a simulation go on to the next timer, and fires the timers that are due then.
/// Gives back whether there was one.
fn advance(scheduler: Id) -> bool {
    with(|world| {
        let found = world.schedulers.get(&scheduler)?;
        let key = found.timers.keys().next().copied()?;
        fire(world, scheduler, key.due);
        Some(())
    })
    .is_some()
}

/// Fires the timers that are due at `due` or before, in the order in which they were set.
fn fire(world: &mut World, scheduler: Id, due: i64) {
    if let Some(found) = world.schedulers.get_mut(&scheduler)
        && found.clock == Clock::Simulated
    {
        found.now = due;
    }
    loop {
        let Some(found) = world.schedulers.get_mut(&scheduler) else {
            return;
        };
        let Some(entry) = found.timers.first_entry() else {
            return;
        };
        if entry.key().due > due {
            return;
        }
        match entry.remove() {
            Timer::Wake(task) => {
                scopes::wake(world, task, answer(0), Results::Numbers, Place::Back);
            }
            Timer::Timeout(scope) => scopes::time_up(world, scope),
        }
    }
}
