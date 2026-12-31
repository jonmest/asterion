//! Which part of some work is next, if parts need what others make.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

/// The parts that nobody has taken yet, of which some wait for others.
pub(super) struct Queue<Part> {
    left: Mutex<Left<Part>>,
    has_changed: Condvar,
    /// The parts that need each part.
    users: Vec<Vec<usize>>,
    /// How many parts wait for each part one after the other. The longest such line begins first.
    heights: Vec<usize>,
}

struct Left<Part> {
    parts: Vec<Option<Part>>,
    /// How many of them nobody has taken.
    count: usize,
    /// For how many others each part waits.
    waiting: Vec<usize>,
    /// Those that wait for none, by their heights. Of two like that, the first one is taken first.
    ready: BinaryHeap<(usize, Reverse<usize>)>,
}

impl<Part> Queue<Part> {
    pub(super) fn new(parts: Vec<Part>, needs: &[Vec<usize>]) -> Self {
        let mut users = vec![Vec::new(); parts.len()];
        let mut heights = vec![0; parts.len()];
        let mut waiting = vec![0; parts.len()];
        for (position, needs) in needs.iter().enumerate().take(parts.len()).rev() {
            let height = heights.get(position).copied().unwrap_or_default();
            // A part that waited for itself or a later one would wait forever.
            let earlier = needs.iter().filter(|need| **need < position);
            for need in earlier {
                if let (Some(users), Some(needed), Some(waiting)) = (
                    users.get_mut(*need),
                    heights.get_mut(*need),
                    waiting.get_mut(position),
                ) {
                    users.push(position);
                    *needed = (height + 1).max(*needed);
                    *waiting += 1;
                }
            }
        }
        let ready = waiting.iter().zip(&heights).enumerate();
        let ready = ready.filter(|(_, (waiting, _))| **waiting == 0);
        Self {
            left: Mutex::new(Left {
                count: parts.len(),
                parts: parts.into_iter().map(Some).collect(),
                ready: ready
                    .map(|(position, (_, height))| (*height, Reverse(position)))
                    .collect(),
                waiting,
            }),
            has_changed: Condvar::new(),
            users,
            heights,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Left<Part>> {
        self.left.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next part, once there is one that waits for none. `None` if all are taken.
    pub(super) fn next(&self) -> Option<(usize, Part)> {
        let mut left = self.lock();
        while left.count > 0 {
            let Some((_, Reverse(position))) = left.ready.pop() else {
                let changed = self.has_changed.wait(left);
                left = changed.unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            let part = left.parts.get_mut(position).and_then(Option::take);
            left.count -= 1;
            if left.count == 0 {
                self.has_changed.notify_all();
            }
            return part.map(|part| (position, part));
        }
        None
    }

    /// Watches over the part that this thread works on.
    pub(super) fn running(&self) -> Running<'_, Part> {
        Running { queue: self }
    }

    /// Lets the parts begin that waited only for this one.
    pub(super) fn finished(&self, position: usize) {
        let mut left = self.lock();
        for user in self.users.get(position).into_iter().flatten() {
            let Some(waiting) = left.waiting.get_mut(*user) else {
                continue;
            };
            *waiting -= 1;
            if *waiting == 0 {
                let height = self.heights.get(*user).copied().unwrap_or_default();
                left.ready.push((height, Reverse(*user)));
                self.has_changed.notify_one();
            }
        }
    }
}

/// A part that a thread works on. If the thread crashes, no other one waits for the part.
pub(super) struct Running<'work, Part> {
    queue: &'work Queue<Part>,
}

impl<Part> Drop for Running<'_, Part> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.queue.lock().count = 0;
            self.queue.has_changed.notify_all();
        }
    }
}
