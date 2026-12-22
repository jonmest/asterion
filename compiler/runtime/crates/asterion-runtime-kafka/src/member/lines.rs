//! The partitions of a member: one line of messages for each, of which at most one is being
//! handled, so the order within a partition is kept.

use std::collections::BTreeMap;
use std::ops::Bound;

/// One of the partitions of a topic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Partition {
    pub(crate) topic: String,
    pub(crate) number: i32,
}

/// The lines of a member. `Q` holds the messages of a partition that wait, and `M` is a message.
pub(crate) struct Lines<Q, M> {
    lines: BTreeMap<Partition, Line<Q, M>>,
    /// The partition that gave the last message, so that the next one is asked first.
    last: Option<Partition>,
}

struct Line<Q, M> {
    /// It is there while the partition belongs to the member.
    waiting: Option<Q>,
    /// A message that the program never got, which comes before those that wait.
    back: Option<M>,
    /// The message that the program handles.
    handled: Option<Handled>,
}

struct Handled {
    offset: i64,
    /// Whether the partition has belonged to the member since the message came. If not, another
    /// member gets the message as well, and only that one says that it is done.
    is_ours: bool,
}

impl<Q, M> Lines<Q, M> {
    pub(crate) const fn new() -> Lines<Q, M> {
        Lines {
            lines: BTreeMap::new(),
            last: None,
        }
    }

    /// Begins the line of a partition that the member got.
    pub(crate) fn open(&mut self, partition: Partition, waiting: Q) {
        let line = self.lines.entry(partition).or_insert(Line {
            waiting: None,
            back: None,
            handled: None,
        });
        line.waiting = Some(waiting);
    }

    /// Takes the first message of a partition of which none is being handled. `ask` gives the next
    /// one that waits, and `offset` the number of a message.
    pub(crate) fn take(
        &mut self,
        mut ask: impl FnMut(&Q) -> Option<M>,
        offset: impl Fn(&M) -> i64,
    ) -> Option<M> {
        let (after, until) = match self.last.take() {
            Some(last) => (Bound::Excluded(last.clone()), Bound::Included(last)),
            None => (Bound::Unbounded, Bound::Unbounded),
        };
        let mut found = None;
        for range in [(after, Bound::Unbounded), (Bound::Unbounded, until)] {
            let mut lines = self.lines.range_mut(range);
            found = lines.find_map(|(partition, line)| {
                let message = line.next(&mut ask)?;
                line.handled = Some(Handled {
                    offset: offset(&message),
                    is_ours: true,
                });
                Some((partition.clone(), message))
            });
            if found.is_some() {
                break;
            }
        }
        let (partition, message) = found?;
        self.last = Some(partition);
        Some(message)
    }

    /// Puts a message back that the program never got.
    pub(crate) fn put_back(&mut self, partition: &Partition, message: M) {
        let Some(line) = self.lines.get_mut(partition) else {
            return;
        };
        if line.handled.take().is_some_and(|handled| handled.is_ours) {
            line.back = Some(message);
        }
        self.tidy(partition);
    }

    /// Ends the handling of the message with this offset. The answer is whether to tell the servers
    /// that it is done.
    pub(crate) fn end(&mut self, partition: &Partition, offset: i64) -> bool {
        let line = self.lines.get_mut(partition);
        let handled = line.and_then(|line| line.handled.take_if(|one| one.offset == offset));
        self.tidy(partition);
        handled.is_some_and(|handled| handled.is_ours)
    }

    /// Gives no more messages of partitions that are about to go to another member. The one that is
    /// being handled can still end.
    pub(crate) fn close(&mut self, partitions: &[Partition]) {
        for partition in partitions {
            if let Some(line) = self.lines.get_mut(partition) {
                line.waiting = None;
                line.back = None;
            }
            self.tidy(partition);
        }
    }

