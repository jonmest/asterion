//! Threads that share the parts of some work.

use std::num::NonZeroUsize;
use std::panic;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::{self, Builder};

use crate::cores::queue::Queue;

/// The stack of a thread, in bytes: at least what the first thread of a program has on Linux, as the
/// same code runs in both, and deeply nested code needs a deep stack.
const STACK: usize = 16 << 20;

/// How many items a processor takes at once if each is little work.
const TOGETHER: usize = 32;

/// How many parts that need each other a thread is started for at least.
const FEW: usize = 8;

/// How many processors a step may use. What it gives never depends on that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cores(NonZeroUsize);

impl Cores {
    /// Everything happens on the thread that asks.
    pub const ONE: Self = Self(NonZeroUsize::MIN);

    /// So many of them.
    #[must_use]
    pub fn new(count: NonZeroUsize) -> Self {
        Self(count)
    }

    /// What `work` makes of each part, in the order of the parts. Each processor takes the next part
    /// when it is done with one. There are never more threads than parts, so whoever cuts the work
    /// makes each part worth more than starting a thread, which takes some 50 microseconds.
    pub fn map<Part: Send, Made: Send>(
        self,
        parts: Vec<Part>,
        work: impl Fn(Part) -> Made + Sync,
    ) -> Vec<Made> {
        let threads = self.0.get().min(parts.len());
        if threads <= 1 {
            return parts.into_iter().map(work).collect();
        }
        let left = Mutex::new(parts.into_iter().enumerate());
        let next = || {
            let mut left = left.lock().unwrap_or_else(PoisonError::into_inner);
            left.next()
        };
        let share = || {
            let mut made = Vec::new();
            while let Some((position, part)) = next() {
                made.push((position, work(part)));
            }
            made
        };
        let all = on_threads(threads, share).into_iter();
        let mut all: Vec<_> = all.flatten().collect();
        all.sort_unstable_by_key(|(position, _)| *position);
        all.into_iter().map(|(_, made)| made).collect()
    }

    /// Changes each item, for work that takes some microseconds for each: a processor takes many at once.
    pub fn each<Item: Send>(self, items: &mut [Item], change: impl Fn(&mut Item) + Sync) {
        let parts = items.chunks_mut(TOGETHER).collect();
        self.map(parts, |part: &mut [Item]| {
            for item in part {
                change(item);
            }
        });
    }

    /// What `work` makes of each part, in the order of the parts, where a part needs what was made of others.
    /// `needs` has their positions for each part, all of them before the part itself. `work` gets what is
    /// made so far. That can have more than what the part needs, and then depends on which thread was
    /// faster, so `work` may only ask for what the part needs, or what one of those needs.
    pub fn map_after<Part: Send, Made: Send + Sync>(
        self,
        parts: Vec<Part>,
        needs: &[Vec<usize>],
        work: impl Fn(Part, Finished<'_, Made>) -> Made + Sync,
    ) -> Vec<Made> {
        let threads = self.0.get().min(parts.len().div_ceil(FEW));
        let made: Vec<OnceLock<Made>> = parts.iter().map(|_| OnceLock::new()).collect();
        let finish = |position: usize, part: Part| {
            if let Some(place) = made.get(position) {
                place.get_or_init(|| work(part, Finished { made: &made }));
            }
        };
        if threads <= 1 {
            for (position, part) in parts.into_iter().enumerate() {
                finish(position, part);
            }
        } else {
            let queue = Queue::new(parts, needs);
            let share = || {
                while let Some((position, part)) = queue.next() {
                    let running = queue.running();
                    finish(position, part);
                    drop(running);
                    queue.finished(position);
                }
            };
            on_threads(threads, share);
        }
        made.into_iter().filter_map(OnceLock::into_inner).collect()
    }

    /// What two pieces of work give, of which one can happen beside the other. With one processor,
    /// `here` is first.
    pub fn both<Here, Beside: Send>(
        self,
        here: impl FnOnce() -> Here,
        beside: impl Fn() -> Beside + Sync,
    ) -> (Here, Beside) {
        if self == Self::ONE {
            return (here(), beside());
        }
        thread::scope(|scope| {
            let builder = Builder::new().stack_size(STACK);
            let other = builder.spawn_scoped(scope, &beside);
            let here = here();
            let Ok(other) = other else {
                return (here, beside());
            };
            match other.join() {
                Ok(made) => (here, made),
                Err(crash) => panic::resume_unwind(crash),
            }
        })
    }
}

/// Runs `share` on so many threads, of which this one is the first.
fn on_threads<Made: Send>(threads: usize, share: impl Fn() -> Made + Sync) -> Vec<Made> {
    thread::scope(|scope| {
        // Where the system allows no more threads, those that there are do the work.
        let start = |_| {
            let builder = Builder::new().stack_size(STACK);
            builder.spawn_scoped(scope, &share).ok()
        };
        let others: Vec<_> = (1..threads).map_while(start).collect();
        let mut all = vec![share()];
        for other in others {
            match other.join() {
                Ok(made) => all.push(made),
                // A crash stays one, with its own message.
                Err(crash) => panic::resume_unwind(crash),
            }
        }
        all
    })
}

/// What was made so far of the parts of [`Cores::map_after`].
pub struct Finished<'work, Made> {
    made: &'work [OnceLock<Made>],
}

