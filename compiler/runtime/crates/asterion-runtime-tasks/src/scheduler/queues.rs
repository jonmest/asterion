//! What is ready to run on the threads of Tokio: a line for each of them, and one for what comes from
//! elsewhere.
//!
//! What becomes ready on a thread goes into the line of that thread, and wakes nobody. The thread runs what
//! was woken last before all else, because what that needs is still in the cache, and the rest in the order
//! in which it came. A thread that has nothing left takes from the line for all, and then half of the line of
//! another thread. What waits in the line of a thread that is held up is moved by the one that watches
//! (`watcher.rs`).

use std::cell::Cell as StdCell;
use std::collections::VecDeque;
use std::mem;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use tokio::runtime;

use super::super::cells::Cell;
use super::rounds::{self, Rounds};
use super::threads::{run_one, tokio};
use super::work::Step;

/// Something that is ready to run.
pub(super) enum Ready {
    /// A task of `main`.
    Task(Arc<Cell>),
    /// Work of the runtime library, such as that of a connection.
    Work(Arc<Step>),
}

impl Ready {
    /// Runs it until it waits or ended.
    pub(super) fn run(self) {
        match self {
            Ready::Task(cell) => run_one(cell),
            Ready::Work(step) => step.poll(),
        }
    }
}

/// Where something goes in the line of a thread.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Turn {
    /// Before all else.
    Next,
    /// After what is there.
    Last,
}

/// How many times in a row a thread runs what was woken last, while others wait in its line: two tasks that
/// wake each other shall not keep out the others.
const MOST_IN_A_ROW: u32 = 8;

/// After how many turns a thread looks into the line for all first, so that nobody there waits for as long as
/// the threads find something in their own.
const ALL_FIRST: u64 = 61;

/// The line of one thread, on a line of the cache of its own.
#[repr(align(128))]
#[derive(Default)]
pub(super) struct Queue {
    line: Mutex<Line>,
    /// How many are in it. Whoever looks at all lines reads only this. It is no part of the strict order of `in_round`
    /// and `ASLEEP`: only the thread itself puts something in, and it does so before its round ends or before one begins.
    /// So the watcher, which reads `in_round` as well before it sleeps, misses nothing.
    waiting: AtomicUsize,
    /// Goes up when the thread begins to run something, and when that stopped: it is odd meanwhile.
    pub(super) turns: AtomicU64,
    /// Whether the thread runs a round (`rounds.rs`).
    pub(super) in_round: AtomicBool,
    /// Whether the thread is a spare one that rests (`spares.rs`).
    pub(super) rests: AtomicBool,
    pub(super) rounds: Rounds,
}

#[derive(Default)]
struct Line {
    /// What was woken last.
    next: Option<Ready>,
    rest: VecDeque<Ready>,
    in_a_row: u32,
}

impl Line {
    fn count(&self) -> usize {
        self.rest.len() + usize::from(self.next.is_some())
    }

    fn take(&mut self) -> Option<Ready> {
        if self.in_a_row >= MOST_IN_A_ROW
            && !self.rest.is_empty()
            && let Some(next) = self.next.take()
        {
            self.rest.push_back(next);
        }
        if let Some(next) = self.next.take() {
            self.in_a_row += 1;
            return Some(next);
        }
        self.in_a_row = 0;
        self.rest.pop_front()
    }
}