    /// Leaves the messages of partitions that are being handled to another member. If one comes
    /// back, its next message waits until this one has ended.
    pub(crate) fn let_go(&mut self, partitions: &[Partition]) {
        for partition in partitions {
            let line = self.lines.get_mut(partition);
            if let Some(handled) = line.and_then(|line| line.handled.as_mut()) {
                handled.is_ours = false;
            }
        }
    }

    /// Whether a message of one of these partitions is being handled.
    pub(crate) fn is_handling(&self, partitions: &[Partition]) -> bool {
        let mut lines = partitions.iter().filter_map(|name| self.lines.get(name));
        lines.any(|line| line.handled.is_some())
    }

    /// Forgets a line of which nothing is left.
    fn tidy(&mut self, partition: &Partition) {
        let line = self.lines.get(partition);
        if line.is_some_and(|line| line.waiting.is_none() && line.handled.is_none()) {
            self.lines.remove(partition);
        }
    }
}

impl<Q, M> Line<Q, M> {
    /// The message to give next, if none is being handled.
    fn next(&mut self, ask: &mut impl FnMut(&Q) -> Option<M>) -> Option<M> {
        if self.handled.is_some() {
            return None;
        }
        self.back
            .take()
            .or_else(|| self.waiting.as_ref().and_then(ask))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::{Lines, Partition};

    type Waiting = RefCell<VecDeque<i64>>;

    fn partition(number: i32) -> Partition {
        Partition {
            topic: "a".to_owned(),
            number,
        }
    }

    fn waiting<const N: usize>(offsets: [i64; N]) -> Waiting {
        RefCell::new(offsets.into())
    }

    fn take(lines: &mut Lines<Waiting, i64>) -> Option<i64> {
        lines.take(|waiting| waiting.borrow_mut().pop_front(), |offset| *offset)
    }

    // [PRG-31]
    #[test]
    fn a_partition_gives_its_next_message_when_the_last_one_ended() {
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5, 6]));
        lines.open(partition(1), waiting([50, 51]));
        assert_eq!(take(&mut lines), Some(5));
        assert_eq!(take(&mut lines), Some(50));
        assert_eq!(take(&mut lines), None);
        assert!(!lines.end(&partition(0), 9));
        assert!(lines.end(&partition(1), 50));
        assert_eq!(take(&mut lines), Some(51));
        assert!(lines.end(&partition(0), 5));
        assert_eq!(take(&mut lines), Some(6));
    }

    // [PRG-31]
    #[test]
    fn partitions_take_turns() {
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([0, 1]));
        lines.open(partition(1), waiting([10, 11]));
        let mut order = Vec::new();
        while let Some(offset) = take(&mut lines) {
            order.push(offset);
            lines.end(&partition(i32::from(offset >= 10)), offset);
        }
        assert_eq!(order, [0, 10, 1, 11]);
    }

    // [PRG-31]
    #[test]
    fn a_message_that_the_program_never_got_comes_again() {
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5, 6]));
        assert_eq!(take(&mut lines), Some(5));
        lines.put_back(&partition(0), 5);
        assert_eq!(take(&mut lines), Some(5));
    }

    // [PRG-31]
    #[test]
    fn a_message_can_end_while_its_partition_goes() {
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5, 6]));
        assert_eq!(take(&mut lines), Some(5));
        lines.close(&[partition(0)]);
        assert!(lines.is_handling(&[partition(0)]));
        assert!(lines.end(&partition(0), 5));
        assert!(!lines.is_handling(&[partition(0)]));
        assert_eq!(take(&mut lines), None);
    }

    // [PRG-31]
    #[test]
    fn a_partition_that_went_and_came_back_waits_for_the_message_that_is_still_handled() {
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5, 6]));
        assert_eq!(take(&mut lines), Some(5));
        lines.close(&[partition(0)]);
        lines.let_go(&[partition(0)]);
        // Another member was done with 5 and 6 meanwhile.
        lines.open(partition(0), waiting([7]));
        assert_eq!(take(&mut lines), None);
        assert!(!lines.end(&partition(0), 5), "the servers must not go back");
        assert_eq!(take(&mut lines), Some(7));
    }
}
