//! The functions of `std/async` that compiled code calls.

use std::thread;
use std::time::Duration;

use asterion_abi::{COUNT, Kind, MASK, SHAPE, SYSTEM_ASYNC, Shape};

use super::channels::{self, Done, STUCK};
use super::locks::{self, Acquired};
use super::scheduler::{self, Timer};
use super::scopes::{self, Opening, Reason};
use super::{
    Clock, Native, Running, Target, answer, closure_target, current, current_of, id_of, innermost,
    native, option, results, stop_results, suspend, target_of, with,
};
use crate::fibers::{self, Results};
use crate::table::Pair;
use crate::{failure, memory, objects, text, values};

const OUTSIDE: &str = "code inside `async.simulate` waited on a task or handler from outside";

pub(crate) extern "C" fn ast_async_sleep(closure: u64, millis: u64) -> Pair {
    let millis = millis.cast_signed();
    let target = closure_target(closure);
    let Some(running) = current(target) else {
        if target == Target::Real {
            thread::sleep(Duration::from_millis(u64::try_from(millis).unwrap_or(0)));
            return answer(0);
        }
        return failure::raised(OUTSIDE);
    };
    let stopped = with(|world| {
        if let Some(stop) = scopes::stop_if_cancelled(world, running.task) {
            return Some(stop);
        }
        let timer = Timer::Wake(running.task);
        let key = scheduler::set_timer(world, running.scheduler, millis, timer);
        scopes::waits(world, running.task, Reason::Timer(key));
        None
    });
    stopped.unwrap_or_else(|| suspend(running))
}

pub(crate) extern "C" fn ast_async_scope(body: u64, handlers: u64, key: u64, objects: u64) -> Pair {
    let opening = Opening {
        body,
        handlers,
        limit: None,
        results: results(objects),
    };
    open(target_of(handlers, key), opening)
}

pub(crate) extern "C" fn ast_async_timeout(
    millis: u64,
    body: u64,
    handlers: u64,
    key: u64,
    objects: u64,
) -> Pair {
    let opening = Opening {
        body,
        handlers,
        limit: Some(millis.cast_signed()),
        results: results(objects),
    };
    open(target_of(handlers, key), opening)
}

/// Opens a scope and waits until it ends. Outside of the tasks of `main`, its body is the first
/// task of a new scheduler.
fn open(target: Target, opening: Opening) -> Pair {
    let Some(running) = current(target) else {
        if target == Target::Real {
            return scheduler::run(Clock::Real, Box::new(move || open(target, opening)));
        }
        return failure::raised(OUTSIDE);
    };
    if let Some(stop) = with(|world| scopes::stop_if_cancelled(world, running.task)) {
        return stop;
    }
    with(|world| scopes::open(world, running, &opening));
    suspend(running)
}

pub(crate) extern "C" fn ast_async_spawn(scope: u64, task: u64, objects: u64) -> Pair {
    let scope = id_of(scope, Native::Scope);
    let scheduler = with(|world| world.scopes.get(&scope).map(|found| found.scheduler));
    let Some(scheduler) = scheduler else {
        return failure::raised(channels::SCOPE_ENDED);
    };
    let running = current_of(scheduler);
    with(|world| {
        if let Some(running) = running
            && let Some(stop) = scopes::stop_if_cancelled(world, running.task)
        {
            return stop;
        }
        answer(scopes::spawn(world, scope, task, results(objects)))
    })
}

pub(crate) extern "C" fn ast_async_wait(task: u64) -> Pair {
    let target = id_of(task, Native::Task);
    let scheduler = with(|world| world.tasks.get(&target).map(|found| found.scheduler));
    let Some(running) = scheduler.and_then(current_of) else {
        return failure::raised(OUTSIDE);
    };
    match with(|world| scopes::wait_for(world, running, target)) {
        Some(now) => now,
        None => suspend(running),
    }
}

pub(crate) extern "C" fn ast_async_check(handlers: u64, key: u64) -> Pair {
    let Some(running) = current(target_of(handlers, key)) else {
        return answer(0);
    };
    let stopped = with(|world| {
        let stop = scopes::stop_if_cancelled(world, running.task);
        if stop.is_none() {
            scopes::take_turns(world, running.task);
        }
        stop
    });
    stopped.unwrap_or_else(|| suspend(running))
}

