//! The partitions of a member: one line of messages for each, of which at most one is in work, so the
//! order within a partition is kept.
//!
//! A message whose function has to be tried again goes back to the head of its line and waits there, so
//! nothing of its partition overtakes it, and the task that had it is free for other partitions.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Bound;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// One of the partitions of a topic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Partition {
    pub(crate) topic: Arc<str>,
    pub(crate) number: i32,
}

/// Such as `orders/3`.
impl fmt::Display for Partition {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.topic, self.number)
    }
}

/// The lines of a member. `Q` leads to the messages of a partition that wait, and `M` is a message.
pub(crate) struct Lines<Q, M> {
    lines: BTreeMap<Partition, Line<Q, M>>,
    /// The partition that gave the last message, so that the next one is asked first.
    last: Option<Partition>,
}

struct Line<Q, M> {
    /// It is there while the partition belongs to the member.
    waiting: Option<Q>,
    /// A message that comes before those that wait.
    back: Option<Back<M>>,
    in_work: Option<InWork>,
    trouble: Option<Trouble>,
    /// Whether nothing is read ahead, because the line stands still.
    rests: bool,
}

/// A message that goes to the program again.
struct Back<M> {
    message: M,
    /// It waits until then.
    from: Instant,
}

/// The message of a line that the program works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InWork {
    pub(crate) offset: i64,
    /// The task that got it, or 0 outside of every task.
    pub(crate) task: u64,
    pub(crate) since: Instant,
    /// Whether the partition has belonged to the member since the message came. If not, another
    /// member gets the message as well, and only that one says that it is done.
    pub(crate) is_ours: bool,
}

/// Partitions that begin and end to rest.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Rest {
    pub(crate) begin: Vec<Partition>,
    pub(crate) end: Vec<Partition>,
}

/// The offset of a message that a task looks for, until it is found.
const LOOKING: i64 = -1;

/// A message that was tried and has to be tried again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Trouble {
    pub(crate) offset: i64,
    pub(crate) tries: u32,
    pub(crate) since: Instant,
}

/// What a task gets of a line.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Next<Q, M> {
    /// A message that comes again.
    Message(M),
    /// The line of this partition, whose first message has to be looked for in `Q`. It gives nothing
    /// else until `begin` or `leave` says what was found.
    Line(Partition, Q),
}

/// Who asks for a message, and when.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asking {
    pub(crate) task: u64,
    pub(crate) now: Instant,
}

