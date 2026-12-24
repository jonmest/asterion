//! The functions of `std/async` that compiled code calls.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::time::Duration;

use asterion_abi::{COUNT, Kind, MASK, SHAPE, SYSTEM_ASYNC, Shape};
use asterion_runtime_fibers::calls;
use asterion_runtime_fibers::fibers::{self, Caught, Results};
use asterion_runtime_fibers::frames::Frame;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_panics::{caught, failure};
use asterion_runtime_values::{text, values};

use super::channels::{self, Channel, Done, STUCK, Then};
use super::locking::{self, Guarded};
use super::locks::{self, Without};
use super::publishers;
use super::scheduler::{self, Timer};
use super::scopes::{self, Opening, Reason};
use super::{
    Clock, Native, Running, Target, answer, channel_from, channel_object, closure_target, current,
    current_of, id_of, innermost, is_innermost_task, native, option, registry, results,
    stop_results, stopping, suspend, system_target, target_of, with,
};

const OUTSIDE: &str = "code inside `async.simulate` waited on a task or handler from outside";

/// `Async.sleep(duration)` of a handler of the runtime library (EFF-41). `closure` is
/// the closure of the clause, which says whose scheduler it is.
#[must_use]
pub extern "C" fn ast_async_sleep(closure: u64, micros: u64) -> Pair {
    let micros = micros.cast_signed();
    let target = closure_target(closure);
    let Some(running) = current(target) else {
        if target == Target::Real {
            return stopping::sleep(Duration::from_micros(u64::try_from(micros).unwrap_or(0)));
        }
        return failure::raised(OUTSIDE);
    };
    let stopped = with(|world| {
        if let Some(stop) = running.cell.stop_if_cancelled() {
            return Some(stop);
        }
        let timer = Timer::Wake(running.task);
        let key = scheduler::set_timer(world, running.scheduler, micros, timer);
        scopes::waits_cell(&running.cell, Reason::Timer(key));
        None
    });
    stopped.unwrap_or_else(|| suspend(&running))
}

/// `async.scope(body)` with the handlers of the call and the key of `Async`. `objects`
/// is 1 if the result is an object (EFF-21).
#[must_use]
pub extern "C" fn ast_async_scope(body: u64, handlers: u64, key: u64, objects: u64) -> Pair {
    let opening = Opening {
        body,
        handlers,
        limit: None,
        results: results(objects),
        opener: Frame::here(),
    };
    open(target_of(handlers, key), opening)
}

/// `async.timeout(limit, body)`, which gives back an `Option` (EFF-46).
#[must_use]
pub extern "C" fn ast_async_timeout(
    micros: u64,
    body: u64,
    handlers: u64,
    key: u64,
    objects: u64,
) -> Pair {
    let opening = Opening {
        body,
        handlers,
        limit: Some(micros.cast_signed()),
        results: results(objects),
        opener: Frame::here(),
    };
    open(target_of(handlers, key), opening)
}

/// Opens a scope and waits until it ends. Outside of the tasks of `main`, its body is the first
/// task of a new scheduler.
fn open(target: Target, opening: Opening) -> Pair {
    let Some(running) = current(target) else {
        if target == Target::Real {
            if let Some(stop) = stopping::stop_main_here() {
                return stop;
            }
            let opener = opening.opener;
            return scheduler::run(Clock::Real, opener, Box::new(move || open(target, opening)));
        }
        return failure::raised(OUTSIDE);
    };
    if let Some(stop) = running.cell.stop_if_cancelled() {
        return stop;
    }
    if let Some(fiber) = fiber_for_body(&running) {
        return scopes::open_on_fiber(&running, &opening, fiber);
    }
    with(|world| scopes::open(world, &running, &opening));
    suspend(&running)
}

/// The fiber of `running`, if the body of a scope that it opens can run on it. Only tasks of
/// `main` do so, because a simulation runs its tasks in a fixed order (EFF-24). The task has to be
/// the innermost one on this thread, and its code has to run inside no `handle` whose clauses go
/// on after `resume`, which a body on a fiber of its own cannot reach either. Inside
/// `catch_panic`, a panic leaves the fiber of the task, so the body keeps a fiber of its own there.
fn fiber_for_body(running: &Running) -> Option<u64> {
    if running.clock != Clock::Real || !is_innermost_task(running.task) {
        return None;
    }
    let fiber = running.cell.hot().fiber;
    (fibers::is_innermost(fiber) && caught::now() != Caught::Test).then_some(fiber)
}