pub(crate) extern "C" fn ast_async_simulate(
    body: u64,
    handlers: u64,
    key: u64,
    system: u64,
) -> Pair {
    let code = objects::field(objects::field(system, 0), 0);
    scheduler::run(
        Clock::Simulated,
        Box::new(move || {
            let scheduler = innermost(&|_| true).map(|found| found.scheduler);
            let simulated = simulated_handlers(code, scheduler.unwrap_or(0), key, handlers);
            let ended = fibers::call(body, simulated, &[]);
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

pub(crate) extern "C" fn ast_async_lock() -> u64 {
    let lock = with(|world| {
        let lock = world.next();
        world.locks.insert(lock, locks::Lock::default());
        lock
    });
    native(Native::Lock, lock)
}

pub(crate) extern "C" fn ast_async_alone(lock: u64, body: u64, handlers: u64, key: u64) -> Pair {
    let lock = id_of(lock, Native::Lock);
    let running = current(target_of(handlers, key));
    let holder = running.map_or(0, |running| running.task);
    match with(|world| locks::acquire(world, lock, running, holder)) {
        Acquired::Now => {}
        Acquired::Stopped(stop) => return stop,
        Acquired::Later => {
            let reply = running.map_or(answer(0), suspend);
            if reply.status != 0 {
                return reply;
            }
        }
    }
    let ended = fibers::call(body, handlers, &[]);
    with(|world| locks::release(world, lock, holder));
    ended
}

pub(crate) extern "C" fn ast_async_channel(scope: u64, capacity: u64) -> Pair {
    if capacity < 1 {
        return failure::raised(channels::NO_ROOM);
    }
    let scope = id_of(scope, Native::Scope);
    let channel = with(|world| channels::make(world, scope, capacity, None));
    answer(native(Native::Channel, channel))
}

/// The task that runs for the scheduler of a channel, after it stopped if it was cancelled.
fn channel_task(channel: u64) -> Result<Option<Running>, Pair> {
    let scheduler = with(|world| world.channels.get(&channel).map(|found| found.scheduler));
    let running = scheduler.and_then(current_of);
    if let Some(running) = running
        && let Some(stop) = with(|world| scopes::stop_if_cancelled(world, running.task))
    {
        return Err(stop);
    }
    Ok(running)
}

pub(crate) extern "C" fn ast_async_send(channel: u64, value: u64, objects: u64) -> Pair {
    let channel = id_of(channel, Native::Channel);
    let running = match channel_task(channel) {
        Ok(running) => running,
        Err(stop) => return stop,
    };
    let task = running.map(|running| running.task);
    match with(|world| channels::send(world, channel, task, value, results(objects))) {
        Done::Now(sent) => answer(u64::from(sent)),
        Done::Later => running.map_or(answer(0), suspend),
        Done::Stuck => failure::raised(STUCK),
    }
}

pub(crate) extern "C" fn ast_async_receive(channel: u64) -> Pair {
    let channel = id_of(channel, Native::Channel);
    let running = match channel_task(channel) {
        Ok(running) => running,
        Err(stop) => return stop,
    };
    let task = running.map(|running| running.task);
    let value = match with(|world| channels::receive(world, channel, task)) {
        Done::Now(value) => value,
        Done::Stuck => return failure::raised(STUCK),
        Done::Later => {
            let reply = running.map_or(answer(0), suspend);
            if reply.status != 0 {
                return reply;
            }
            let handed = with(|world| {
                let found = task.and_then(|task| world.tasks.get_mut(&task))?;
                found.handed.take()
            });
            handed.map(|_| reply.value)
        }
    };
    let results = with(|world| channels::results(world, channel));
    answer(option(value, results))
}

pub(crate) extern "C" fn ast_async_close(channel: u64) {
    let channel = id_of(channel, Native::Channel);
    with(|world| channels::close(world, channel));
}

pub(crate) extern "C" fn ast_async_try_send(channel: u64, value: u64, objects: u64) -> u64 {
    let channel = id_of(channel, Native::Channel);
    u64::from(with(|world| {
        channels::try_send(world, channel, value, results(objects))
    }))
}

pub(crate) extern "C" fn ast_async_publisher(scope: u64) -> u64 {
    let scope = id_of(scope, Native::Scope);
    let publisher = with(|world| channels::publisher(world, scope));
    native(Native::Publisher, publisher)
}

pub(crate) extern "C" fn ast_async_subscribe(publisher: u64, capacity: u64) -> Pair {
    if capacity < 1 {
        return failure::raised(channels::NO_ROOM);
    }
    let publisher = id_of(publisher, Native::Publisher);
    match with(|world| channels::subscribe(world, publisher, capacity)) {
        Some(channel) => answer(native(Native::Channel, channel)),
        None => failure::raised(channels::SCOPE_ENDED),
    }
}

pub(crate) extern "C" fn ast_async_publish(publisher: u64, value: u64, objects: u64) {
    let publisher = id_of(publisher, Native::Publisher);
    with(|world| channels::publish(world, publisher, value, results(objects)));
}

pub(crate) extern "C" fn ast_async_subscribers(publisher: u64) -> u64 {
    let publisher = id_of(publisher, Native::Publisher);
    with(|world| channels::subscribers(world, publisher))
}

pub(crate) extern "C" fn ast_defer_enter() {
    defers(1);
}

pub(crate) extern "C" fn ast_defer_leave(value: u64, signal: u64) -> Pair {
    defers(-1);
    let running = innermost(&|_| true);
    let stop =
        running.and_then(|running| with(|world| scopes::stop_if_cancelled(world, running.task)));
    let Some(stop) = stop else {
        return answer(0);
    };
    // The stop of the task goes on in place of the one that left the block.
    if signal != 0
        && stop_results(Pair {
            value,
            status: signal,
        }) == Results::Objects
    {
        objects::release(value);
    }
    stop
}

/// How much deferred code the innermost task runs now, if a task runs.
pub(crate) fn defers_now() -> Option<u32> {
    let running = innermost(&|_| true)?;
    with(|world| world.tasks.get(&running.task).map(|task| task.defers))
}

/// Sets how much deferred code the innermost task runs back to what `defers_now` gave: a caught
/// panic leaves deferred code without saying so (MOD-30).
pub(crate) fn restore_defers(depth: Option<u32>) {
    let (Some(depth), Some(running)) = (depth, innermost(&|_| true)) else {
        return;
    };
    with(|world| {
        if let Some(task) = world.tasks.get_mut(&running.task) {
            task.defers = depth;
        }
    });
}

/// Counts the deferred code that the innermost task runs.
fn defers(change: i32) {
    let running = innermost(&|_| true);
    if let Some(running) = running {
        with(|world| scopes::defers(world, running.task, change));
    }
}