impl<Q: Clone, M> Lines<Q, M> {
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
            in_work: None,
            trouble: None,
            rests: false,
        });
        line.waiting = Some(waiting);
        line.rests = false;
    }

    /// Takes a line of which no message is in work or waits to be tried again. `has_some` is whether
    /// messages can wait, and `offset` the number of a message.
    ///
    /// Looking for the message can take long, because it is copied then. So that happens without the
    /// lock of the lines, and the line counts as in work meanwhile.
    pub(crate) fn take(
        &mut self,
        asking: Asking,
        has_some: impl Fn(&Q) -> bool,
        offset: impl Fn(&M) -> i64,
    ) -> Option<Next<Q, M>> {
        let (after, until) = match self.last.take() {
            Some(last) => (Bound::Excluded(last.clone()), Bound::Included(last)),
            None => (Bound::Unbounded, Bound::Unbounded),
        };
        let mut found = None;
        for range in [(after, Bound::Unbounded), (Bound::Unbounded, until)] {
            let mut lines = self.lines.range_mut(range);
            found = lines.find_map(|(partition, line)| {
                let next = line.next(partition, asking.now, &has_some)?;
                line.in_work = Some(InWork {
                    offset: match &next {
                        Next::Message(message) => offset(message),
                        Next::Line(..) => LOOKING,
                    },
                    task: asking.task,
                    since: asking.now,
                    is_ours: true,
                });
                Some((partition.clone(), next))
            });
            if found.is_some() {
                break;
            }
        }
        let (partition, next) = found?;
        self.last = Some(partition);
        Some(next)
    }

    /// The first message of a line was found, with this offset. The answer is whether the program gets
    /// it: the partition can be on its way to another member by now.
    pub(crate) fn begin(&mut self, partition: &Partition, offset: i64) -> bool {
        let Some(line) = self.lines.get_mut(partition) else {
            return false;
        };
        let is_ours = line.waiting.is_some();
        match &mut line.in_work {
            Some(work) if is_ours && work.is_ours => {
                work.offset = offset;
                true
            }
            _ => {
                self.leave(partition);
                false
            }
        }
    }

    /// No message was found in a line.
    pub(crate) fn leave(&mut self, partition: &Partition) {
        if let Some(line) = self.lines.get_mut(partition) {
            line.in_work = None;
        }
        self.tidy(partition);
    }

    /// When the first message that waits to be tried again may come.
    pub(crate) fn next_try(&self) -> Option<Instant> {
        let free = self.lines.values().filter(|line| line.in_work.is_none());
        let backs = free.filter_map(|line| line.back.as_ref());
        backs.map(|back| back.from).min()
    }

    /// Puts a message back that the program never got.
    pub(crate) fn put_back(&mut self, partition: &Partition, message: M) {
        let Some(line) = self.lines.get_mut(partition) else {
            return;
        };
        if let Some(work) = line.in_work.take()
            && line.keeps(work)
        {
            let from = work.since;
            line.back = Some(Back { message, from });
        }
        self.tidy(partition);
    }

    /// Ends the work on the message with this offset, which comes again at `from`, before every other
    /// one of its partition. If the partition goes to another member, that one gets it.
    pub(crate) fn again(&mut self, partition: &Partition, offset: i64, message: M, from: Instant) {
        let Some(line) = self.lines.get_mut(partition) else {
            return;
        };
        let work = line.in_work.take_if(|work| work.offset == offset);
        if let Some(work) = work
            && line.keeps(work)
        {
            let before = line.trouble.filter(|trouble| trouble.offset == offset);
            line.trouble = Some(Trouble {
                offset,
                tries: before.map_or(0, |trouble| trouble.tries).saturating_add(1),
                since: before.map_or(work.since, |trouble| trouble.since),
            });
            line.back = Some(Back { message, from });
        }
        self.tidy(partition);
    }

    /// Ends the work on the message with this offset. The answer is whether to tell the servers that
    /// it is done.
    pub(crate) fn end(&mut self, partition: &Partition, offset: i64) -> bool {
        let Some(line) = self.lines.get_mut(partition) else {
            return false;
        };
        let work = line.in_work.take_if(|work| work.offset == offset);
        if work.is_some() {
            line.trouble = None;
        }
        self.tidy(partition);
        work.is_some_and(|work| work.is_ours)
    }

    /// Gives no more messages of partitions that are about to go to another member. The one that is in
    /// work can still end.
    pub(crate) fn close(&mut self, partitions: &[Partition]) {
        for partition in partitions {
            if let Some(line) = self.lines.get_mut(partition) {
                line.waiting = None;
                line.back = None;
                line.trouble = None;
            }
            self.tidy(partition);
        }
    }

    /// Leaves the messages of partitions that are in work to another member. If one comes back, its
    /// next message waits until this one has ended.
    pub(crate) fn let_go(&mut self, partitions: &[Partition]) {
        for partition in partitions {
            let line = self.lines.get_mut(partition);
            if let Some(work) = line.and_then(|line| line.in_work.as_mut()) {
                work.is_ours = false;
            }
        }
    }

    /// What the program works on.
    pub(crate) fn in_work(&self) -> impl Iterator<Item = (&Partition, InWork)> {
        let lines = self.lines.iter();
        let works = lines.filter_map(|(partition, line)| Some((partition, line.in_work?)));
        works.filter(|(_, work)| work.offset != LOOKING)
    }

    /// The partitions of the member of which nothing should be read ahead any more, because they stand
    /// still for `still`: their first message is in work for so long, or is tried again no sooner. And
    /// those that go on after that. Each is in the answer once. Without a time, no more begin to rest.
    pub(crate) fn changes_of_rest(&mut self, still: Option<Duration>, now: Instant) -> Rest {
        let mut changes = Rest::default();
        for (partition, line) in &mut self.lines {
            if line.waiting.is_none() {
                continue;
            }
            let is_long = still.is_some_and(|still| {
                let work = line
                    .in_work
                    .map(|work| now.saturating_duration_since(work.since));
                let back = line.back.as_ref();
                let wait = back.map(|back| back.from.saturating_duration_since(now));
                work.or(wait).is_some_and(|time| time >= still)
            });
            let stands_still = line.in_work.is_some() || line.back.is_some();
            if is_long && !line.rests {
                changes.begin.push(partition.clone());
            } else if !stands_still && line.rests {
                changes.end.push(partition.clone());
            } else {
                continue;
            }
            line.rests = !line.rests;
        }
        changes
    }

    /// What has to be tried again.
    pub(crate) fn troubles(&self) -> impl Iterator<Item = (&Partition, Trouble)> {
        let lines = self.lines.iter();
        lines.filter_map(|(partition, line)| Some((partition, line.trouble?)))
    }

    /// The task that works on a message of this partition, or 0.
    pub(crate) fn worker(&self, partition: &Partition) -> u64 {
        let work = self.lines.get(partition).and_then(|line| line.in_work);
        work.map_or(0, |work| work.task)
    }

    /// Whether a message of one of these partitions is in work.
    pub(crate) fn is_working_on(&self, partitions: &[Partition]) -> bool {
        let mut lines = partitions.iter().filter_map(|name| self.lines.get(name));
        lines.any(|line| line.in_work.is_some())
    }

    /// The partitions that belong to the member.
    pub(crate) fn partitions(&self) -> impl Iterator<Item = &Partition> {
        let lines = self.lines.iter();
        let ours = lines.filter(|(_, line)| line.waiting.is_some());
        ours.map(|(partition, _)| partition)
    }

    /// Forgets a line of which nothing is left.
    fn tidy(&mut self, partition: &Partition) {
        let line = self.lines.get(partition);
        if line.is_some_and(|line| line.waiting.is_none() && line.in_work.is_none()) {
            self.lines.remove(partition);
        }
    }
}

