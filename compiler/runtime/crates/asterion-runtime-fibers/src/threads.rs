//! What the threads that run the program do now, asked with a signal (PRG-55, PRG-56): `SIGPROF`.
//! While a profile runs, a timer of each thread sends it a hundred times for each second that the
//! thread uses the processor. And for the calls of a task that runs, `now` sends it once.
//!
//! The handler notes the calls that the signal interrupted (`frames`), as far as they are in the
//! code of the program: the calls of the runtime library have no names. It takes no memory and no
//! lock: a thread has room for its samples (`ring`) before its timer starts. While no profile runs,
//! there are no timers, and nothing here costs time.

use std::cell::Cell;
use std::mem::{self, MaybeUninit};
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_objects::{entries, memory};

use crate::frames::{self, Frame};
use crate::interrupted::{self, Interrupted};
use crate::ring::Ring;

/// How long a thread uses the processor between two samples of a profile.
pub const BETWEEN_SAMPLES: Duration = Duration::from_millis(10);

/// The most calls of the program that a sample has. Of longer lists, the outer calls are missing.
const MOST_CALLS: usize = 128;

/// How long `now` waits for the threads, which answer at once unless the system does not let them,
/// as on a machine that has more to do than it can.
const PATIENCE: Duration = Duration::from_secs(1);

/// The addresses that calls come back to, as far as they are in the code of the program.
pub(crate) fn calls_of_program(calls: impl Iterator<Item = Frame>) -> impl Iterator<Item = u64> {
    calls
        .map(|call| call.after)
        .filter(|after| interrupted::is_code(*after))
}

/// Puts the addresses that the calls from here on come back to into the array, as far as they are in
/// the code of the program, and gives back how many there are.
pub fn calls_here(into: &mut [u64]) -> usize {
    let found = calls_of_program(frames::walk(Frame::here()));
    let places = into.iter_mut().zip(found);
    places.map(|(place, call)| *place = call).count()
}

/// A thread that runs the program.
#[derive(Debug)]
struct Watched {
    /// Its number in the system.
    thread: libc::pid_t,
    /// Where it notes the last call into the runtime library (`entries`).
    note: u64,
    /// The task that it runs, or 0.
    task: AtomicU64,
    /// The samples of the profile, once one started.
    samples: OnceLock<Ring>,
    /// What `now` asked for.
    asked: Asked,
}

/// The answer of a thread to `now`.
#[derive(Debug)]
struct Asked {
    /// Whether the thread has yet to answer.
    is_open: AtomicBool,
    task: AtomicU64,
    count: AtomicUsize,
    calls: [AtomicU64; MOST_CALLS],
}

/// The threads that run the program.
static THREADS: Mutex<Vec<Arc<Watched>>> = Mutex::new(Vec::new());

thread_local! {
    /// What the others know of this thread, or null. It has no destructor, so the signal handler
    /// may read it. `THREADS` keeps what it refers to until `leave` made it null.
    static OWN: Cell<*const Watched> = const { Cell::new(ptr::null()) };
}

/// The profile that runs: the number of the timers that it has.
static PROFILE: Mutex<Option<Timers>> = Mutex::new(None);

/// The timers of a profile, each with the number of its thread.
#[derive(Default)]
struct Timers(Vec<(libc::pid_t, libc::timer_t)>);

// SAFETY: a timer of the system is a number that every thread of the process may use.
unsafe impl Send for Timers {}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Notes that this thread runs the program from now on. Its stack for signal handlers has to be
/// there already (`stack`).
pub fn enter() {
    // SAFETY: `gettid` has no preconditions.
    let thread = unsafe { libc::gettid() };
    let own = Arc::new(Watched {
        thread,
        note: entries::place(),
        task: AtomicU64::new(0),
        samples: OnceLock::new(),
        asked: Asked {
            is_open: AtomicBool::new(false),
            task: AtomicU64::new(0),
            count: AtomicUsize::new(0),
            calls: [const { AtomicU64::new(0) }; MOST_CALLS],
        },
    });
    let mut profile = lock(&PROFILE);
    OWN.set(Arc::as_ptr(&own));
    if let Some(timers) = &mut *profile {
        timers.start(&own);
    }
    lock(&THREADS).push(own);
}

/// Notes that this thread ends.
pub fn leave() {
    // SAFETY: `gettid` has no preconditions.
    let thread = unsafe { libc::gettid() };
    let mut profile = lock(&PROFILE);
    if let Some(timers) = &mut *profile {
        timers.end(|of| of == thread);
    }
    OWN.set(ptr::null());
    // The samples that nobody took yet are lost with the thread.
    lock(&THREADS).retain(|watched| watched.thread != thread);
}

/// Notes which task this thread runs from now on, or 0 for none. Never inlined: the code of a task
/// can go on on another thread after it waited.
#[inline(never)]
pub fn runs(task: u64) {
    // SAFETY: `THREADS` keeps what `OWN` refers to until `leave`, which this thread calls.
    if let Some(own) = unsafe { OWN.get().as_ref() } {
        own.task.store(task, Ordering::Relaxed);
    }
}

