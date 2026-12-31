//! A table of values by their numbers, in one piece of memory.
//!
//! A task is added and taken away again within a microsecond, and a tree looks at several nodes for each, which are
//! seldom in the cache if there are many tasks. Here, a number says where its value is, or the next free place after
//! that. At most half of the places are taken, so the search is short.
//!
//! The order of the places says nothing, so whoever wants all values sorts them.

use std::{iter, mem};

use super::super::Id;

/// How many places a table has at least, once something is in it.
const LEAST: usize = 4;

/// The golden ratio as a part of 2^64. The upper bits of its product with a number are far apart for numbers that
/// follow each other, and also for those with the same distance between them.
const SPREAD: u64 = 0x9E37_79B9_7F4A_7C15;

/// Values by their numbers.
pub(crate) struct Table<T> {
    /// The places: none, or a power of two.
    places: Vec<Option<(Id, T)>>,
    count: usize,
}

impl<T> Table<T> {
    pub(crate) const fn new() -> Table<T> {
        Table {
            places: Vec::new(),
            count: 0,
        }
    }

    /// The value with the number.
    pub(crate) fn get(&self, id: Id) -> Option<&T> {
        let place = self.find(id)?;
        let (_, value) = self.places.get(place)?.as_ref()?;
        Some(value)
    }

    /// Adds a value, whose number the table does not have.
    pub(crate) fn add(&mut self, id: Id, value: T) {
        if (self.count + 1) * 2 > self.places.len() {
            self.resize(LEAST.max(self.places.len() * 2));
        }
        self.put(id, value);
        self.count += 1;
    }

    /// Takes a value away.
    pub(crate) fn remove(&mut self, id: Id) -> Option<T> {
        let mut free = self.find(id)?;
        let (_, removed) = self.places.get_mut(free)?.take()?;
        self.count -= 1;
        // What was put further back, because this place was taken, moves up. Otherwise nobody would find it any more.
        let mut place = self.after(free);
        while let Some(Some((other, _))) = self.places.get(place) {
            let wanted = self.first_place(*other);
            if self.distance(wanted, place) >= self.distance(free, place) {
                self.places.swap(free, place);
                free = place;
            }
            place = self.after(place);
        }
        if self.places.len() > LEAST && self.count * 8 < self.places.len() {
            self.resize(self.places.len() / 2);
        }
        Some(removed)
    }

    /// All values with their numbers, in no order.
    pub(crate) fn all(&self) -> impl Iterator<Item = (Id, &T)> {
        self.places.iter().flatten().map(|(id, value)| (*id, value))
    }

    fn find(&self, id: Id) -> Option<usize> {
        let mut place = self.first_place(id);
        while let Some(Some((found, _))) = self.places.get(place) {
            if *found == id {
                return Some(place);
            }
            place = self.after(place);
        }
        None
    }

    /// Puts a value into the first free place for it. There is one.
    fn put(&mut self, id: Id, value: T) {
        let mut place = self.first_place(id);
        while let Some(Some(_)) = self.places.get(place) {
            place = self.after(place);
        }
        if let Some(free) = self.places.get_mut(place) {
            *free = Some((id, value));
        }
    }

    fn resize(&mut self, places: usize) {
        let new = iter::repeat_with(|| None).take(places).collect();
        let old = mem::replace(&mut self.places, new);
        for (id, value) in old.into_iter().flatten() {
            self.put(id, value);
        }
    }

    /// Where the search for a number begins.
    fn first_place(&self, id: Id) -> usize {
        let spread = id.wrapping_mul(SPREAD) >> 32;
        usize::try_from(spread).unwrap_or_default() & self.mask()
    }

    fn after(&self, place: usize) -> usize {
        (place + 1) & self.mask()
    }

    /// How many places after `from` one is.
    fn distance(&self, from: usize, to: usize) -> usize {
        to.wrapping_sub(from) & self.mask()
    }

    fn mask(&self) -> usize {
        self.places.len().saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{LEAST, Table};

    /// The table and a tree get the same, and have to agree after each step. `next` gives the numbers.
    fn agrees_with_a_tree(steps: u64, live: usize, next: impl Fn(u64) -> u64) {
        let mut table = Table::new();
        let mut tree = BTreeMap::new();
        let mut chance = 7_u64;
        for step in 0..steps {
            chance = chance
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let nth = usize::try_from(chance >> 40).unwrap();
            if tree.len() < live && !nth.is_multiple_of(3) || tree.is_empty() {
                table.add(next(step), step);
                tree.insert(next(step), step);
            } else {
                let gone = *tree.keys().nth(nth % tree.len()).unwrap();
                assert_eq!(table.remove(gone), tree.remove(&gone));
                assert_eq!(table.remove(gone), None);
            }
            assert!(tree.iter().all(|(id, value)| table.get(*id) == Some(value)));
        }
        let mut all: Vec<_> = table.all().map(|(id, value)| (id, *value)).collect();
        all.sort_unstable();
        assert_eq!(all, tree.into_iter().collect::<Vec<_>>());
    }

    // [EFF-32]
    #[test]
    fn a_table_has_what_a_tree_would_have() {
        agrees_with_a_tree(20_000, 60, |step| step + 1);
        agrees_with_a_tree(20_000, 60, |step| (step + 1) << 20);
        agrees_with_a_tree(5000, 1000, |step| step * 64 + 5);
    }

    // [EFF-32]
    #[test]
    fn a_table_gives_memory_back_when_most_is_gone() {
        let mut table = Table::new();
        for id in 1..=10_000 {
            table.add(id, ());
        }
        for id in 1..=10_000 {
            table.remove(id);
        }
        assert!(table.places.len() <= 2 * LEAST, "{}", table.places.len());
    }
}