/// `scope.spawn(task)`, which gives back a task. `objects` is 1 if its result is
/// an object.
#[must_use]
pub extern "C" fn ast_async_spawn(scope: u64, task: u64, objects: u64) -> Pair {
    let scope = id_of(scope, Native::Scope);
    let Some(found) = registry::scope(scope) else {
        return failure::raised(channels::SCOPE_ENDED);
    };
    if let Some(running) = current_of(found.origin.scheduler)
        && let Some(stop) = running.cell.stop_if_cancelled()
    {
        return stop;
    }
    answer(scopes::spawn(&found, task, results(objects)))
}

/// `task.wait()`.
pub extern "C" fn ast_async_wait(task: u64) -> Pair {
    let target = id_of(task, Native::Task);
    let scheduler = registry::task(target).map(|found| found.scheduler);
    let Some(running) = scheduler.and_then(current_of) else {
        return failure::raised(OUTSIDE);
    };
    let now = if running.cell.clock == Clock::Real {
        scopes::wait_for_alone(&running, target)
    } else {
        with(|world| scopes::wait_for(world, &running, target))
    };
    match now {
        Some(now) => now,
        None => suspend(&running),
    }
}

/// `task.cancel()` (EFF-36).
pub extern "C" fn ast_async_cancel(task: u64) {
    let task = id_of(task, Native::Task);
    with(|world| scopes::stop_task(world, task));
}

/// `Async.check()` with the handlers of the call and the key of `Async` (EFF-36).
#[must_use]
pub extern "C" fn ast_async_check(handlers: u64, key: u64) -> Pair {
    let Some(running) = current(target_of(handlers, key)) else {
        return stopping::stop_main_here().unwrap_or(answer(0));
    };
    if let Some(stop) = running.cell.stop_if_cancelled() {
        return stop;
    }
    with(|world| scopes::take_turns(world, running.task));
    suspend(&running)
}

/// `async.simulate(body)` (EFF-24). `system` is the handler of `Async` of the system,
/// whose clause it uses with a scheduler of its own.
#[must_use]
pub extern "C" fn ast_async_simulate(body: u64, handlers: u64, key: u64, system: u64) -> Pair {
    let code = objects::field(objects::field(system, 0), 0);
    scheduler::run(
        Clock::Simulated,
        Frame::here(),
        Box::new(move || {
            let scheduler = innermost(&|_| true).map(|found| found.scheduler);
            let simulated = simulated_handlers(code, scheduler.unwrap_or(0), key, handlers);
            let ended = calls::call(body, simulated, &[]);
            objects::release(simulated);
            ended
        }),
    )
}

/// The handlers of the body of `async.simulate`: those of the call, and a handler of `Async`
/// whose `sleep` has the number of the scheduler.
fn simulated_handlers(code: u64, scheduler: u64, key: u64, handlers: u64) -> u64 {
    let sleep = objects::allocate(40);
    memory::write(sleep, COUNT, 1);
    let shape = Shape {
        kind: Kind::Closure,
        tag: 0,
        fields: 2,
    };
    memory::write(sleep, SHAPE, shape.word());
    memory::write(sleep, MASK, 0);
    memory::write(sleep, objects::field_offset(0), code);
    memory::write(sleep, objects::field_offset(1), scheduler);
    let handler = values::fields(SYSTEM_ASYNC, &[sleep], 1);
    objects::retain(key);
    objects::retain(handlers);
    let parent = text::new("*");
    values::fields(0, &[key, handler, parent, handlers], 0b1111)
}

/// A number by chance from 0 to a million, and a million where `Async` is not the one of `main`, so
/// that two runs of a test do the same (EFF-24).
#[must_use]
pub extern "C" fn ast_async_chance(handlers: u64, key: u64) -> u64 {
    const PARTS: u64 = 1_000_000;
    if system_target(handlers, key) == Some(Target::Real) {
        RandomState::new().build_hasher().finish() % (PARTS + 1)
    } else {
        PARTS
    }
}

/// `Lock.new(at_once)` (EFF-47).
#[must_use]
pub extern "C" fn ast_async_lock(places: u64) -> u64 {
    let lock = registry::next();
    let made = locks::Lock::new(usize::try_from(places).unwrap_or(usize::MAX));
    with(|world| world.locks.insert(lock, made));
    native(Native::Lock, lock)
}