impl Queue {
    fn line(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many wait in it.
    pub(super) fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    fn put(&self, ready: Ready, turn: Turn) {
        let mut line = self.line();
        let last = match turn {
            Turn::Next => line.next.replace(ready),
            Turn::Last => Some(ready),
        };
        line.rest.extend(last);
        self.waiting.store(line.count(), Ordering::Release);
    }

    fn take(&self) -> Option<Ready> {
        if self.waiting.load(Ordering::Relaxed) == 0 {
            return None;
        }
        let mut line = self.line();
        let taken = line.take();
        self.waiting.store(line.count(), Ordering::Release);
        taken
    }

    /// Takes half of what waits, but not what the thread runs next.
    fn take_half(&self) -> VecDeque<Ready> {
        if self.waiting.load(Ordering::Relaxed) == 0 {
            return VecDeque::new();
        }
        let mut line = self.line();
        let half = line.rest.len().div_ceil(2);
        let left = line.rest.split_off(half);
        let taken = mem::replace(&mut line.rest, left);
        self.waiting.store(line.count(), Ordering::Release);
        taken
    }

    /// Takes all, what the thread would run next first.
    fn take_all(&self) -> VecDeque<Ready> {
        let mut line = self.line();
        let next = line.next.take();
        let mut taken = mem::take(&mut line.rest);
        if let Some(next) = next {
            taken.push_front(next);
        }
        self.waiting.store(0, Ordering::Release);
        taken
    }

    fn put_all(&self, all: VecDeque<Ready>) {
        let mut line = self.line();
        line.rest.extend(all);
        self.waiting.store(line.count(), Ordering::Release);
    }
}

/// The line for all: what became ready on a thread that is none of Tokio, or was taken from a thread that is
/// held up.
#[derive(Default)]
pub(super) struct ForAll {
    line: Mutex<VecDeque<Ready>>,
    waiting: AtomicUsize,
}

impl ForAll {
    fn line(&self) -> MutexGuard<'_, VecDeque<Ready>> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn waiting(&self) -> usize {
        self.waiting.load(Ordering::SeqCst)
    }

    fn put(&self, all: impl IntoIterator<Item = Ready>) {
        let mut line = self.line();
        line.extend(all);
        self.waiting.store(line.len(), Ordering::SeqCst);
    }

    fn take(&self) -> Option<Ready> {
        if self.waiting() == 0 {
            return None;
        }
        let mut line = self.line();
        let taken = line.pop_front();
        self.waiting.store(line.len(), Ordering::SeqCst);
        taken
    }
}

/// The line for all.
pub(super) static FOR_ALL: ForAll = ForAll {
    line: Mutex::new(VecDeque::new()),
    waiting: AtomicUsize::new(0),
};

/// The lines of the threads of Tokio, by the numbers that Tokio gives them.
pub(super) fn queues() -> &'static [Queue] {
    static QUEUES: OnceLock<Box<[Queue]>> = OnceLock::new();
    QUEUES.get_or_init(|| {
        let count = tokio().metrics().num_workers();
        (0..count).map(|_| Queue::default()).collect()
    })
}

/// The worker of this thread, once looked for.
#[derive(Clone, Copy)]
enum Worker {
    Unknown,
    None,
    Owned(usize, &'static Queue),
}

thread_local! {
    static OWN: StdCell<Worker> = const { StdCell::new(Worker::Unknown) };
}

/// The number and the line of this thread, if Tokio runs its work on it. A thread never changes
/// from being a worker to not being one, so this is remembered in the thread.
pub(super) fn own() -> Option<(usize, &'static Queue)> {
    OWN.with(|own| match own.get() {
        Worker::Unknown => {
            let found = runtime::worker_index()
                .and_then(|number| queues().get(number).map(|queue| (number, queue)));
            match found {
                Some((number, queue)) => {
                    own.set(Worker::Owned(number, queue));
                    Some((number, queue))
                }
                None => {
                    own.set(Worker::None);
                    None
                }
            }
        }
        Worker::None => None,
        Worker::Owned(number, queue) => Some((number, queue)),
    })
}

/// Takes in what is ready: into the line of this thread, if it is one of Tokio. Nobody is woken for that. What
/// becomes ready elsewhere goes into the line for all, and wakes a thread.
///
/// It is never inlined, because it reads a value of the thread, and a task can go on on another one.
#[inline(never)]
pub(super) fn put(ready: Ready, turn: Turn) {
    if let Some((_, queue)) = own() {
        queue.put(ready, turn);
        rounds::begin_here(queue);
    } else {
        FOR_ALL.put([ready]);
        rounds::call_one();
    }
}

/// Moves what waits in a line to the line for all.
pub(super) fn give_away(queue: &Queue) {
    FOR_ALL.put(queue.take_all());
}

/// What this thread runs next.
pub(super) fn next() -> Option<Ready> {
    let Some((number, queue)) = own() else {
        return FOR_ALL.take();
    };
    let first = queue.turns.load(Ordering::Relaxed) / 2 % ALL_FIRST == 0;
    if first && let Some(ready) = from_all() {
        return Some(ready);
    }
    queue
        .take()
        .or_else(from_all)
        .or_else(|| steal(number, queue))
}

/// Takes from the line for all. If more is there, another thread is woken for it, if one has nothing to do.
fn from_all() -> Option<Ready> {
    let ready = FOR_ALL.take()?;
    if FOR_ALL.waiting() > 0 {
        rounds::call_one_if_free();
    }
    Some(ready)
}

/// Takes half of the line of another thread. If more is left than this thread runs now, another one is woken
/// for it, if one has nothing to do.
fn steal(number: usize, queue: &Queue) -> Option<Ready> {
    let queues = queues();
    let others = queues
        .iter()
        .cycle()
        .skip(number + 1)
        .take(queues.len() - 1);
    for other in others {
        let mut taken = other.take_half();
        let Some(first) = taken.pop_front() else {
            continue;
        };
        if !taken.is_empty() || other.waiting() > 1 {
            rounds::call_one_if_free();
        }
        queue.put_all(taken);
        return Some(first);
    }
    None
}

#[cfg(test)]
mod tests {
    use std::iter;
    use std::sync::{Arc, Mutex};

