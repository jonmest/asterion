//! Collecting many messages of a member for one task (PRG-230).

use std::mem;
use std::sync::Arc;
use std::time::Instant;

use super::lines::{Asking, Ends, Next, Partition};
use super::queue::Queue;
use super::shared::{Phase, Shared, lock};
use crate::messages::Received;
use crate::problems::Problem;

/// How many bytes messages have together that are given at once, unless one alone has more.
const MOST_BYTES: usize = 16 << 20;

/// Messages of one partition, in their order.
pub(super) struct Part {
    pub(super) partition: Partition,
    pub(super) messages: Vec<Received>,
}

impl Part {
    fn ends(&self) -> Option<Ends> {
        let offset = |message: &Received| message.place.offset;
        Some(Ends {
            first: offset(self.messages.first()?),
            last: offset(self.messages.last()?),
        })
    }
}

/// What a task finds that looks for the first message of a line.
enum Look {
    Found(Partition, Received),
    /// This line has none. Another one can have some.
    Empty,
    /// No line has any.
    Nothing,
}

/// Messages that a task collects. They go back to their lines if it does not get them.
pub(super) struct Batch {
    shared: Arc<Shared>,
    parts: Vec<Part>,
    most: usize,
    count: usize,
    bytes: usize,
    was_tried: bool,
}

impl Batch {
    pub(super) const fn new(shared: Arc<Shared>, most: usize) -> Batch {
        Batch {
            shared,
            parts: Vec::new(),
            most,
            count: 0,
            bytes: 0,
            was_tried: false,
        }
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub(super) const fn is_full(&self) -> bool {
        self.count >= self.most || self.bytes >= MOST_BYTES
    }

    /// Whether one of the messages was tried before.
    pub(super) const fn was_tried(&self) -> bool {
        self.was_tried
    }

    /// Whether there is room for a message.
    fn takes(&self, message: &Received) -> bool {
        self.count == 0 || self.bytes.saturating_add(message.size()) <= MOST_BYTES
    }

    fn add(&mut self, message: &Received) {
        self.count += 1;
        self.bytes = self.bytes.saturating_add(message.size());
    }

    fn count_again(&mut self) {
        let messages = || self.parts.iter().flat_map(|part| &part.messages);
        (self.count, self.bytes) = (
            messages().count(),
            messages()
                .map(Received::size)
                .fold(0, usize::saturating_add),
        );
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        self.shared.put_back(mem::take(&mut self.parts));
    }
}

impl Shared {
    /// Puts messages back that no task got.
    pub(super) fn put_back(&self, parts: Vec<Part>) {
        if parts.is_empty() {
            return;
        }
        let mut state = lock(&self.state);
        for part in parts {
            state.lines.put_back(&part.partition, part.messages);
        }
        drop(state);
        self.came.notify_waiters();
    }

    /// Adds the messages to a batch that are there now, and takes those out whose partition goes to another
    /// member. The answer is when the first message may come that waits for its next try.
    pub(super) fn fill(&self, task: u64, batch: &mut Batch) -> Result<Option<Instant>, Problem> {
        self.fail_if_broken()?;
        let now = Instant::now();
        let mut state = lock(&self.state);
        if state.phase != Phase::Lives {
            drop(state);
            self.put_back(mem::take(&mut batch.parts));
            batch.count_again();
            return Ok(None);
        }
        if state.notes.are_late(now) {
            return Ok(None);
        }
        let count = batch.parts.len();
        batch.parts.retain(|part| {
            let is_ours = state.lines.is_ours(&part.partition);
            if !is_ours {
                state.lines.leave(&part.partition);
            }
            is_ours
        });
        drop(state);
        if batch.parts.len() < count {
            batch.count_again();
            self.came.notify_waiters();
        }
        let mut parts = mem::take(&mut batch.parts);
        for part in &mut parts {
            self.add_to(part, batch);
        }
        batch.parts = parts;
        while !batch.is_full() {
            let asking = Asking { task, now };
            let (partition, message) = match self.look_for_first(asking) {
                Look::Nothing => break,
                Look::Empty => continue,
                Look::Found(partition, message) => (partition, message),
            };
            if !batch.takes(&message) {
                // It is the first one of the next batch.
                lock(&self.state).lines.put_back(&partition, vec![message]);
                break;
            }
            let tries = lock(&self.state)
                .lines
                .tries(&partition, message.place.offset);
            batch.was_tried |= tries > 0;
            batch.add(&message);
            let mut part = Part {
                partition,
                messages: vec![message],
            };
            self.add_to(&mut part, batch);
            batch.parts.push(part);
        }
        Ok(lock(&self.state).lines.next_try())
    }

    /// Takes the first message of a line for a batch.
    fn look_for_first(&self, asking: Asking) -> Look {
        let offset = |message: &Received| message.place.offset;
        let has_some = |queue: &Arc<Queue>| queue.has_some();
        let next = lock(&self.state).lines.take(asking, has_some, offset);
        match next {
            None => Look::Nothing,
            Some(Next::Message(message)) => Look::Found(message.place.partition(), message),
            Some(Next::Line(partition, queue)) => {
                if let Some(message) = queue.next(self) {
                    return Look::Found(partition, message);
                }
                lock(&self.state).lines.leave(&partition);
                Look::Empty
            }
        }
    }

    /// Adds the messages of a line that come after its first ones, for which there is room.
    fn add_to(&self, part: &mut Part, batch: &mut Batch) {
        while !batch.is_full() {
            let next = lock(&self.state).lines.more(&part.partition);
            let found = match next {
                Some(Next::Message(message)) => Some(message),
                Some(Next::Line(_, queue)) if Queue::has_some(&queue) => queue.next(self),
                Some(Next::Line(..)) | None => None,
            };
            let Some(message) = found else {
                return;
            };
            if !batch.takes(&message) {
                let mut state = lock(&self.state);
                state
                    .lines
                    .leave_for_later(&part.partition, message, Instant::now());
                // Nothing more fits.
                batch.bytes = MOST_BYTES;
                return;
            }
            batch.add(&message);
            part.messages.push(message);
        }
    }

    /// Gives a batch to the program, and says how often the message was tried that was tried most.
    pub(super) fn give(&self, batch: &mut Batch) -> (Vec<Part>, u32) {
        let parts = mem::take(&mut batch.parts);
        let now = Instant::now();
        let mut state = lock(&self.state);
        let tries = parts.iter().map(|part| {
            let ends = part.ends();
            ends.map_or(0, |ends| state.lines.give(&part.partition, ends, now))
        });
        let tries = tries.max().unwrap_or(0);
        drop(state);
        (parts, tries)
    }
}
