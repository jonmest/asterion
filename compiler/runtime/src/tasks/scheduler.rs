//! A scheduler: the tasks that are ready, the timers, and the loop that runs them (EFF-24).

use std::collections::{BTreeMap, VecDeque};
use std::mem;
use std::thread;
use std::time::{Duration, Instant};

use super::scopes::{self, Code, Outcome, State, Task};
use super::{Clock, Id, Numbered, RUNNING, Running, World, answer, lines, with};
use crate::failure;
use crate::fibers::{self, Results, Step};
use crate::table::Pair;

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

/// How a task starts running.
enum Start {
    Fiber(u64),
    New(Box<dyn FnOnce() -> Pair>),
}

/// Runs `root` as the first task of a new scheduler, and every task that it starts, until `root`
/// ended. Gives back the result of `root`.
pub(super) fn run(clock: Clock, root: Box<dyn FnOnce() -> Pair>) -> Pair {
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
            },
        );
        let code = Code::Rust(root);
        let mut root = Task::new(scheduler, None, 0, code, Results::Numbers);
        root.held = true;
        world.tasks.insert(task, root);
        ready(world, scheduler, task, Place::Back);
        scheduler
    });
    loop {
        let next = with(|world| {
            let scheduler = world.schedulers.get_mut(&scheduler)?;
            scheduler.ready.pop_front()
        });
        if let Some(task) = next {
            step(scheduler, task);
            continue;
        }
        if with(|world| root_ended(world, scheduler)) {
            break;
        }
        if !advance(scheduler) {
            failure::panic(&lines::stuck(scheduler));
        }
    }
    with(|world| end(world, scheduler))
}

fn root_ended(world: &World, scheduler: Id) -> bool {
    let root = world.schedulers.get(&scheduler).map(|found| found.root);
    let root = root.and_then(|root| world.tasks.get(&root));
    root.is_none_or(|root| matches!(root.state, State::Done))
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

/// Puts a task into the line of those that are ready.
pub(super) fn ready(world: &mut World, scheduler: Id, task: Id, place: Place) {
    let Some(scheduler) = world.schedulers.get_mut(&scheduler) else {
        return;
    };
    match place {
        Place::Front => scheduler.ready.push_front(task),
        Place::Back => scheduler.ready.push_back(task),
    }
}

/// Sets a timer that is due after `millis` milliseconds.
pub(super) fn set_timer(world: &mut World, scheduler: Id, millis: i64, timer: Timer) -> TimerKey {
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
fn step(scheduler: Id, task: Id) {
    let Some((start, answer, clock)) = with(|world| start(world, task)) else {
        return;
    };
    let fiber = match start {
        Start::Fiber(fiber) => fiber,
        Start::New(code) => {
            let fiber = fibers::task(code);
            with(|world| {
                if let Some(found) = world.tasks.get_mut(&task) {
                    found.code = Code::Fiber(fiber);
                }
            });
            fiber
        }
    };
    let running = Running {
        scheduler,
        task,
        clock,
    };
    let mut answer = answer;
    loop {
        RUNNING.with_borrow_mut(|tasks| tasks.push(running));
        let stepped = fibers::step(fiber, answer);
        RUNNING.with_borrow_mut(Vec::pop);
        match stepped {
            Step::Ended(ended) => {
                with(|world| scopes::ended(world, task, ended));
                fibers::free(fiber);
                return;
            }
            Step::Waits(target) if target == scheduler => return,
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

/// Marks a task that is ready as running, and gives back how it goes on.
fn start(world: &mut World, task: Id) -> Option<(Start, Pair, Clock)> {
    let found = world.tasks.get_mut(&task)?;
    if !matches!(found.state, State::Ready) {
        return None;
    }
    found.state = State::Running;
    let scheduler = found.scheduler;
    let answer = found.answer;
    found.answer = super::answer(0);
    let start = match mem::replace(&mut found.code, Code::Ended) {
        Code::Fiber(fiber) => {
            found.code = Code::Fiber(fiber);
            Start::Fiber(fiber)
        }
        Code::Rust(code) => Start::New(code),
        Code::Closure(closure) => Start::New(Box::new(move || closure.call())),
        Code::Ended => return None,
    };
    let clock = world.schedulers.get(&scheduler)?.clock;
    Some((start, answer, clock))
}

/// Lets the clock go on to the next timer, and fires the timers that are due then. Gives back
/// whether there was one.
fn advance(scheduler: Id) -> bool {
    let next = with(|world| {
        let found = world.schedulers.get(&scheduler)?;
        Some((found.timers.keys().next().copied()?, found.clock))
    });
    let Some((key, clock)) = next else {
        return false;
    };
    if clock == Clock::Real {
        let wait = with(|world| key.due.saturating_sub(now(world, scheduler)));
        if let Ok(wait) = u64::try_from(wait) {
            thread::sleep(Duration::from_millis(wait));
        }
    }
    with(|world| fire(world, scheduler, key.due));
    true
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
