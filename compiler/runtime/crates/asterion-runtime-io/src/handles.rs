//! What files, connections, listeners, and the servers and bodies of `std/net/http` hold in a program:
//! a number of the type `i32`, and a `Held` of the library that keeps the number in use. When the
//! last reference to a `Held` goes, what has the number is closed if the program did not close it,
//! and the number may be given again. So a value never means another file or connection than the
//! one that it was made for, however long the program runs.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use asterion_abi::{COUNT, Kind, MASK, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};

/// What a `Held` keeps open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    /// A `File` of `std/system/files`.
    File,
    /// An `Open` of `std/net/tcp`.
    Connection,
    /// A `Listener` of `std/net/tcp`.
    Listener,
    /// A server of `std/net/http`.
    Server,
    /// An answer of `std/net/http` that is read.
    Stream,
    /// An `Arrival` of `std/net/http`, with the body of its request.
    Asked,
    /// A body of `std/net/http` that is written.
    Writer,
    /// A `Pool` of `std/database`.
    Pool,
    /// A `Transaction` of `std/database`.
    Transaction,
    /// The rows of a statement of `std/database`, which come in parts.
    Rows,
    /// A `Listening` of `std/database/postgres`.
    Listening,
    /// A `Process` of `std/system/processes`.
    Process,
    /// A `Server` of `std/net/grpc`.
    GrpcServer,
    /// A `Link` of `std/net/grpc`.
    GrpcCall,
    /// A `FileWalk` of `std/system/files`.
    Walk,
    /// A `FileWatch` of `std/system/files`.
    Watch,
}

impl Handle {
    const ALL: [Handle; 16] = [
        Handle::File,
        Handle::Connection,
        Handle::Listener,
        Handle::Server,
        Handle::Stream,
        Handle::Asked,
        Handle::Writer,
        Handle::Pool,
        Handle::Transaction,
        Handle::Rows,
        Handle::Listening,
        Handle::Process,
        Handle::GrpcServer,
        Handle::GrpcCall,
        Handle::Walk,
        Handle::Watch,
    ];

    /// The first word of its `Held`, which no value of `asterion-runtime-tasks` has.
    fn code(self) -> u64 {
        match self {
            Handle::File => 101,
            Handle::Connection => 102,
            Handle::Listener => 103,
            Handle::Server => 104,
            Handle::Stream => 105,
            Handle::Asked => 106,
            Handle::Writer => 107,
            Handle::Pool => 108,
            Handle::Transaction => 109,
            Handle::Process => 110,
            Handle::GrpcServer => 111,
            Handle::GrpcCall => 112,
            Handle::Walk => 113,
            Handle::Watch => 114,
            Handle::Rows => 115,
            Handle::Listening => 116,
        }
    }
}

/// How many parts the numbers in use have, each with a lock of its own.
const PARTS: usize = 64;

/// The largest number: that of the type `i32`, which the library gives them.
const MOST: u64 = 0x7fff_ffff;

/// Numbers from 1 to the largest `i32`, given in order. After the last one they start again at 1
/// and leave out those in use.
struct Numbers {
    given: AtomicU64,
    used: [Mutex<BTreeSet<u64>>; PARTS],
}

impl Numbers {
    const fn after(given: u64) -> Numbers {
        Numbers {
            given: AtomicU64::new(given),
            used: [const { Mutex::new(BTreeSet::new()) }; PARTS],
        }
    }

    /// Changes the numbers in use in the part of `number`.
    fn change<T>(&self, number: u64, change: impl FnOnce(&mut BTreeSet<u64>) -> T) -> Option<T> {
        let part = usize::try_from(number).unwrap_or_default() % PARTS;
        let used = self.used.get(part)?;
        Some(change(
            &mut used.lock().unwrap_or_else(PoisonError::into_inner),
        ))
    }

    fn next(&self) -> u64 {
        loop {
            let number = self.given.fetch_add(1, Ordering::Relaxed) % MOST + 1;
            if self.change(number, |used| used.insert(number)) != Some(false) {
                return number;
            }
        }
    }

    fn let_go(&self, number: u64) {
        self.change(number, |used| used.remove(&number));
    }
}

/// The numbers of files.
static FILES: Numbers = Numbers::after(0);

/// The numbers of connections.
static CONNECTIONS: Numbers = Numbers::after(0);

/// The numbers of listeners.
static LISTENERS: Numbers = Numbers::after(0);

/// The numbers of web servers.
static SERVERS: Numbers = Numbers::after(0);

/// The numbers of streams and of waiting requests, whose bodies are streams with the same number.
static STREAMS: Numbers = Numbers::after(0);