/// How many threads there are for tasks and the program itself, and how many run a task now.
#[must_use]
pub fn count() -> (usize, usize) {
    let threads = lock(&THREADS);
    let busy = |thread: &&Arc<Watched>| thread.task.load(Ordering::Relaxed) != 0;
    (threads.len(), threads.iter().filter(busy).count())
}

/// A thread that runs a task or `main`, for a debugger that has stopped it.
#[derive(Debug, Clone, Copy)]
pub struct Stopped {
    /// Its number in the system.
    pub thread: i32,
    /// The frame pointer of the last call of the program into the runtime library. Only while the
    /// thread is in there, the call has not ended.
    pub base: u64,
    /// The address that this call comes back to.
    pub after: u64,
}

/// The thread that runs a task now, or, for the task 0, one that runs code of no task and has called
/// the runtime library before.
#[must_use]
pub fn thread_of(task: u64) -> Option<Stopped> {
    let threads = lock(&THREADS);
    let runs = |thread: &&Arc<Watched>| {
        thread.task.load(Ordering::Relaxed) == task
            && (task != 0 || memory::read(thread.note, 0) != 0)
    };
    threads.iter().find(runs).map(|thread| Stopped {
        thread: thread.thread,
        base: memory::read(thread.note, 0),
        after: memory::read(thread.note, 8),
    })
}

/// What a thread did when it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doing {
    /// The task that it ran, or 0.
    pub task: u64,
    /// The addresses that its calls come back to, the innermost first.
    pub calls: Vec<u64>,
}

/// Asks every thread that runs a task what it does now, and the one that runs `main` as well if no
/// task runs.
#[must_use]
pub fn now() -> Vec<Doing> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = lock(&ONE_AT_A_TIME);
    if !handle_signal() {
        return Vec::new();
    }
    let mut asked = lock(&THREADS).clone();
    asked.retain(|thread| thread.ask());
    let until = Instant::now() + PATIENCE;
    let is_open = |thread: &Arc<Watched>| thread.asked.is_open.load(Ordering::Acquire);
    while asked.iter().any(is_open) && Instant::now() < until {
        thread::sleep(Duration::from_micros(50));
    }
    asked.iter().filter_map(|thread| thread.answer()).collect()
}

impl Watched {
    /// Sends the thread the signal, and gives back whether it will answer. The thread that asks
    /// answers itself.
    fn ask(&self) -> bool {
        self.asked.is_open.store(true, Ordering::Release);
        if ptr::eq(self, OWN.get()) {
            let mut calls = [0; MOST_CALLS];
            let count = calls_here(&mut calls);
            self.tell(calls.get(..count).unwrap_or_default());
            return true;
        }
        // SAFETY: `getpid` has no preconditions.
        let process = unsafe { libc::getpid() };
        // SAFETY: the signal has a handler, and the numbers are those of this process and a thread
        // of it. If the thread has ended, the call fails.
        let sent = unsafe { libc::syscall(libc::SYS_tgkill, process, self.thread, libc::SIGPROF) };
        sent == 0
    }

    /// What the thread answered, if it did.
    fn answer(&self) -> Option<Doing> {
        // A thread that did not answer may still do so: nobody reads that.
        if self.asked.is_open.swap(false, Ordering::AcqRel) {
            return None;
        }
        let count = self.asked.count.load(Ordering::Relaxed);
        let calls = self.asked.calls.iter().take(count);
        Some(Doing {
            task: self.asked.task.load(Ordering::Relaxed),
            calls: calls.map(|call| call.load(Ordering::Relaxed)).collect(),
        })
    }

    /// In the signal handler: answers `now`, if it asked.
    fn tell(&self, calls: &[u64]) {
        if !self.asked.is_open.load(Ordering::Acquire) {
            return;
        }
        for (place, call) in self.asked.calls.iter().zip(calls) {
            place.store(*call, Ordering::Relaxed);
        }
        self.asked.count.store(calls.len(), Ordering::Relaxed);
        let task = self.task.load(Ordering::Relaxed);
        self.asked.task.store(task, Ordering::Relaxed);
        self.asked.is_open.store(false, Ordering::Release);
    }
}

/// Why no profile starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Another one runs.
    Busy,
    /// The system gives no timer.
    NoTimer,
}

/// A profile that runs until this is dropped.
#[derive(Debug)]
pub struct Profile(());

impl Profile {
    /// Starts a profile of every thread that runs the program.
    ///
    /// # Errors
    /// If another one runs, or the system refuses.
    pub fn start() -> Result<Profile, Refused> {
        let mut running = lock(&PROFILE);
        if running.is_some() {
            return Err(Refused::Busy);
        }
        if !handle_signal() {
            return Err(Refused::NoTimer);
        }
        let mut timers = Timers::default();
        for thread in lock(&THREADS).iter() {
            timers.start(thread);
        }
        if timers.0.is_empty() {
            return Err(Refused::NoTimer);
        }
        *running = Some(timers);
        Ok(Profile(()))
    }

