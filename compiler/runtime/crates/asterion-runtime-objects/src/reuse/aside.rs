//! What threads that have nothing to do keep of free blocks.
//!
//! A thread keeps up to two batches of each class for itself. If it rests for long, those would keep their pages, and
//! they can lie on as many pages as they are. So a thread puts its lists aside before it rests, where a look (`idle.rs`)
//! can take them, and takes them again when it goes on. Until then it has none, so if somebody runs code on it
//! meanwhile, as Tokio does when a connection has something to read, that takes blocks as a new thread does.

use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::reuse::blocks;
use crate::reuse::slabs::{self, CLASSES};

/// The first block of each list of a thread, as an address, or 0.
struct Lists([usize; CLASSES]);

type Place = Arc<Mutex<Lists>>;

/// The places of all threads that rested once.
static PLACES: Mutex<Vec<Place>> = Mutex::new(Vec::new());

thread_local! {
    static PLACE: Place = {
        let place = Arc::new(Mutex::new(Lists([0; CLASSES])));
        locked(&PLACES).push(Arc::clone(&place));
        place
    };
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Notes that this thread has nothing to do from now on.
pub fn rests() {
    // A thread that ends gives everything back anyway.
    let _ended = PLACE.try_with(|place| {
        for (class, list) in locked(place).0.iter_mut().enumerate() {
            // If it rests twice without going on, the first lists are still there.
            if *list == 0 {
                *list = blocks::hand_out(class).expose_provenance();
            }
        }
    });
}

/// Notes that this thread has something to do again.
pub fn goes_on() {
    let _ended = PLACE.try_with(|place| {
        for (class, list) in locked(place).0.iter_mut().enumerate() {
            if *list != 0 {
                blocks::take_in(class, ptr::with_exposed_provenance_mut(*list));
                *list = 0;
            }
        }
    });
}

/// Gives the blocks of all threads that rest to everybody.
pub(super) fn give_all() {
    let mut places = locked(&PLACES);
    for place in places.iter() {
        for (class, list) in locked(place).0.iter_mut().enumerate() {
            slabs::give_batch(class, ptr::with_exposed_provenance_mut(*list));
            *list = 0;
        }
    }
    // Those of threads that ended.
    places.retain(|place| Arc::strong_count(place) > 1);
}
