//! What files, connections, listeners, and the servers and bodies of `std/net/http` are in a program: a record of the
//! library with a number of the type `i32`, and a `Held` that has what is open itself. So whoever uses it finds it
//! there, and needs no table that all threads share. Closing takes it out of its `Held`, and so does the end of the last
//! reference to that. Then the number may be given again. So a value never means another file or connection than the one
//! that it was made for, however long the program runs.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_abi::{Kind, Native, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_panics::failure;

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

    /// What its `Held` is.
    fn native(self) -> Native {
        match self {
            Handle::File => Native::File,
            Handle::Connection => Native::Connection,
            Handle::Listener => Native::Listener,
            Handle::Server => Native::Server,
            Handle::Stream => Native::Stream,
            Handle::Asked => Native::Asked,
            Handle::Writer => Native::Writer,
            Handle::Pool => Native::Pool,
            Handle::Transaction => Native::Transaction,
            Handle::Process => Native::Process,
            Handle::GrpcServer => Native::GrpcServer,
            Handle::GrpcCall => Native::GrpcCall,
            Handle::Walk => Native::Walk,
            Handle::Watch => Native::Watch,
            Handle::Rows => Native::Rows,
            Handle::Listening => Native::Listening,
        }
    }

    /// The first word of its `Held`.
    fn code(self) -> u64 {
        self.native().code()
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

/// Something that a program opens. Each type has a handle of its own, and each handle one type.
pub trait HasHandle: Send + Sync + 'static {
    /// The handle of its `Held`.
    const HANDLE: Handle;

    /// The field of its record in the library that has the `Held`.
    const FIELD: u32;
}

/// Where a `Held` has what is open, until somebody closes it.
struct Place<T: ?Sized>(Mutex<Option<Arc<T>>>);

impl<T: ?Sized> Place<T> {
    fn lock(&self) -> MutexGuard<'_, Option<Arc<T>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The word of a `Held` with its handle, after which come its number and its `Place`.
const CODE: u32 = 0;
const NUMBER: u32 = 1;
const PLACE: u32 = 2;

/// The codes of the handles that a `Held` has.
const FIRST_CODE: u64 = 101;
const LAST_CODE: u64 = 116;

/// What the record of something that is open gets.
#[derive(Debug, Clone, Copy)]
pub struct Opened {
    /// Its number.
    pub number: u64,
    /// The `Held` that has it, which the record takes.
    pub held: u64,
}

/// A new number for something that is open, and a new `Held` that has it.
#[must_use]
pub fn opened<T: HasHandle + ?Sized>(open: Arc<T>) -> Opened {
    let number = number(T::HANDLE);
    let held = held(number, open);
    Opened { number, held }
}

/// A new `Held` that has something open, for a number that `number` gave.
#[must_use]
pub fn held<T: HasHandle + ?Sized>(number: u64, open: Arc<T>) -> u64 {
    let place = Arc::new(Place(Mutex::new(Some(open))));
    objects::native(T::HANDLE.native(), &[number, memory::arc_word(place)])
}

/// Looks into the `Held` of a record. `None` if it is not one of the runtime library: a program can use a value of a
/// handler of its own, or of one in memory, with the handler of the system.
fn look<T: HasHandle + ?Sized, R>(record: u64, look: impl FnOnce(&Place<T>) -> R) -> Option<R> {
    let held =
        (objects::field_count(record) > T::FIELD).then(|| objects::field(record, T::FIELD))?;
    let kind = Shape::from_word(memory::read(held, SHAPE))?.kind;
    let is_one = kind == Kind::Native && objects::field(held, CODE) == T::HANDLE.code();
    // Only `held` makes an object of this kind with this code, and it has a place of this type.
    is_one.then(|| look(memory::arc_value(objects::field(held, PLACE))))
}

/// What the record of a program has open, or `None` if it was closed.
#[must_use]
pub fn find<T: HasHandle + ?Sized>(record: u64) -> Option<Arc<T>> {
    look(record, |place: &Place<T>| place.lock().clone())?
}

/// Takes what is open out of the record of a program, or gives `None` if somebody did so before. Work that has it goes on
/// with it.
#[must_use]
pub fn close<T: HasHandle + ?Sized>(record: u64) -> Option<Arc<T>> {
    look(record, |place: &Place<T>| place.lock().take())?
}

/// Takes what is still open out of a `Held` whose last reference went. Called once for each, with its own type.
#[must_use]
pub fn take_back<T: HasHandle + ?Sized>(held: u64) -> Option<Arc<T>> {
    if objects::field(held, CODE) != T::HANDLE.code() {
        failure::panic("something that is open has another handle");
    }
    let place: Arc<Place<T>> = memory::arc_take(objects::field(held, PLACE));
    place.lock().take()
}

/// The handle and the number of a value of the runtime library whose last reference went, if it is
/// a `Held`. The caller takes back what it has open, and then lets go of the number.
#[must_use]
pub fn freed(object: u64) -> Option<(Handle, u64)> {
    let code = objects::field(object, CODE);
    if !(FIRST_CODE..=LAST_CODE).contains(&code) {
        return None;
    }
    let handle = Handle::ALL
        .into_iter()
        .find(|handle| handle.code() == code)?;
    Some((handle, objects::field(object, NUMBER)))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use asterion_runtime_values::values;

    use super::{
        FIRST_CODE, Handle, HasHandle, LAST_CODE, MOST, Numbers, close, find, freed, held,
        take_back,
    };

    // [PRG-13]
    #[test]
    fn every_handle_code_is_in_the_range_that_freed_looks_at() {
        for handle in Handle::ALL {
            assert!(
                (FIRST_CODE..=LAST_CODE).contains(&handle.code()),
                "{handle:?}"
            );
        }
    }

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

    struct Door;

    impl HasHandle for Door {
        const HANDLE: Handle = Handle::File;
        const FIELD: u32 = 1;
    }

    struct Window;

    impl HasHandle for Window {
        const HANDLE: Handle = Handle::Walk;
        const FIELD: u32 = 1;
    }

    // [PRG-13]
    #[test]
    fn a_record_has_what_is_open_until_somebody_closes_it() {
        let door = Arc::new(Door);
        let made = held(7, Arc::clone(&door));
        assert_eq!(freed(made), Some((Handle::File, 7)));
        let record = values::fields(0, &[7, made], 0b10);
        assert!(find::<Door>(record).is_some_and(|found| Arc::ptr_eq(&found, &door)));
        assert!(find::<Window>(record).is_none());
        // The record, and this test.
        assert_eq!(Arc::strong_count(&door), 2);
        assert!(close::<Door>(record).is_some());
        assert!(close::<Door>(record).is_none() && find::<Door>(record).is_none());
        assert!(take_back::<Door>(made).is_none());
        assert_eq!(Arc::strong_count(&door), 1);
    }

    // [PRG-13]
    #[test]
    fn a_record_that_nobody_has_any_more_gives_back_what_is_open() {
        let door = Arc::new(Door);
        let made = held(8, Arc::clone(&door));
        assert!(take_back::<Door>(made).is_some());
        assert_eq!(Arc::strong_count(&door), 1);
    }

    // [PRG-13]
    #[test]
    fn a_record_that_the_library_made_has_nothing_open() {
        let own = values::fields(0, &[7], 0);
        let record = values::fields(0, &[7, own], 0b10);
        assert!(find::<Door>(record).is_none() && close::<Door>(record).is_none());
    }
}