impl<'work, Made> Finished<'work, Made> {
    /// What was made of the part at a position.
    #[must_use]
    pub fn get(&self, position: usize) -> Option<&'work Made> {
        self.made.get(position)?.get()
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::thread;
    use std::time::Duration;

    use super::{Cores, Finished};

    // [ARC-25]
    #[test]
    fn what_is_made_has_the_order_of_the_parts() {
        let parts: Vec<u64> = (0..40).collect();
        let wanted: Vec<_> = parts.iter().map(|part| part * part).collect();
        for count in [1, 2, 7, 100] {
            let cores = Cores::new(NonZeroUsize::new(count).unwrap());
            let made = cores.map(parts.clone(), |part| {
                // The first parts are done last.
                thread::sleep(Duration::from_micros(400 - 10 * part));
                part * part
            });
            assert_eq!(made, wanted, "{count}");
        }
    }

    // [ARC-25]
    #[test]
    fn items_can_be_changed_where_they_are() {
        let mut numbers: Vec<u32> = (0..100).collect();
        let cores = Cores::new(NonZeroUsize::new(4).unwrap());
        cores.each(&mut numbers, |number| *number += 1);
        assert_eq!(numbers, (1..101).collect::<Vec<_>>());
    }

    // [ARC-25]
    #[test]
    fn a_part_begins_when_those_that_it_needs_are_done() {
        // Each needs the one at half of its position and the one before the last.
        let needs: Vec<Vec<usize>> = (0..200)
            .map(|position: usize| match position {
                0 | 1 => Vec::new(),
                _ => vec![position / 2, position - 2],
            })
            .collect();
        let work = |position: u64, done: Finished<'_, u64>| {
            thread::sleep(Duration::from_micros(position * 7 % 50));
            let needs = needs[usize::try_from(position).unwrap()].iter();
            needs
                .map(|need| done.get(*need).unwrap() % 1000)
                .sum::<u64>()
                + position
        };
        let one = Cores::ONE.map_after((0..200).collect(), &needs, work);
        assert_eq!(one.len(), 200);
        for count in [2, 5, 40] {
            let many = Cores::new(NonZeroUsize::new(count).unwrap());
            assert_eq!(many.map_after((0..200).collect(), &needs, work), one);
        }
    }

    // [ARC-20]
    #[test]
    fn a_crash_ends_the_others_as_well() {
        let needs: Vec<Vec<usize>> = (0..100).map(|position| (0..position).collect()).collect();
        let crash = || {
            let many = Cores::new(NonZeroUsize::new(4).unwrap());
            many.map_after((0..100).collect(), &needs, |part: usize, _| {
                assert!(part < 10, "the part {part}");
            })
        };
        let crashed = thread::scope(|scope| scope.spawn(crash).join());
        assert!(crashed.is_err());
    }

    // [ARC-25]
    #[test]
    fn two_pieces_of_work_can_be_beside_each_other() {
        let id = || thread::current().id();
        assert_eq!(Cores::ONE.both(id, id), (id(), id()));
        let cores = Cores::new(NonZeroUsize::new(2).unwrap());
        let (here, beside) = cores.both(id, id);
        assert_eq!(here, id());
        assert_ne!(beside, id());
    }

    // [ARC-25]
    #[test]
    fn one_part_or_none_needs_no_thread() {
        let cores = Cores::new(NonZeroUsize::new(4).unwrap());
        let here = thread::current().id();
        assert_eq!(cores.map(vec![()], |()| thread::current().id()), [here]);
        assert_eq!(
            Cores::ONE.map(vec![(); 3], |()| thread::current().id()),
            [here; 3]
        );
        assert_eq!(cores.map(Vec::<()>::new(), |()| 0), Vec::<i32>::new());
    }
}
