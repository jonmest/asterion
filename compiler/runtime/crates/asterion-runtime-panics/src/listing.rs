//! Which of the calls a panic lists (MODE-42). A long recursion has many times the same calls, so
//! rounds that repeat are listed once with a count, and of a list that is still long, the middle is
//! left out. The JavaScript target does the same (`trace` in `runtime.js`), so that both print the
//! same text.
//!
//! It has room for the calls that it lists and no more, and takes no memory while it grows: a
//! signal handler uses it, for a stack that can have millions of calls.

/// How many different calls a round that repeats can have.
const LONGEST_ROUND: usize = 8;

/// How many lines a list has at most, besides the one for the calls that it leaves out.
const LINES: usize = 60;

/// How many of these lines are the first ones, if calls are left out.
const FIRST: usize = 40;

/// How many of the last lines are kept while the list grows: enough to find three rounds.
const ROOM: usize = LINES + LONGEST_ROUND;

/// A line of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Line {
    /// The call at this place.
    Call(u32),
    /// The last calls before this line again.
    Again {
        /// How many calls.
        calls: usize,
        /// How many times.
        times: u64,
    },
    /// This many calls are left out.
    LeftOut(u64),
}

impl Line {
    /// How many calls the line stands for.
    fn calls(self) -> u64 {
        match self {
            Line::Call(_) => 1,
            Line::Again { calls, times } => {
                times.saturating_mul(u64::try_from(calls).unwrap_or(u64::MAX))
            }
            Line::LeftOut(calls) => calls,
        }
    }
}

/// Lines in a fixed amount of memory.
#[derive(Clone, Copy)]
struct Lines<const SIZE: usize> {
    lines: [Line; SIZE],
    count: usize,
}

impl<const SIZE: usize> Lines<SIZE> {
    const fn new() -> Self {
        Lines {
            lines: [Line::LeftOut(0); SIZE],
            count: 0,
        }
    }

    fn all(&self) -> &[Line] {
        self.lines.get(..self.count).unwrap_or_default()
    }

    /// Adds a line, unless it is full.
    fn push(&mut self, line: Line) {
        if let Some(place) = self.lines.get_mut(self.count) {
            *place = line;
            self.count += 1;
        }
    }

    /// Takes the first line out.
    fn take_first(&mut self) -> Option<Line> {
        let first = *self.all().first()?;
        self.lines.copy_within(1..self.count, 0);
        self.count -= 1;
        Some(first)
    }
}

/// The list of the calls, which grows from the innermost call on.
pub(crate) struct Listing {
    /// The first lines, which do not change any more.
    first: Lines<FIRST>,
    /// The lines after them, up to the last one.
    last: Lines<ROOM>,
    /// How many calls were between the two.
    left_out: u64,
    /// While the last line is an `Again`: how many calls of another round came after it.
    begun: Option<usize>,
}

impl Listing {
    /// A list without calls.
    pub(crate) const fn new() -> Self {
        Listing {
            first: Lines::new(),
            last: Lines::new(),
            left_out: 0,
            begun: None,
        }
    }

    /// Adds the call around the last one.
    pub(crate) fn add(&mut self, place: u32) {
        if self.goes_on(place) {
            return;
        }
        self.end_round();
        self.push(Line::Call(place));
        self.find_round();
    }

    /// Whether the call is the next one of the round that repeats.
    fn goes_on(&mut self, place: u32) -> bool {
        let count = self.last.count;
        let (Some(begun), Some(Line::Again { calls, times })) =
            (self.begun, self.last.all().last().copied())
        else {
            return false;
        };
        let next = (count - 1).checked_sub(calls).map(|start| start + begun);
        let next = next.and_then(|next| self.last.all().get(next));
        if next != Some(&Line::Call(place)) {
            return false;
        }
        self.begun = Some(begun + 1);
        if begun + 1 == calls {
            self.begun = Some(0);
            if let Some(line) = self.last.lines.get_mut(count - 1) {
                *line = Line::Again {
                    calls,
                    times: times + 1,
                };
            }
        }
        true
    }

