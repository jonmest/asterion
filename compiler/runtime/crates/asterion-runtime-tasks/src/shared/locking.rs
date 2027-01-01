//! Running code with a place of a lock (EFF-47).

use asterion_runtime_fibers::calls;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::{answer, lock_in, look_for, stopping, suspend, target_of};
use super::locks::{Acquired, Without};

/// The code that runs under a lock, with the handlers of the call and the key of `Async`.
#[derive(Clone, Copy)]
pub(crate) struct Guarded {
    pub(crate) body: u64,
    pub(crate) handlers: u64,
    pub(crate) key: u64,
}

/// Runs code with a place of a lock. Gives back nothing if there is none and nobody waits.
pub(crate) fn locked(lock: u64, guarded: Guarded, without: Without) -> Option<Pair> {
    let lock = lock_in(lock);
    let target = target_of(guarded.handlers, guarded.key);
    let found = look_for(target, |running| {
        let holder = running.task;
        match lock.acquire(Some(running), holder, without) {
            Acquired::Later => (holder, Acquired::Later, Some(running.clone())),
            other => (holder, other, None),
        }
    });
    let (holder, acquired, later) = match found {
        Some(found) => found,
        None => {
            if let Some(stop) = stopping::stop_main_here() {
                return Some(stop);
            }
            (0, lock.acquire(None, 0, without), None)
        }
    };
    match acquired {
        Acquired::Now => {}
        Acquired::Full => return None,
        Acquired::Stopped(stop) => return Some(stop),
        Acquired::Panics(message) => return Some(failure::raised(message)),
        Acquired::Later => {
            let reply = later.map_or(answer(0), |running| suspend(&running));
            if reply.status != 0 {
                // It can have got a place and be cancelled before it went on.
                lock.release(holder).schedule();
                return Some(reply);
            }
        }
    }
    let ended = calls::call(guarded.body, guarded.handlers, &[]);
    lock.release(holder).schedule();
    Some(ended)
}
