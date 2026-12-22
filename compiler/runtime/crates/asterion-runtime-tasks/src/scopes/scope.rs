//! Scopes: opening one, the tasks that it waits for, and its end, when all of them ended.
//!
//! The tasks of a scope are in parts with locks of their own, by their numbers, and a count says
//! how many there are, so that tasks that start and end at the same time in one scope, as the
//! requests of a web server do, seldom wait for each other. The rest of a scope changes only under
//! the table, and under a lock of its own.

use std::collections::BTreeSet;
use std::mem;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_abi::PANICKED;
use asterion_runtime_fibers::fibers::{Caught, Results};
use asterion_runtime_fibers::frames::Frame;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells::{Cell, NewTask, Origin, Thread};
use super::super::scheduler::{self, Place, Timer, TimerKey};
use super::super::waking::wake_cell;
use super::super::{Id, Native, Running, World, answer, cancelled, channels, native, option};
use super::super::{hand_fiber_to, hand_over, publishers, registry, suspend, with};
use super::task::{self, Cancel, Closure, Code, Reason, State, caught_now};

/// How many parts the tasks of a scope are in.
const PARTS: u64 = 8;

/// A scope, or the time of `async.timeout`.
pub(crate) struct Scope {
    pub(crate) id: Id,
    /// Its scheduler, which its tasks have.
    pub(crate) origin: Origin,
    /// The task that waits for it.
    pub(crate) parent: Id,
    pub(crate) handlers: u64,
    pub(crate) body: Id,
    pub(super) results: Results,
    /// Whether it was opened inside of `catch_panic`, which its tasks then run inside of.
    pub(crate) caught: Caught,
    /// The numbers of its tasks that have not ended, in parts.
    tasks: [Mutex<BTreeSet<Id>>; 8],
    /// How many tasks it has that have not ended.
    left: AtomicU64,
    /// Whether its tasks are cancelled: then no task starts in it any more.
    cancelling: AtomicBool,
    /// For a body on the fiber of the task that opened the scope: that task, which gets the fiber
    /// back when the body ended.
    on_fiber_of: Option<Arc<Cell>>,
    /// The call that opened it, which waits until its tasks ended.
    pub(crate) opener: Frame,
    details: Mutex<Details>,
}

/// What else changes in a scope.
pub(crate) struct Details {
    pub(super) result: Option<u64>,
    pub(crate) timeout: Timeout,
    /// Whether a task of it waited, so that the task that opened it goes on after the others.
    pub(crate) suspended: bool,
    pub(super) failure: Option<Pair>,
    pub(crate) channels: Vec<Id>,
    pub(crate) publishers: Vec<Id>,
}

/// Whether a scope is the time of `async.timeout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Timeout {
    None,
    /// The time of a body on the fiber of the task that opened the scope, due when the clock of
    /// the scheduler shows this. Its timer is set once the body waits: a body that runs cannot be
    /// stopped before its next operation of `Async` anyway, and most bodies end before they wait.
    Waiting(i64),
    Running(Option<TimerKey>),
    Up,
}