    /// Calls `see` with each sample since the last time: the calls of the program, the innermost
    /// first. The first one is 0 if the thread was not in the code of the program itself but in the
    /// runtime library. Gives back how many samples were lost, because this was called too seldom.
    pub fn take(&self, mut see: impl FnMut(Vec<u64>)) -> u64 {
        let threads = lock(&THREADS).clone();
        let mut lost = 0;
        let rings = threads.iter().filter_map(|thread| thread.samples.get());
        for ring in rings {
            ring.take(&mut see);
            lost += ring.lost();
        }
        lost
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        // Locked until the end, so that no other profile takes samples at the same time.
        let mut running = lock(&PROFILE);
        if let Some(mut timers) = running.take() {
            timers.end(|_| true);
        }
        self.take(|_| {});
    }
}

impl Timers {
    /// Starts the timer of a thread, which counts the time that the thread uses the processor.
    fn start(&mut self, thread: &Watched) {
        thread.samples.get_or_init(Ring::new);
        // SAFETY: an all-zero `sigevent` is a valid value.
        let mut event: libc::sigevent = unsafe { mem::zeroed() };
        event.sigev_notify = libc::SIGEV_THREAD_ID;
        event.sigev_signo = libc::SIGPROF;
        event.sigev_notify_thread_id = thread.thread;
        // The number of the clock of a thread, as `pthread_getcpuclockid` makes it.
        let clock = (!thread.thread << 3) | 6;
        let mut timer = MaybeUninit::<libc::timer_t>::uninit();
        // SAFETY: `event` is a valid description, and `timer` has room for the number.
        if unsafe { libc::timer_create(clock, &raw mut event, timer.as_mut_ptr()) } != 0 {
            return;
        }
        // SAFETY: `timer_create` worked, so it wrote the number.
        let timer = unsafe { timer.assume_init() };
        let every = libc::timespec {
            tv_sec: 0,
            tv_nsec: libc::c_long::from(BETWEEN_SAMPLES.subsec_nanos().cast_signed()),
        };
        let period = libc::itimerspec {
            it_interval: every,
            it_value: every,
        };
        // SAFETY: the timer was just made, and `period` is a valid description.
        unsafe { libc::timer_settime(timer, 0, &raw const period, ptr::null_mut()) };
        self.0.push((thread.thread, timer));
    }

    /// Ends the timers of the threads that `ends` chooses.
    fn end(&mut self, ends: impl Fn(libc::pid_t) -> bool) {
        self.0.retain(|(thread, timer)| {
            if ends(*thread) {
                // SAFETY: the timer was made by `start`, and is deleted once.
                unsafe { libc::timer_delete(*timer) };
                return false;
            }
            true
        });
    }
}

/// The type of a handler that is installed with `SA_SIGINFO`.
type Handler = extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void);

/// Installs the handler of `SIGPROF` once, and gives back whether it is there. It stays, so that a
/// signal that comes after a profile ended does nothing.
fn handle_signal() -> bool {
    static INSTALLED: AtomicI32 = AtomicI32::new(1);
    if INSTALLED.load(Ordering::Acquire) == 0 {
        return true;
    }
    // SAFETY: an all-zero `sigaction` is a valid value.
    let mut action: libc::sigaction = unsafe { mem::zeroed() };
    let handler: Handler = on_signal;
    // SAFETY: a function pointer is never null and has the size of a `NonNull`, which holds its address.
    let address = unsafe { mem::transmute::<Handler, NonNull<()>>(handler) };
    action.sa_sigaction = address.addr().get();
    // Calls of the system that the signal interrupts go on by themselves.
    action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK | libc::SA_RESTART;
    // SAFETY: `action` is fully set, and `on_signal` has the signature that `SA_SIGINFO` requires.
    let installed = unsafe { libc::sigaction(libc::SIGPROF, &raw const action, ptr::null_mut()) };
    INSTALLED.store(installed, Ordering::Release);
    installed == 0
}

/// The handler of `SIGPROF`. It uses nothing that takes memory or a lock.
extern "C" fn on_signal(_: libc::c_int, info: *mut libc::siginfo_t, context: *mut libc::c_void) {
    // SAFETY: `THREADS` keeps what `OWN` refers to until `leave`, which this thread calls.
    let Some(own) = (unsafe { OWN.get().as_ref() }) else {
        return;
    };
    let Some(found) = Interrupted::from_signal(context) else {
        return;
    };
    // SAFETY: with `SA_SIGINFO` the system passes a valid `siginfo_t`.
    let by_timer = unsafe { info.as_ref() }.is_some_and(|info| info.si_code == libc::SI_TIMER);
    let around = found.call.into_iter().flat_map(frames::walk);
    let mut calls = [found.here.unwrap_or(0); MOST_CALLS + 1];
    let mut count = 1;
    for (place, call) in calls.iter_mut().skip(1).zip(calls_of_program(around)) {
        *place = call;
        count += 1;
    }
    let calls = calls.get(..count).unwrap_or_default();
    if !by_timer {
        own.tell(calls);
    } else if let Some(samples) = own.samples.get() {
        samples.put(calls);
    }
}
