//! What the servers have to hear about: up to where the messages of each partition are done.
//!
//! A note stays until the servers answered that they have it. They refuse notes in the middle of
//! sharing out the partitions again, so it is sent until they take it.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::lines::Partition;

/// The time between two attempts to tell the servers.
const PAUSE: Duration = Duration::from_millis(200);

/// How old a note can get before the program gets no new messages. What is done after it would come
/// again as well if the program crashed.
const LATE: Duration = Duration::from_secs(2);

/// A place in a partition: every message before `next` is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Done {
    pub(crate) partition: Partition,
    pub(crate) next: i64,
}

/// The notes that the servers do not have yet.
pub(super) struct Notes {
    open: BTreeMap<Partition, Note>,
    /// Since when the oldest of them waits.
    oldest: Option<Instant>,
    /// When notes were sent last, and how many answers are missing.
    sent: Option<Instant>,
    unanswered: usize,
}

struct Note {
    next: i64,
    /// Since when something is done that the servers do not know.
    since: Instant,
}

impl Notes {
    pub(super) const fn new() -> Notes {
        Notes {
            open: BTreeMap::new(),
            oldest: None,
            sent: None,
            unanswered: 0,
        }
    }

    /// Notes that every message before `done.next` is done.
    pub(super) fn add(&mut self, done: Done, now: Instant) {
        let Done { partition, next } = done;
        let note = self
            .open
            .entry(partition)
            .or_insert(Note { next, since: now });
        note.next = next;
        self.oldest.get_or_insert(now);
    }

    /// Whether the servers have every note.
    pub(super) fn are_told(&self) -> bool {
        self.open.is_empty()
    }

    /// Whether the servers have every note about these partitions.
    pub(super) fn are_told_of(&self, partitions: &[Partition]) -> bool {
        !partitions.iter().any(|one| self.open.contains_key(one))
    }

    /// Whether the servers have not heard for so long that no new messages should begin.
    pub(super) fn are_late(&self, now: Instant) -> bool {
        self.waiting(now) > LATE
    }

    /// How long the oldest note waits.
    pub(super) fn waiting(&self, now: Instant) -> Duration {
        self.oldest
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
    }

    /// Finds the oldest note again after some went.
    fn look_for_oldest(&mut self) {
        self.oldest = self.open.values().map(|note| note.since).min();
    }

    /// The notes to send now, if it is time.
    pub(super) fn send(&mut self, now: Instant) -> Vec<Done> {
        let is_early = |sent: Instant| now.saturating_duration_since(sent) < PAUSE;
        if self.unanswered > 0 || self.sent.is_some_and(is_early) {
            return Vec::new();
        }
        let notes = self.open.iter().map(|(partition, note)| Done {
            partition: partition.clone(),
            next: note.next,
        });
        let notes: Vec<Done> = notes.collect();
        if !notes.is_empty() {
            self.sent = Some(now);
            self.unanswered = 1;
        }
        notes
    }

    /// Notes the answer of the servers, with what they have now. It is empty if they refused.
    pub(super) fn answered(&mut self, told: &[Done]) {
        self.unanswered = 0;
        for Done { partition, next } in told {
            let Some(note) = self.open.get_mut(partition) else {
                continue;
            };
            if note.next <= *next {
                self.open.remove(partition);
            } else if let Some(sent) = self.sent {
                // The rest was done after the notes were sent.
                note.since = sent;
            }
        }
        self.look_for_oldest();
    }

    /// Forgets notes about partitions that belong to another member now.
    pub(super) fn forget(&mut self, partitions: &[Partition]) {
        self.open
            .retain(|partition, _| !partitions.contains(partition));
        self.look_for_oldest();
    }

    /// Forgets notes about topics, whose ends another member notes from now on.
    pub(super) fn forget_topics(&mut self, topics: &[Arc<str>]) {
        self.open
            .retain(|partition, _| !topics.contains(&partition.topic));
        self.look_for_oldest();
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Done, LATE, Notes, PAUSE};
    use crate::member::Partition;

    fn done(number: i32, next: i64) -> Done {
        let partition = Partition {
            topic: "a".into(),
            number,
        };
        Done { partition, next }
    }

    // [PRG-31]
    #[test]
    fn a_note_is_sent_until_the_servers_have_it() {
        let start = Instant::now();
        let mut notes = Notes::new();
        notes.add(done(0, 5), start);
        assert_eq!(notes.send(start), [done(0, 5)]);
        // One answer is waited for at a time.
        assert_eq!(notes.send(start + PAUSE), []);
        notes.answered(&[]);
        assert_eq!(notes.send(start), []);
        assert_eq!(notes.send(start + PAUSE), [done(0, 5)]);
        notes.answered(&[done(0, 5)]);
        assert!(notes.are_told());
    }

    // [PRG-31]
    #[test]
    fn what_is_done_while_the_servers_hear_is_told_later() {
        let start = Instant::now();
        let mut notes = Notes::new();
        notes.add(done(0, 5), start);
        notes.add(done(1, 2), start);
        assert_eq!(notes.send(start), [done(0, 5), done(1, 2)]);
        notes.add(done(0, 6), start);
        notes.answered(&[done(0, 5), done(1, 2)]);
        assert!(!notes.are_told_of(&[done(0, 0).partition]));
        assert!(notes.are_told_of(&[done(1, 0).partition]));
        assert_eq!(notes.send(start + PAUSE), [done(0, 6)]);
        notes.forget(&[done(0, 0).partition]);
        assert!(notes.are_told());
    }

    // [PRG-31]
    #[test]
    fn notes_are_late_when_the_oldest_waited_too_long() {
        let start = Instant::now();
        let mut notes = Notes::new();
        notes.add(done(0, 5), start);
        notes.add(done(0, 6), start + LATE);
        assert!(!notes.are_late(start + LATE));
        let later = start + LATE + Duration::from_millis(1);
        assert!(notes.are_late(later));
        assert_eq!(notes.send(later), [done(0, 6)]);
        notes.answered(&[done(0, 6)]);
        assert!(!notes.are_late(later));
    }
}
