//! What a program has open: clients and memberships. A program has a record with a number for each,
//! and the number is never given again.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_objects::objects;
use asterion_runtime_values::values;

/// The last number that something got.
static LAST: AtomicU64 = AtomicU64::new(0);

/// Things of one kind that are open, by their number.
pub(crate) struct Open<T>(Mutex<BTreeMap<u64, Arc<T>>>);

impl<T> Open<T> {
    /// No things.
    pub(crate) const fn new() -> Open<T> {
        Open(Mutex::new(BTreeMap::new()))
    }

    fn all(&self) -> MutexGuard<'_, BTreeMap<u64, Arc<T>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Everything that is open.
    pub(crate) fn list(&self) -> Vec<Arc<T>> {
        self.all().values().map(Arc::clone).collect()
    }

    /// Keeps something, and gives back a new record of the program with its number.
    pub(crate) fn keep(&self, thing: Arc<T>) -> u64 {
        let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        self.all().insert(number, thing);
        values::fields(0, &[number], 0)
    }

    /// What a record of the program stands for, if it is open.
    pub(crate) fn find(&self, record: u64) -> Option<Arc<T>> {
        self.all().get(&objects::field(record, 0)).map(Arc::clone)
    }

    /// Ends the use of what a record of the program stands for, and gives it back if it was open.
    pub(crate) fn remove(&self, record: u64) -> Option<Arc<T>> {
        self.all().remove(&objects::field(record, 0))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use asterion_runtime_objects::objects;

    use super::Open;

    #[test]
    fn a_thing_is_found_by_its_record_until_it_is_removed() {
        let open = Open::new();
        let (first, second) = (open.keep(Arc::new('a')), open.keep(Arc::new('b')));
        assert_eq!(open.find(first).as_deref(), Some(&'a'));
        assert_eq!(open.remove(first).as_deref(), Some(&'a'));
        assert_eq!(open.find(first), None);
        assert_eq!(open.remove(first), None);
        assert_eq!(open.find(second).as_deref(), Some(&'b'));
        objects::release(first);
        objects::release(second);
    }
}