    /// Ends the round that repeats: calls of a round that did not come to its end are lines again.
    fn end_round(&mut self) {
        let begun = self.begun.take().unwrap_or(0);
        let Some(Line::Again { calls, .. }) = self.last.all().last().copied() else {
            return;
        };
        let start = (self.last.count - 1).saturating_sub(calls);
        let round = self.last;
        for line in round.all().iter().skip(start).take(begun) {
            self.push(*line);
        }
    }

    fn push(&mut self, line: Line) {
        if self.last.count == ROOM {
            self.settle_one();
        }
        self.last.push(line);
    }

    /// Moves the first one of the last lines to the first lines, or leaves it out.
    fn settle_one(&mut self) {
        let Some(line) = self.last.take_first() else {
            return;
        };
        if self.first.count < FIRST {
            self.first.push(line);
        } else {
            self.left_out = self.left_out.saturating_add(line.calls());
        }
    }

    /// Replaces the last two of three equal rounds at the end by a line that says so.
    fn find_round(&mut self) {
        let all = self.last.all();
        let found = (1..=LONGEST_ROUND).find(|calls| {
            let mut rounds = all.rchunks_exact(*calls);
            let (Some(one), Some(two), Some(three)) = (rounds.next(), rounds.next(), rounds.next())
            else {
                return false;
            };
            let is_plain = |line: &Line| matches!(line, Line::Call(_));
            one == two && two == three && one.iter().all(is_plain)
        });
        if let Some(calls) = found {
            self.last.count -= 2 * calls;
            self.last.push(Line::Again { calls, times: 2 });
            self.begun = Some(0);
        }
    }

    /// The lines of the list, in their order.
    pub(crate) fn finish(&mut self) -> impl Iterator<Item = Line> {
        self.end_round();
        let is_long = self.left_out > 0 || self.first.count + self.last.count > LINES;
        while is_long && (self.first.count < FIRST || self.last.count > LINES - FIRST) {
            self.settle_one();
        }
        let left_out = (self.left_out > 0).then_some(Line::LeftOut(self.left_out));
        let (first, last) = (self.first.all().iter(), self.last.all().iter());
        first.copied().chain(left_out).chain(last.copied())
    }
}

#[cfg(test)]
mod tests {
    use super::{Line, Listing};

    fn list(places: impl IntoIterator<Item = u32>) -> Vec<Line> {
        let mut listing = Listing::new();
        for place in places {
            listing.add(place);
        }
        listing.finish().collect()
    }

    // [MODE-42]
    #[test]
    fn a_call_that_repeats_is_listed_once_with_a_count() {
        let again = |times| Line::Again { calls: 1, times };
        assert_eq!(list([1, 2, 2, 3]), [1, 2, 2, 3].map(Line::Call));
        let calls = [1].into_iter().chain([2; 1000]).chain([3]);
        let expected = [Line::Call(1), Line::Call(2), again(999), Line::Call(3)];
        assert_eq!(list(calls), expected);
    }

    // [MODE-42]
    #[test]
    fn a_round_of_calls_that_repeats_is_listed_once_and_its_rest_as_lines() {
        let calls = [1, 2, 3].repeat(5).into_iter().chain([1, 2, 9]);
        let mut expected = [1, 2, 3].map(Line::Call).to_vec();
        expected.push(Line::Again { calls: 3, times: 4 });
        expected.extend([1, 2, 9].map(Line::Call));
        assert_eq!(list(calls), expected);
    }

    // [MODE-42]
    #[test]
    fn the_middle_of_a_long_list_is_left_out() {
        assert_eq!(list(0..60).len(), 60);
        for count in [61, 70, 110, 1000] {
            let lines = list(0..count);
            assert_eq!(lines.len(), 61);
            assert_eq!(lines[39], Line::Call(39));
            assert_eq!(lines[40], Line::LeftOut(u64::from(count) - 60));
            assert_eq!(lines[41], Line::Call(count - 20));
            assert_eq!(lines[60], Line::Call(count - 1));
        }
    }
}
