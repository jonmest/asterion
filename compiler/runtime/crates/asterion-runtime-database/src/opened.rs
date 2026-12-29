//! Things that a program has opened: databases, transactions, the rows of statements, and what other
//! programs send. A record of the program has the number of one, and a `Held` that lets go of it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_objects::objects;
use asterion_runtime_values::values;

/// Things of one kind that are open, by their number.
pub struct Opened<T: ?Sized> {
    handle: Handle,
    things: Mutex<BTreeMap<u64, Arc<T>>>,
}

impl<T: ?Sized> Opened<T> {
    /// Nothing is open yet.
    #[must_use]
    pub const fn new(handle: Handle) -> Opened<T> {
        Opened {
            handle,
            things: Mutex::new(BTreeMap::new()),
        }
    }

    fn all(&self) -> MutexGuard<'_, BTreeMap<u64, Arc<T>>> {
        self.things.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps something, and gives back a new record of the program with its number, the `Held` that
    /// lets go of it when the last value refers to it, and `more`, which are numbers.
    pub fn keep(&self, thing: Arc<T>, more: &[u64]) -> u64 {
        let number = handles::number(self.handle);
        let held = handles::held(self.handle, number);
        self.all().insert(number, thing);
        let mut fields = vec![number, held];
        fields.extend_from_slice(more);
        values::fields(0, &fields, 0b10)
    }

    /// What a record of the program stands for, if it is open.
    #[must_use]
    pub fn find(&self, record: u64) -> Option<Arc<T>> {
        self.all().get(&objects::field(record, 0)).map(Arc::clone)
    }

    /// Lets go of what a record of the program stands for, and gives it back if it was open.
    pub fn take(&self, record: u64) -> Option<Arc<T>> {
        self.remove(objects::field(record, 0))
    }

    /// Lets go of what has the number, and gives it back if it was open.
    pub fn remove(&self, number: u64) -> Option<Arc<T>> {
        self.all().remove(&number)
    }

    /// Everything that is open, in the order in which it was opened.
    pub(crate) fn everything(&self) -> Vec<Arc<T>> {
        self.all().values().map(Arc::clone).collect()
    }
}