/// The numbers of writers.
static WRITERS: Numbers = Numbers::after(0);

/// The numbers of pools.
static POOLS: Numbers = Numbers::after(0);

/// The numbers of transactions.
static TRANSACTIONS: Numbers = Numbers::after(0);

/// The numbers of rows that come in parts.
static ROWS: Numbers = Numbers::after(0);

/// The numbers of those that listen to a channel of a database.
static LISTENING: Numbers = Numbers::after(0);

/// The numbers of processes.
static PROCESSES: Numbers = Numbers::after(0);

/// The numbers of servers of gRPC.
static GRPC_SERVERS: Numbers = Numbers::after(0);

/// The numbers of calls of gRPC.
static GRPC_CALLS: Numbers = Numbers::after(0);

/// The numbers of walks through folders.
static WALKS: Numbers = Numbers::after(0);

/// The numbers of watches.
static WATCHES: Numbers = Numbers::after(0);

/// The numbers that a kind of handle takes its own from.
fn numbers(handle: Handle) -> &'static Numbers {
    match handle {
        Handle::File => &FILES,
        Handle::Connection => &CONNECTIONS,
        Handle::Listener => &LISTENERS,
        Handle::Server => &SERVERS,
        Handle::Stream | Handle::Asked => &STREAMS,
        Handle::Writer => &WRITERS,
        Handle::Pool => &POOLS,
        Handle::Transaction => &TRANSACTIONS,
        Handle::Rows => &ROWS,
        Handle::Listening => &LISTENING,
        Handle::Process => &PROCESSES,
        Handle::GrpcServer => &GRPC_SERVERS,
        Handle::GrpcCall => &GRPC_CALLS,
        Handle::Walk => &WALKS,
        Handle::Watch => &WATCHES,
    }
}

/// A new number for a handle, which is in use until `held` made a `Held` with it and the last
/// reference to that goes, or until `let_go`.
#[must_use]
pub fn number(handle: Handle) -> u64 {
    numbers(handle).next()
}

/// Lets go of a number that no `Held` was made for.
pub fn let_go(handle: Handle, number: u64) {
    numbers(handle).let_go(number);
}

/// The `Held` of a handle.
#[must_use]
pub fn held(handle: Handle, number: u64) -> u64 {
    let object = objects::allocate(40);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields: 2,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), handle.code());
    memory::write(object, objects::field_offset(1), number);
    object
}

/// The handle and the number of a value of the runtime library whose last reference went, if it is
/// a `Held`. The caller closes what has the number, and then lets go of the number.
#[must_use]
pub fn freed(object: u64) -> Option<(Handle, u64)> {
    let code = objects::field(object, 0);
    let handle = Handle::ALL
        .into_iter()
        .find(|handle| handle.code() == code)?;
    Some((handle, objects::field(object, 1)))
}

/// Something that is open, which several threads can use.
type Shared<T> = Arc<Mutex<T>>;

/// What is open, by its number.
pub(crate) struct Table<T>(Mutex<BTreeMap<u64, Shared<T>>>);

impl<T> Table<T> {
    pub(crate) const fn new() -> Table<T> {
        Table(Mutex::new(BTreeMap::new()))
    }

    pub(crate) fn insert(&self, number: u64, opened: T) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.insert(number, Arc::new(Mutex::new(opened)));
    }

    /// What has the number, if it is open. The table is free again when this returns, because other
    /// tasks close what they opened after a panic (EFF-35).
    pub(crate) fn get(&self, number: u64) -> Option<Shared<T>> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(&number).map(Arc::clone)
    }

    /// Lets go of what has the number, and says whether it was open.
    pub(crate) fn remove(&self, number: u64) -> bool {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let removed = all.remove(&number);
        drop(all);
        removed.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{Handle, MOST, Numbers, freed, held};

    // [PRG-13]
    #[test]
    fn numbers_start_again_after_the_largest_and_leave_out_those_in_use() {
        let numbers = Numbers::after(0);
        assert_eq!((numbers.next(), numbers.next()), (1, 2));
        numbers.let_go(1);
        assert_eq!(numbers.next(), 3);
        numbers.given.store(MOST - 1, super::Ordering::Relaxed);
        assert_eq!(numbers.next(), MOST);
        assert_eq!(numbers.next(), 1);
        assert_eq!(numbers.next(), 4);
    }

    #[test]
    fn a_held_says_what_it_keeps_open() {
        for handle in Handle::ALL {
            assert_eq!(freed(held(handle, 7)), Some((handle, 7)));
        }
    }
}