impl Scope {
    /// The part of its tasks that the task belongs in, locked.
    fn part(&self, task: Id) -> MutexGuard<'_, BTreeSet<Id>> {
        let index = usize::try_from(task % PARTS).unwrap_or_default();
        match self.tasks.get(index) {
            Some(part) => part.lock().unwrap_or_else(PoisonError::into_inner),
            None => failure::panic("a task has no part of its scope"),
        }
    }

    /// Adds a task, unless its tasks are cancelled. Gives back whether it did. A cancel either
    /// finds the task, or the task finds the cancel: both look under the lock of its part.
    pub(crate) fn join(&self, task: Id) -> bool {
        let mut part = self.part(task);
        if self.cancelling.load(Ordering::SeqCst) {
            return false;
        }
        part.insert(task);
        self.left.fetch_add(1, Ordering::SeqCst);
        true
    }

    /// Takes away a task that ended, and gives back how many are left, if it was one of them. Only
    /// the task that leaves the last one ends the scope.
    pub(crate) fn leave(&self, task: Id) -> Option<u64> {
        let mut part = self.part(task);
        if !part.remove(&task) {
            return None;
        }
        Some(self.left.fetch_sub(1, Ordering::SeqCst).saturating_sub(1))
    }

    /// Its tasks that have not ended, in the order of their numbers.
    pub(crate) fn tasks(&self) -> Vec<Id> {
        let mut tasks = Vec::new();
        for part in &self.tasks {
            tasks.extend(part.lock().unwrap_or_else(PoisonError::into_inner).iter());
        }
        tasks.sort_unstable();
        tasks
    }

    /// Notes that its tasks are cancelled. Gives back whether they were not before.
    pub(crate) fn begin_cancel(&self) -> bool {
        !self.cancelling.swap(true, Ordering::SeqCst)
    }

    pub(crate) fn is_cancelling(&self) -> bool {
        self.cancelling.load(Ordering::SeqCst)
    }

    /// A new scope with the number `id` that `running` opens, whose body is the task `body`.
    fn new(
        ids: (Id, Id),
        running: &Running,
        opening: &Opening,
        timeout: Timeout,
        on_fiber_of: Option<Arc<Cell>>,
    ) -> Arc<Scope> {
        let (id, body) = ids;
        Arc::new(Scope {
            id,
            origin: running.cell.origin(),
            parent: running.task,
            handlers: opening.handlers,
            body,
            results: opening.results,
            caught: caught_now(),
            tasks: [const { Mutex::new(BTreeSet::new()) }; 8],
            left: AtomicU64::new(0),
            cancelling: AtomicBool::new(false),
            on_fiber_of,
            opener: opening.opener,
            details: Mutex::new(Details {
                result: None,
                timeout,
                suspended: false,
                failure: None,
                channels: Vec::new(),
                publishers: Vec::new(),
            }),
        })
    }

    /// Locks what else changes.
    pub(crate) fn details(&self) -> MutexGuard<'_, Details> {
        self.details.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What `async.scope` or `async.timeout` runs.
pub(crate) struct Opening {
    pub(crate) body: u64,
    pub(crate) handlers: u64,
    /// The milliseconds of `async.timeout`.
    pub(crate) limit: Option<i64>,
    pub(crate) results: Results,
    /// The call of the program that opens the scope.
    pub(crate) opener: Frame,
}

/// Opens a scope whose body runs next, while the task that opened it waits.
pub(crate) fn open(world: &mut World, running: &Running, opening: &Opening) {
    let ids = (registry::next(), registry::next());
    let closure = closure(running, opening, ids.0, Fiber::Own);
    let timeout = match opening.limit {
        Some(millis) => {
            let timer = Timer::Timeout(ids.0);
            Timeout::Running(Some(scheduler::set_timer(
                world,
                running.scheduler,
                millis,
                timer,
            )))
        }
        None => Timeout::None,
    };
    let new = NewScope {
        ids,
        code: Code::Closure(closure),
        timeout,
        on_fiber_of: None,
    };
    let (scope, task) = add(running, opening, new);
    {
        let mut parent = running.cell.hot();
        parent.state = State::Waiting(Reason::Scope);
        parent.child = Some(scope.id);
    }
    scheduler::ready(world, &task, Place::Front);
}

/// Opens a scope for a task of `main` and runs its body at once on `fiber`, the fiber of the task,
/// which waits for the scope meanwhile, as it would for a body on a fiber of its own: a new fiber,
/// a turn through the queue, and sharing the closure of the body with another thread cost more
/// than most bodies, such as that of a time limit around a request. Gives back what the task gets.
///
/// While the body runs, the fiber is the body's: its waits are its own, and cancelling it stops
/// it. Once it ended, the fiber is the task's again, which goes on at once if the scope ended with
/// the body, and otherwise waits for the other tasks of the scope. A body that ends with its value
/// and leaves nothing behind ends without the table.
pub(crate) fn open_on_fiber(running: &Running, opening: &Opening, fiber: u64) -> Pair {
    let ids = (registry::next(), registry::next());
    let closure = closure(running, opening, ids.0, Fiber::Parent);
    let timeout = match opening.limit {
        Some(millis) => Timeout::Waiting(
            scheduler::real_now(running.cell.counts.started).saturating_add(millis.max(0)),
        ),
        None => Timeout::None,
    };
    let new = NewScope {
        ids,
        code: Code::Started,
        timeout,
        on_fiber_of: Some(Arc::clone(&running.cell)),
    };
    let (scope, body) = add(running, opening, new);
    {
        let mut hot = body.hot();
        hot.state = State::Running;
        hot.thread = Thread::On;
        hot.fiber = fiber;
    }
    // A cancel finds the body running from here on, and the parent waiting for its scope.
    {
        let mut parent = running.cell.hot();
        parent.state = State::Waiting(Reason::Scope);
        parent.child = Some(scope.id);
        parent.thread = Thread::Off;
    }
    hand_fiber_to(Running {
        scheduler: running.scheduler,
        task: body.id,
        clock: running.clock,
        cell: Arc::clone(&body),
    });
    let ended = closure.call();
    // The body may have waited, and the fiber may run on another thread now.
    hand_fiber_to(running.clone());
    let reply = match end_alone(running, &scope, &body, ended) {
        Ok(reply) => reply,
        Err(ended) => {
            running.cell.hot().thread = Thread::On;
            task::ended(&body, ended);
            let mut hot = running.cell.hot();
            if !matches!(hot.state, State::Ready) {
                drop(hot);
                return suspend(running);
            }
            hot.state = State::Running;
            mem::replace(&mut hot.answer, answer(0))
        }
    };
    match running.cell.answered(reply) {
        Some(message) => failure::raised(message),
        None => reply,
    }
}

