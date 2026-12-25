//! A list that is cheap to copy. The walks over a function copy what they know at each branch, and most
//! of that is the same on both ways. So a copy shares the parts of the list, and a part is copied only
//! when one of the two changes it.

use std::rc::Rc;

/// How many values a part has, except the last one.
const PART: usize = 64;

/// A list whose copies share what did not change.
#[derive(Debug, Clone)]
pub struct Shared<T> {
    parts: Vec<Rc<Vec<T>>>,
    length: usize,
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Shared {
            parts: Vec::new(),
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
        self.parts.get(position / PART)?.get(position % PART)
    }

    /// The value at a position, to change it. The part that it is in is not shared any more.
    pub fn get_mut(&mut self, position: usize) -> Option<&mut T> {
        let part = self.parts.get_mut(position / PART)?;
        // Without this, asking for a value that does not exist would copy the part.
        if position >= self.length {
            return None;
        }
        Rc::make_mut(part).get_mut(position % PART)
    }

    /// Adds a value at the end.
    pub fn push(&mut self, value: T) {
        if self.length.is_multiple_of(PART) {
            self.parts.push(Rc::new(Vec::with_capacity(PART)));
        }
        if let Some(last) = self.parts.last_mut() {
            Rc::make_mut(last).push(value);
            self.length += 1;
        }
    }

    /// Adds `value` until the list has `length` values.
    pub fn grow(&mut self, length: usize, value: &T) {
        while self.length < length {
            self.push(value.clone());
        }
    }

    /// The positions where two lists have different values, in their order. It does not look into the
    /// parts that they share. A position that only one of them has counts as different.
    #[must_use]
    pub fn differences(&self, other: &Self) -> Vec<usize> {
        let mut different = Vec::new();
        for number in 0..self.parts.len().max(other.parts.len()) {
            let (left, right) = (self.parts.get(number), other.parts.get(number));
            if let (Some(left), Some(right)) = (left, right)
                && Rc::ptr_eq(left, right)
            {
                continue;
            }
            let start = number * PART;
            let end = (start + PART).min(self.length.max(other.length));
            different.extend((start..end).filter(|at| self.get(*at) != other.get(*at)));
        }
        different
    }
}

#[cfg(test)]
mod tests {
    use super::{PART, Shared};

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
    fn a_value_that_does_not_exist_cannot_be_changed() {
        let mut list = list(PART);
        assert_eq!(list.get_mut(PART), None);
        assert_eq!(Shared::<usize>::default().get_mut(0), None);
    }
}