    use super::super::work::Step;
    use super::{MOST_IN_A_ROW, Queue, Ready, Turn};

    /// Work that notes its name when it runs.
    fn named(name: &str, ran: &Arc<Mutex<Vec<String>>>) -> Ready {
        let (name, ran) = (name.to_owned(), Arc::clone(ran));
        Ready::Work(Step::new(async move { ran.lock().unwrap().push(name) }))
    }

    /// The names of what `taken` gives, in that order.
    fn order(ran: &Arc<Mutex<Vec<String>>>, taken: impl IntoIterator<Item = Ready>) -> Vec<String> {
        for ready in taken {
            ready.run();
        }
        ran.lock().unwrap().drain(..).collect()
    }

    // [EFF-32]
    #[test]
    fn what_was_woken_last_runs_first_and_the_rest_in_its_order() {
        let ran = Arc::default();
        let queue = Queue::default();
        for name in ["a", "b"] {
            queue.put(named(name, &ran), Turn::Last);
        }
        for name in ["c", "d"] {
            queue.put(named(name, &ran), Turn::Next);
        }
        assert_eq!(queue.waiting(), 4);
        let taken = iter::from_fn(|| queue.take());
        assert_eq!(order(&ran, taken), ["d", "a", "b", "c"]);
        assert_eq!(queue.waiting(), 0);
    }

    // [EFF-32]
    #[test]
    fn tasks_that_wake_each_other_keep_out_no_other_one() {
        let ran = Arc::default();
        let queue = Queue::default();
        queue.put(named("waits", &ran), Turn::Last);
        let mut turns = 0;
        loop {
            queue.put(named("woken", &ran), Turn::Next);
            turns += 1;
            if order(&ran, queue.take()) == ["waits"] {
                break;
            }
            assert!(turns <= MOST_IN_A_ROW, "it never ran");
        }
    }

    #[test]
    fn a_thread_that_is_not_a_worker_remembers_that_it_is_not_one() {
        assert!(super::own().is_none());
        assert!(super::own().is_none());
    }

    #[test]
    fn another_thread_takes_half_but_not_what_runs_next() {
        let ran = Arc::default();
        let queue = Queue::default();
        for name in ["a", "b", "c"] {
            queue.put(named(name, &ran), Turn::Last);
        }
        queue.put(named("next", &ran), Turn::Next);
        assert_eq!(order(&ran, queue.take_half()), ["a", "b"]);
        assert_eq!(order(&ran, queue.take_all()), ["next", "c"]);
    }
}