/// Ends a scope whose body on the fiber of its parent ended with its value, when the body was its
/// last task and it has no channels, publishers, failure, or timer: then nothing else can reach
/// the scope, and the parent goes on without the table. Gives back what the parent gets, or the
/// result of the body for the way under the table.
fn end_alone(running: &Running, scope: &Scope, body: &Cell, ended: Pair) -> Result<Pair, Pair> {
    if ended.status != 0 {
        return Err(ended);
    }
    {
        let details = scope.details();
        let timer = matches!(details.timeout, Timeout::Running(_) | Timeout::Up);
        let shared = !details.channels.is_empty() || !details.publishers.is_empty();
        if timer || shared || details.failure.is_some() {
            return Err(ended);
        }
    }
    // Only the body itself could start another task in the scope, and it has ended.
    if scope.left.load(Ordering::SeqCst) != 1 {
        return Err(ended);
    }
    scope.leave(body.id);
    {
        let mut hot = body.hot();
        hot.state = State::Done;
        hot.code = Code::Ended;
    }
    registry::remove_task(body.id);
    registry::remove_scope(scope.id);
    objects::release(scope.handlers);
    let (cancel, signal) = {
        let mut hot = running.cell.hot();
        hot.child = None;
        hot.state = State::Running;
        hot.thread = Thread::On;
        (hot.cancel == Cancel::Asked && hot.defers == 0, hot.fiber)
    };
    if cancel {
        if scope.results == Results::Objects {
            objects::release(ended.value);
        }
        return Ok(cancelled(signal));
    }
    if matches!(scope.details().timeout, Timeout::Waiting(_)) {
        return Ok(answer(option(Some(ended.value), scope.results)));
    }
    Ok(answer(ended.value))
}

/// Sets the timers of the time limits that wait for the task to wait: of the task, if it is a body
/// on the fiber of its parent, and so on outward while the parent is one too.
pub(crate) fn set_waiting_timers(task: &Cell) {
    let mut task = task;
    while let Some(scope) = &task.scope
        && scope.body == task.id
        && let Some(parent) = &scope.on_fiber_of
    {
        if matches!(scope.details().timeout, Timeout::Waiting(_)) {
            with(|world| {
                let mut details = scope.details();
                if let Timeout::Waiting(due) = details.timeout {
                    let timer = Timer::Timeout(scope.id);
                    let key = scheduler::set_timer_due(world, scope.origin.scheduler, due, timer);
                    details.timeout = Timeout::Running(Some(key));
                }
            });
        }
        task = parent;
    }
}

/// Whose fiber the body of a scope runs on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fiber {
    /// One of its own, maybe on another thread than the task that opened the scope runs on.
    Own,
    /// That of the task that opened the scope, which does not run until the body ended.
    Parent,
}