impl<Q: Clone, M> Line<Q, M> {
    /// What the line gives next, if no message of it is in work and none waits to be tried again.
    fn next(
        &mut self,
        partition: &Partition,
        now: Instant,
        has_some: &impl Fn(&Q) -> bool,
    ) -> Option<Next<Q, M>> {
        if self.in_work.is_some() {
            return None;
        }
        if self.back.is_some() {
            let back = self.back.take_if(|back| back.from <= now);
            return back.map(|back| Next::Message(back.message));
        }
        let waiting = self.waiting.as_ref().filter(|waiting| has_some(waiting))?;
        Some(Next::Line(partition.clone(), waiting.clone()))
    }
}

impl<Q, M> Line<Q, M> {
    /// Whether a message that was in work comes again to this member.
    fn keeps(&self, work: InWork) -> bool {
        work.is_ours && self.waiting.is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use super::{Asking, Lines, Next, Partition, Rest};

    type Waiting = Rc<RefCell<VecDeque<i64>>>;

    fn partition(number: i32) -> Partition {
        Partition {
            topic: "a".into(),
            number,
        }
    }

    fn waiting<const N: usize>(offsets: [i64; N]) -> Waiting {
        Rc::new(RefCell::new(offsets.into()))
    }

    fn take_at(lines: &mut Lines<Waiting, i64>, now: Instant) -> Option<i64> {
        let asking = Asking { task: 1, now };
        let has_some = |waiting: &Waiting| !waiting.borrow().is_empty();
        match lines.take(asking, has_some, |offset| *offset)? {
            Next::Message(offset) => Some(offset),
            Next::Line(partition, waiting) => {
                let offset = waiting.borrow_mut().pop_front()?;
                assert!(lines.begin(&partition, offset));
                Some(offset)
            }
        }
    }

    fn take(lines: &mut Lines<Waiting, i64>) -> Option<i64> {
        take_at(lines, Instant::now())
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
        assert_eq!(lines.troubles().count(), 0);
    }

    // [PRG-31]
    #[test]
    fn a_message_can_end_while_its_partition_goes() {
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5, 6]));
        assert_eq!(take(&mut lines), Some(5));
        lines.close(&[partition(0)]);
        assert!(lines.is_working_on(&[partition(0)]));
        assert!(lines.end(&partition(0), 5));
        assert!(!lines.is_working_on(&[partition(0)]));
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

    // [PRG-132]
    #[test]
    fn a_message_that_is_tried_again_waits_at_the_head_of_its_partition() {
        let start = Instant::now();
        let later = start + Duration::from_secs(5);
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5, 6]));
        lines.open(partition(1), waiting([50, 51]));
        assert_eq!(take_at(&mut lines, start), Some(5));
        lines.again(&partition(0), 5, 5, later);
        // The other partition goes on, and nothing overtakes the message in its own.
        assert_eq!(take_at(&mut lines, start), Some(50));
        assert!(lines.end(&partition(1), 50));
        assert_eq!(take_at(&mut lines, start), Some(51));
        assert_eq!(take_at(&mut lines, start), None);
        assert_eq!(lines.next_try(), Some(later));
        assert_eq!(take_at(&mut lines, later), Some(5));
        assert_eq!(lines.next_try(), None);
        assert!(lines.end(&partition(0), 5));
        assert_eq!(take_at(&mut lines, later), Some(6));
    }

    // [PRG-132]
    #[test]
    fn a_message_counts_its_tries_until_it_is_done() {
        let start = Instant::now();
        let later = start + Duration::from_secs(5);
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5, 6]));
        for now in [start, later] {
            assert_eq!(take_at(&mut lines, now), Some(5));
            lines.again(&partition(0), 5, 5, now);
        }
        let troubles: Vec<_> = lines.troubles().map(|(_, found)| found).collect();
        assert!(matches!(&troubles[..], [found] if (found.tries, found.since) == (2, start)));
        assert_eq!(take_at(&mut lines, later), Some(5));
        assert!(lines.end(&partition(0), 5));
        assert_eq!(lines.troubles().count(), 0);
    }

    // [PRG-132]
    #[test]
    fn a_message_that_waits_for_a_try_goes_with_its_partition_at_once() {
        let now = Instant::now();
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5]));
        lines.open(partition(1), waiting([50]));
        assert_eq!((take(&mut lines), take(&mut lines)), (Some(5), Some(50)));
        lines.again(&partition(0), 5, 5, now + Duration::from_secs(9));
        lines.close(&[partition(0), partition(1)]);
        assert!(!lines.is_working_on(&[partition(0)]));
        // One that ends like that after its partition was asked for is not kept either.
        lines.again(&partition(1), 50, 50, now);
        assert!(!lines.is_working_on(&[partition(1)]));
        assert_eq!((lines.next_try(), take(&mut lines)), (None, None));
    }

    // [PRG-31]
    #[test]
    fn a_message_that_is_found_while_its_partition_goes_is_left_to_the_other_member() {
        let asking = Asking {
            task: 1,
            now: Instant::now(),
        };
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5]));
        let look = |lines: &mut Lines<Waiting, i64>| lines.take(asking, |_| true, |offset| *offset);
        assert!(matches!(look(&mut lines), Some(Next::Line(..))));
        // Nobody else looks there, and nothing is in work yet that somebody should hear of.
        assert!(look(&mut lines).is_none());
        assert_eq!(lines.in_work().count(), 0);
        lines.close(&[partition(0)]);
        assert!(lines.is_working_on(&[partition(0)]));
        assert!(!lines.begin(&partition(0), 5));
        assert!(!lines.is_working_on(&[partition(0)]));

        // A line in which nothing was found is looked at again.
        lines.open(partition(1), waiting([]));
        assert!(look(&mut lines).is_some());
        lines.leave(&partition(1));
        assert!(look(&mut lines).is_some());
    }

    // [PRG-134]
    #[test]
    fn nothing_is_read_ahead_for_a_partition_that_stands_still() {
        let start = Instant::now();
        let long = Duration::from_secs(5);
        let mut lines = Lines::new();
        lines.open(partition(0), waiting([5, 6]));
        lines.open(partition(1), waiting([50, 51]));
        assert_eq!(take_at(&mut lines, start), Some(5));
        assert_eq!(lines.changes_of_rest(Some(long), start), Rest::default());
        let later = start + long;
        assert_eq!(lines.changes_of_rest(None, later), Rest::default());
        let begins = Rest {
            begin: vec![partition(0)],
            end: Vec::new(),
        };
        assert_eq!(lines.changes_of_rest(Some(long), later), begins);
        assert_eq!(lines.changes_of_rest(None, later), Rest::default());
        lines.end(&partition(0), 5);
        let ends = Rest {
            begin: Vec::new(),
            end: vec![partition(0)],
        };
        assert_eq!(lines.changes_of_rest(None, later), ends);

        // The same for one that is tried again much later.
        assert_eq!(take_at(&mut lines, start), Some(50));
        lines.again(&partition(1), 50, 50, start + long * 2);
        let changes = lines.changes_of_rest(Some(long), start);
        assert_eq!(changes.begin, [partition(1)]);
    }
}
