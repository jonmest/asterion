//! A list that is cheap to copy. The walks over a function copy what they know at each branch, and most
//! of that is the same on both ways. So a copy shares the parts of the list, and a part is copied only
//! when one of the two changes it. The list of the parts is shared in the same way, because a function
//! with thousands of branches has thousands of parts.

use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

/// How many values a part has, and how many parts a group, except the last ones.
const PART: usize = 64;

/// How many values a whole group has.
const GROUP: usize = PART * PART;

type Part<T> = Rc<Vec<T>>;

/// A list whose copies share what did not change.
#[derive(Debug, Clone)]
pub struct Shared<T> {
    groups: Vec<Rc<Vec<Part<T>>>>,
    length: usize,
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Shared {
            groups: Vec::new(),
            length: 0,
        }
    }
}

impl<T: Clone + PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        self.length == other.length && self.differences(other).is_empty()
    }
}

impl<T: Clone + PartialEq> Shared<T> {
    /// How many values it has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.length
    }

    /// Whether it has no value.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// The value at a position.
    #[must_use]
    pub fn get(&self, position: usize) -> Option<&T> {
        self.part(position)?.get(position % PART)
    }

    /// The part with a position.
    fn part(&self, position: usize) -> Option<&Part<T>> {
        let group = self.groups.get(position / GROUP)?;
        group.get(position % GROUP / PART)
    }

    /// The same, to change it. Its group is not shared any more.
    fn part_mut(&mut self, position: usize) -> Option<&mut Part<T>> {
        let group = self.groups.get_mut(position / GROUP)?;
        Rc::make_mut(group).get_mut(position % GROUP / PART)
    }

    /// The value at a position, to change it. The part that it is in is not shared any more.
    pub fn get_mut(&mut self, position: usize) -> Option<&mut T> {
        // Without this, asking for a value that does not exist would copy the part.
        if position >= self.length {
            return None;
        }
        Rc::make_mut(self.part_mut(position)?).get_mut(position % PART)
    }

    /// Adds a value at the end.
    pub fn push(&mut self, value: T) {
        if self.length.is_multiple_of(PART) {
            self.push_part(Rc::new(Vec::with_capacity(PART)));
        }
        if let Some(last) = self.part_mut(self.length) {
            Rc::make_mut(last).push(value);
            self.length += 1;
        }
    }

    fn push_part(&mut self, part: Part<T>) {
        if self.length.is_multiple_of(GROUP) {
            self.groups.push(Rc::default());
        }
        if let Some(group) = self.groups.last_mut() {
            Rc::make_mut(group).push(part);
        }
    }

    /// Adds `value` until the list has `length` values. Its whole parts and groups are one that they share.
    pub fn grow(&mut self, length: usize, value: &T) {
        let mut whole = None;
        let mut whole_group = None;
        while self.length < length {
            if self.length.is_multiple_of(GROUP) && length - self.length >= GROUP {
                let part = whole.get_or_insert_with(|| Rc::new(vec![value.clone(); PART]));
                let group = whole_group.get_or_insert_with(|| Rc::new(vec![Rc::clone(part); PART]));
                self.groups.push(Rc::clone(group));
                self.length += GROUP;
            } else if self.length.is_multiple_of(PART) && length - self.length >= PART {
                let part = whole.get_or_insert_with(|| Rc::new(vec![value.clone(); PART]));
                self.push_part(Rc::clone(part));
                self.length += PART;
            } else {
                self.push(value.clone());
            }
        }
    }

    /// Takes the values at these positions from another list, and shares each part again that is then the
    /// same as in the other one.
    pub fn take_back(&mut self, positions: impl IntoIterator<Item = usize>, from: &Self) {
        let mut touched = BTreeSet::new();
        for position in positions {
            let value = from.get(position);
            if self.get(position) != value
                && let Some(value) = value
                && let Some(slot) = self.get_mut(position)
            {
                *slot = value.clone();
            }
            touched.insert(position / PART * PART);
        }
        for start in touched {
            self.share_part(start, from);
        }
    }

    /// Leaves out all values from `length` on, and shares the last part again if it is the same as in
    /// `from`.
    pub fn shorten(&mut self, length: usize, from: &Self) {
        if self.length <= length {
            return;
        }
        self.length = length;
        self.groups.truncate(length.div_ceil(GROUP));
        let parts = (length % GROUP).div_ceil(PART);
        if parts > 0
            && let Some(last) = self.groups.last_mut()
            && last.len() > parts
        {
            Rc::make_mut(last).truncate(parts);
        }
        let rest = length % PART;
        if rest > 0
            && self.part(length).is_some_and(|last| last.len() > rest)
            && let Some(last) = self.part_mut(length)
        {
            Rc::make_mut(last).truncate(rest);
        }
        self.share_part(length.saturating_sub(1), from);
    }

    /// Shares the part with a position, and its group, if they are the same as in the other list.
    fn share_part(&mut self, position: usize, from: &Self) {
        let (Some(own), Some(other)) = (self.part(position), from.part(position)) else {
            return;
        };
        if !Rc::ptr_eq(own, other) {
            if own != other {
                return;
            }
            let other = Rc::clone(other);
            if let Some(own) = self.part_mut(position) {
                *own = other;
            }
        }
        let number = position / GROUP;
        if let (Some(own), Some(other)) = (self.groups.get_mut(number), from.groups.get(number))
            && !Rc::ptr_eq(own, other)
            && own.len() == other.len()
            && own
                .iter()
                .zip(other.iter())
                .all(|(own, other)| Rc::ptr_eq(own, other))
        {
            *own = Rc::clone(other);
        }
    }

    /// The positions where two lists have different values, in their order. It does not look into what
    /// they share. A position that only one of them has counts as different.
    #[must_use]
    pub fn differences(&self, other: &Self) -> Vec<usize> {
        self.differences_before(self.length.max(other.length), other)
    }

    /// The same for the positions that both lists have.
    #[must_use]
    pub fn differences_in_both(&self, other: &Self) -> Vec<usize> {
        self.differences_before(self.length.min(other.length), other)
    }

    fn differences_before(&self, end: usize, other: &Self) -> Vec<usize> {
        let mut different = Vec::new();
        for number in 0..end.div_ceil(GROUP) {
            let (left, right) = (self.groups.get(number), other.groups.get(number));
            if let (Some(left), Some(right)) = (left, right)
                && Rc::ptr_eq(left, right)
            {
                continue;
            }
            let parts = left.map_or(0, |group| group.len());
            let parts = parts.max(right.map_or(0, |group| group.len()));
            for part in 0..parts {
                let start = number * GROUP + part * PART;
                self.differences_in_part(start..end, other, &mut different);
            }
        }
        different
    }

    /// Adds the differences in the part that begins at the start of `positions`.
    fn differences_in_part(
        &self,
        positions: Range<usize>,
        other: &Self,
        different: &mut Vec<usize>,
    ) {
        let (left, right) = (self.part(positions.start), other.part(positions.start));
        if let (Some(left), Some(right)) = (left, right)
            && Rc::ptr_eq(left, right)
        {
            return;
        }
        different.extend(
            positions
                .take(PART)
                .filter(|at| self.get(*at) != other.get(*at)),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::{GROUP, PART, Shared};

    fn list(length: usize) -> Shared<usize> {
        let mut list = Shared::default();
        for value in 0..length {
            list.push(value);
        }
        list
    }

    // [ARC-20]
    #[test]
    fn a_change_of_a_copy_does_not_change_the_list_that_it_was_copied_from() {
        let before = list(PART * 2 + 1);
        let mut after = before.clone();
        *after.get_mut(PART).unwrap() = 7;
        after.push(8);
        assert_eq!(before.get(PART), Some(&PART));
        assert_eq!(before.len(), PART * 2 + 1);
        assert_eq!(before.get(PART * 2 + 1), None);
        assert_eq!(after.get(PART), Some(&7));
        assert_eq!(after.get(PART * 2 + 1), Some(&8));
        assert_eq!(before.differences(&after), [PART, PART * 2 + 1]);
    }

    // [ARC-20]
    #[test]
    fn lists_that_were_made_apart_differ_only_where_their_values_do() {
        let (left, mut right) = (list(PART + 3), list(PART + 3));
        assert!(left.differences(&right).is_empty());
        right.grow(PART * 3, &0);
        assert_eq!(right.len(), PART * 3);
        let more: Vec<usize> = (PART + 3..PART * 3).collect();
        assert_eq!(left.differences(&right), more);
        assert_eq!(right.differences(&left), more);
    }

    // [ARC-20]
    #[test]
    fn a_list_that_takes_everything_back_shares_all_of_its_parts_again() {
        let before = list(PART * 3);
        let mut after = before.clone();
        for position in [1, PART, PART + 5] {
            *after.get_mut(position).unwrap() = 7;
        }
        after.take_back([1, PART], &before);
        assert_eq!(after.differences(&before), [PART + 5]);
        assert!(Rc::ptr_eq(after.part(0).unwrap(), before.part(0).unwrap()));
        after.take_back([PART + 5], &before);
        assert!(Rc::ptr_eq(&after.groups[0], &before.groups[0]));
    }

    // [ARC-20]
    #[test]
    fn a_list_that_was_longer_for_a_while_shares_all_of_its_parts_again() {
        let before = list(PART + 3);
        let mut after = before.clone();
        after.grow(PART * 4 + 1, &0);
        assert_eq!(after.len(), PART * 4 + 1);
        assert_eq!(after.get(PART * 4), Some(&0));
        assert!(Rc::ptr_eq(
            after.part(PART * 2).unwrap(),
            after.part(PART * 3).unwrap()
        ));
        after.shorten(PART + 3, &before);
        assert_eq!(after.len(), before.len());
        assert!(Rc::ptr_eq(&after.groups[0], &before.groups[0]));
    }

    // [ARC-20]
    #[test]
    fn a_list_of_several_groups_is_one_list() {
        let before = list(GROUP * 2 + PART + 1);
        let places = [0, GROUP - 1, GROUP, GROUP * 2 + PART];
        let mut after = before.clone();
        for place in places {
            assert_eq!(after.get(place), Some(&place));
            *after.get_mut(place).unwrap() = 7;
        }
        assert_eq!(after.differences(&before), places);
        after.take_back(places, &before);
        let mut groups = after.groups.iter().zip(&before.groups);
        assert!(groups.all(|(own, other)| Rc::ptr_eq(own, other)));
        for length in [GROUP + PART + 5, GROUP + PART, GROUP, 1, 0] {
            after.shorten(length, &before);
            assert_eq!(after.len(), length);
            assert_eq!(after.get(length), None);
            let more: Vec<usize> = (length..before.len()).collect();
            assert_eq!(after.differences(&before), more);
        }
        after.grow(GROUP + 1, &3);
        assert_eq!((after.get(0), after.get(GROUP)), (Some(&3), Some(&3)));
    }

    // [ARC-20]
    #[test]
    fn a_value_that_does_not_exist_cannot_be_changed() {
        let mut list = list(PART);
        assert_eq!(list.get_mut(PART), None);
        assert_eq!(Shared::<usize>::default().get_mut(0), None);
    }
}