/// `lock.run(body)` with the handlers of the call and the key of `Async`.
#[must_use]
pub extern "C" fn ast_async_locked(lock: u64, body: u64, handlers: u64, key: u64) -> Pair {
    let guarded = Guarded {
        body,
        handlers,
        key,
    };
    match locking::locked(lock, guarded, Without::Waits) {
        Some(ended) => ended,
        None => answer(0),
    }
}

/// `lock.run_now(body)`, which gives back an `Option`. `objects` is 1 if the result is an object.
#[must_use]
pub extern "C" fn ast_async_locked_now(
    lock: u64,
    body: u64,
    handlers: u64,
    key: u64,
    objects: u64,
) -> Pair {
    let guarded = Guarded {
        body,
        handlers,
        key,
    };
    match locking::locked(lock, guarded, Without::GoesOn) {
        Some(ended) if ended.status != 0 => ended,
        ended => answer(option(ended.map(|ended| ended.value), results(objects))),
    }
}

/// `scope.channel(capacity)` (EFF-23).
#[must_use]
pub extern "C" fn ast_async_channel(scope: u64, capacity: u64) -> Pair {
    if capacity < 1 {
        return failure::raised(channels::NO_ROOM);
    }
    let scope = id_of(scope, Native::Scope);
    answer(channel_object(with(|world| {
        channels::make(world, scope, capacity, None)
    })))
}

/// A channel for the answer to what goes into `inbox` (EFF-56).
#[must_use]
pub extern "C" fn ast_async_answer(inbox: u64) -> u64 {
    let inbox = channel_from(inbox);
    channel_object(with(|world| channels::answer_for(world, &inbox)))
}

/// The task that runs for the scheduler of a channel, after it stopped if it was cancelled.
fn channel_task(channel: &Channel) -> Result<Option<Running>, Pair> {
    let running = current_of(channel.scheduler);
    if let Some(stop) = running
        .as_ref()
        .and_then(|running| running.cell.stop_if_cancelled())
    {
        return Err(stop);
    }
    Ok(running)
}

/// Schedules the tasks that a channel woke. A task of a simulation that waits on it now makes its
/// scope go on after the others.
fn finish(channel: &Channel, then: Then, waits: Option<&Running>) {
    if channel.clock == Clock::Simulated
        && let Some(running) = waits
    {
        scopes::suspended(running.task);
    }
    then.finish();
}

/// `async_send(channel, value)`, which gives back whether the value went in. `objects`
/// is 1 if the value is an object.
pub extern "C" fn ast_async_send(channel: u64, value: u64, objects: u64) -> Pair {
    let channel = channel_from(channel);
    let running = match channel_task(&channel) {
        Ok(running) => running,
        Err(stop) => return stop,
    };
    let (sent, then) = channel.send(
        running.as_ref().map(|running| &running.cell),
        value,
        results(objects),
    );
    match sent {
        Done::Now(sent) => {
            finish(&channel, then, None);
            answer(u64::from(sent))
        }
        Done::Stopped(stop) => {
            finish(&channel, then, None);
            stop
        }
        Done::Later => {
            finish(&channel, then, running.as_ref());
            running.as_ref().map_or(answer(0), suspend)
        }
        Done::Stuck => {
            finish(&channel, then, None);
            failure::raised(STUCK)
        }
    }
}

/// `channel.receive()`, which gives back an `Option`.
#[must_use]
pub extern "C" fn ast_async_receive(channel: u64) -> Pair {
    let channel = channel_from(channel);
    let running = match channel_task(&channel) {
        Ok(running) => running,
        Err(stop) => return stop,
    };
    let (received, then) = channel.receive(running.as_ref().map(|running| &running.cell));
    let value = match received {
        Done::Now(value) => {
            finish(&channel, then, None);
            value
        }
        Done::Stuck => {
            finish(&channel, then, None);
            return failure::raised(STUCK);
        }
        Done::Stopped(stop) => {
            finish(&channel, then, None);
            return stop;
        }
        Done::Later => {
            finish(&channel, then, running.as_ref());
            let Some(running) = running else {
                return answer(option(None, Results::Numbers));
            };
            // The task goes on with a value that a sender handed it, or with `None`.
            let reply = suspend(&running);
            if reply.status != 0 {
                return reply;
            }
            let handed = running.cell.hot().handed.take();
            handed.map(|_| reply.value)
        }
    };
    answer(option(value, channel.results()))
}

