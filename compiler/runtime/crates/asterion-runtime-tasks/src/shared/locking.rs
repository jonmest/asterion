//! Running code with a place of a lock (EFF-47).

use asterion_runtime_fibers::calls;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells;
use super::super::{answer, current, lock_in, stopping, suspend, target_of};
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
    let running = current(target_of(guarded.handlers, guarded.key));
    if running.is_none()
        && let Some(stop) = stopping::stop_main_here()
    {
        return Some(stop);
    }
    let holder = running.as_ref().map_or(0, |running| running.task);
    match lock.acquire(running.as_ref(), holder, without) {
        Acquired::Now => {}
        Acquired::Full => return None,
        Acquired::Stopped(stop) => return Some(stop),
        Acquired::Panics(message) => return Some(failure::raised(message)),
        Acquired::Later => {
            let reply = running.as_ref().map_or(answer(0), suspend);
            if reply.status != 0 {
                // It can have got a place and be cancelled before it went on.
                let woken = lock.release(holder);
                if !woken.is_empty() {
                    cells::schedule(woken);
                }
                return Some(reply);
            }
        }
    }
    let ended = calls::call(guarded.body, guarded.handlers, &[]);
    let woken = lock.release(holder);
    if !woken.is_empty() {
        cells::schedule(woken);
    }
    Some(ended)
}