/// What the body of the scope `scope` calls, with what it calls it with.
fn closure(running: &Running, opening: &Opening, scope: Id, fiber: Fiber) -> Closure {
    objects::retain(opening.body);
    objects::retain(opening.handlers);
    objects::retain(opening.handlers);
    if fiber == Fiber::Own {
        hand_over(running.clock, opening.body, Results::Objects);
    }
    // The tasks that the body of `async.scope` starts get its handlers, also on other threads.
    if fiber == Fiber::Own || opening.limit.is_none() {
        hand_over(running.clock, opening.handlers, Results::Objects);
    }
    let argument = opening
        .limit
        .is_none()
        .then(|| native(Native::Scope, scope));
    Closure {
        function: opening.body,
        handlers: opening.handlers,
        argument,
    }
}

/// What a new scope and the task of its body start with.
struct NewScope {
    /// The numbers of the scope and of the task of its body.
    ids: (Id, Id),
    code: Code,
    timeout: Timeout,
    on_fiber_of: Option<Arc<Cell>>,
}

/// Makes a scope that `running` opens and the task of its body, and adds both.
fn add(running: &Running, opening: &Opening, new: NewScope) -> (Arc<Scope>, Arc<Cell>) {
    let NewScope {
        ids,
        code,
        timeout,
        on_fiber_of,
    } = new;
    let (_, body) = ids;
    let caught = caught_now();
    let opened = Scope::new(ids, running, opening, timeout, on_fiber_of);
    registry::add_scope(&opened);
    let new = NewTask {
        scope: Some(Arc::clone(&opened)),
        number: running.cell.number,
        code,
        results: opening.results,
        caught,
        held: false,
    };
    let task = Cell::new(body, &opened.origin, new);
    registry::add_task(&task);
    opened.join(body);
    (opened, task)
}

/// All tasks of a scope ended: the task that opened it goes on.
pub(crate) fn finish_scope(world: &mut World, ended: &Scope) {
    registry::remove_scope(ended.id);
    let (channels, publishers, timeout, failure, result, suspended) = {
        let mut details = ended.details();
        (
            mem::take(&mut details.channels),
            mem::take(&mut details.publishers),
            details.timeout,
            details.failure.take(),
            details.result.take(),
            details.suspended,
        )
    };
    for channel in &channels {
        channels::drop_channel(world, *channel);
    }
    for publisher in &publishers {
        publishers::drop_publisher(world, *publisher);
    }
    if let Timeout::Running(Some(key)) = timeout {
        scheduler::remove_timer(world, ended.origin.scheduler, key);
    }
    world.released.push(ended.handlers);
    let Some(parent) = registry::task(ended.parent) else {
        return;
    };
    // A panic goes on also to a task that is cancelled, as it does on JavaScript (MOD-30).
    let panicked = failure.is_some_and(|failed| failed.status == PANICKED);
    let (cancel, signal) = {
        let mut hot = parent.hot();
        hot.child = None;
        let cancel = hot.cancel == Cancel::Asked && hot.defers == 0 && !panicked;
        (cancel, hot.fiber)
    };
    let place = if suspended { Place::Back } else { Place::Front };
    let ending = Ending {
        failure,
        result,
        cancel,
        signal,
        timeout,
    };
    let (reply, results) = reply(world, ended, ending);
    wake_cell(world, &parent, reply, results, place);
}

/// How a scope ended, for the task that opened it.
#[derive(Clone, Copy)]
struct Ending {
    failure: Option<Pair>,
    result: Option<u64>,
    /// Whether the task that opened it was cancelled.
    cancel: bool,
    signal: u64,
    timeout: Timeout,
}

/// What the task that opened a scope gets when it ended, and whether that is an object.
fn reply(world: &mut World, ended: &Scope, ending: Ending) -> (Pair, Results) {
    let reply = match (ending.failure, ending.cancel, ending.timeout) {
        (Some(failed), false, _) => (failed, Results::Numbers),
        (Some(failed), true, _) => {
            world.drop_failure(failed);
            (cancelled(ending.signal), Results::Numbers)
        }
        (None, true, _) => (cancelled(ending.signal), Results::Numbers),
        (None, false, Timeout::Up) => (answer(option(None, ended.results)), Results::Objects),
        (None, false, Timeout::Running(_) | Timeout::Waiting(_)) => {
            let value = option(ending.result, ended.results);
            return (answer(value), Results::Objects);
        }
        (None, false, Timeout::None) => {
            let value = ending.result.unwrap_or(0);
            return (answer(value), ended.results);
        }
    };
    if let Some(value) = ending.result {
        world.release(value, ended.results);
    }
    reply
}