/// `channel.close()`.
pub extern "C" fn ast_async_close(channel: u64) {
    let channel = channel_from(channel);
    with(|world| channels::close(world, &channel));
}

/// `channel.send_now(value)`.
#[must_use]
pub extern "C" fn ast_async_try_send(channel: u64, value: u64, objects: u64) -> u64 {
    let channel = channel_from(channel);
    let (sent, then) = channel.try_send(value, results(objects));
    finish(&channel, then, None);
    u64::from(sent)
}

/// `async.publisher(scope)` (EFF-48).
#[must_use]
pub extern "C" fn ast_async_publisher(scope: u64) -> u64 {
    let scope = id_of(scope, Native::Scope);
    let publisher = with(|world| publishers::publisher(world, scope));
    native(Native::Publisher, publisher)
}

/// `publisher.subscribe(capacity)`.
#[must_use]
pub extern "C" fn ast_async_subscribe(publisher: u64, capacity: u64) -> Pair {
    if capacity < 1 {
        return failure::raised(channels::NO_ROOM);
    }
    let publisher = id_of(publisher, Native::Publisher);
    match with(|world| publishers::subscribe(world, publisher, capacity)) {
        Some(channel) => answer(channel_object(channel)),
        None => failure::raised(channels::SCOPE_ENDED),
    }
}

/// `publisher.publish(value)`.
pub extern "C" fn ast_async_publish(publisher: u64, value: u64, objects: u64) {
    let publisher = id_of(publisher, Native::Publisher);
    with(|world| publishers::publish(world, publisher, value, results(objects)));
}

/// `publisher.subscribers()`.
#[must_use]
pub extern "C" fn ast_async_subscribers(publisher: u64) -> u64 {
    let publisher = id_of(publisher, Native::Publisher);
    with(|world| publishers::subscribers(world, publisher))
}

/// The microseconds that the simulation around the code has run (EFF-24).
#[must_use]
pub extern "C" fn ast_async_elapsed() -> u64 {
    let running = innermost(&|running| running.clock == Clock::Simulated);
    running.map_or(0, |running| {
        with(|world| scheduler::time(world, running.scheduler)).cast_unsigned()
    })
}

/// Deferred code with effects starts to run: the task that runs it is not cancelled
/// until it ends (EFF-36).
pub extern "C" fn ast_defer_enter() {
    defers(1);
}

/// Deferred code with effects ended, in a block that the stop with `value` and `signal`
/// leaves, or none if `signal` is 0. Gives back the stop signal of the task if it was
/// cancelled while the code ran, and then lets go of `value` if it is an object.
#[must_use]
pub extern "C" fn ast_defer_leave(value: u64, signal: u64) -> Pair {
    defers(-1);
    let stop = match innermost(&|_| true) {
        Some(running) => running.cell.stop_if_cancelled(),
        None => stopping::stop_main_here(),
    };
    let Some(stop) = stop else {
        return answer(0);
    };
    // The stop of the task goes on in place of the one that left the block.
    if signal != 0 {
        ast_stop_replaced(value, signal);
    }
    stop
}

/// Another stop goes on in place of the one with `value` and `signal`: lets go of `value` if it is
/// an object.
pub extern "C" fn ast_stop_replaced(value: u64, signal: u64) {
    let stop = Pair {
        value,
        status: signal,
    };
    if stop_results(stop) == Results::Objects {
        objects::release(value);
    }
}

/// How much deferred code the innermost task runs now, if a task runs.
#[must_use]
pub fn defers_now() -> Option<u32> {
    let running = innermost(&|_| true)?;
    Some(running.cell.hot().defers)
}

/// Sets how much deferred code the innermost task runs back to what `defers_now` gave: a caught
/// panic leaves deferred code without saying so (MOD-30).
pub fn restore_defers(depth: Option<u32>) {
    let (Some(depth), Some(running)) = (depth, innermost(&|_| true)) else {
        return;
    };
    running.cell.hot().defers = depth;
}

/// Counts the deferred code that the innermost task runs, or `main` outside of every scope.
fn defers(change: i32) {
    if let Some(running) = innermost(&|_| true) {
        let mut hot = running.cell.hot();
        hot.defers = hot.defers.saturating_add_signed(change);
    } else {
        stopping::main_defers(change);
    }
}
