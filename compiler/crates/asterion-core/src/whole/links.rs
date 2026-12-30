//! Which declaration of a program leads to which other one, and the shortest ways through them.

use std::collections::VecDeque;

use asterion_span::{ItemId, UnorderedMap};

use crate::tree::Program;
use crate::whole::used::Search;

/// What leads to an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReachedFrom {
    /// A function, value, or implementation.
    Item(ItemId),
    /// The test at this place in the list of tests.
    Test(usize),
}

/// Where the ways through a program start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beginning<'program> {
    /// At `main`.
    Main,
    /// At each test.
    Tests,
    /// At each of these.
    Items(&'program [ItemId]),
}

/// What each function, value, implementation, and test of a program leads to: what it calls or
/// uses as a value, and the implementations that it chooses. An implementation leads to all of its
/// functions, because whoever gets it can call any of them. So the links between the packages of a
/// program are the same with and without the code of the standard library.
#[derive(Debug, Clone)]
pub struct Links {
    main: Option<ItemId>,
    /// How many tests there are.
    tests: usize,
    targets: UnorderedMap<ReachedFrom, Vec<ItemId>>,
}

/// What can be reached from somewhere, and what led to each of it first. Nothing did for a start.
#[derive(Debug, Clone, Default)]
pub struct Ways {
    from: UnorderedMap<ItemId, Option<ReachedFrom>>,
    /// Everything that was found, nearest first.
    found: Vec<ItemId>,
}

impl Program {
    /// The links from the declarations that `is_followed` says yes to, and from the tests.
    #[must_use]
    pub fn links(&self, is_followed: &dyn Fn(ItemId) -> bool) -> Links {
        let mut targets: UnorderedMap<ReachedFrom, Vec<ItemId>> = UnorderedMap::default();
        let mut search = Search::new(self);
        for function in &self.functions {
            if is_followed(function.id) {
                search.body(&function.body);
                targets.insert(ReachedFrom::Item(function.id), search.take_found());
            }
        }
        for implementation in &self.implementations {
            if is_followed(implementation.id) {
                search.whole_implementation(implementation);
                targets.insert(ReachedFrom::Item(implementation.id), search.take_found());
            }
        }
        for (index, test) in self.tests.iter().enumerate() {
            search.body(&test.body);
            search.failures(&test.failures);
            targets.insert(ReachedFrom::Test(index), search.take_found());
        }
        if let Some(start) = &self.main {
            search.failures(&start.failures);
            let of_main = targets.or_default(ReachedFrom::Item(start.function));
            of_main.extend(search.take_found());
        }
        Links {
            main: self.main.as_ref().map(|start| start.function),
            tests: self.tests.len(),
            targets,
        }
    }
}

impl Links {
    /// Everything that can be reached from `beginning` with the steps that `is_allowed` says yes to.
    #[must_use]
    pub fn ways(
        &self,
        beginning: Beginning<'_>,
        is_allowed: &dyn Fn(ReachedFrom, ItemId) -> bool,
    ) -> Ways {
        let mut left: VecDeque<ReachedFrom> = match beginning {
            Beginning::Main => self.main.into_iter().map(ReachedFrom::Item).collect(),
            Beginning::Tests => (0..self.tests).map(ReachedFrom::Test).collect(),
            Beginning::Items(items) => items.iter().copied().map(ReachedFrom::Item).collect(),
        };
        let mut ways = Ways::default();
        for start in &left {
            if let ReachedFrom::Item(item) = start {
                ways.add(*item, None);
            }
        }
        // What was found first is looked into first, so the first way to an item is the shortest.
        while let Some(from) = left.pop_front() {
            for to in self.targets_of(from) {
                if !ways.contains(*to) && is_allowed(from, *to) {
                    ways.add(*to, Some(from));
                    left.push_back(ReachedFrom::Item(*to));
                }
            }
        }
        ways
    }

    /// What a declaration or a test leads to, in the order of its code.
    fn targets_of(&self, from: ReachedFrom) -> &[ItemId] {
        self.targets.get(&from).map_or(&[], Vec::as_slice)
    }
}

impl Ways {
    fn add(&mut self, item: ItemId, from: Option<ReachedFrom>) {
        self.from.insert(item, from);
        self.found.push(item);
    }

    /// Everything that can be reached, what is nearest first.
    #[must_use]
    pub fn found(&self) -> &[ItemId] {
        &self.found
    }

    /// Whether there is a way to `item`.
    #[must_use]
    pub fn contains(&self, item: ItemId) -> bool {
        self.from.get(&item).is_some()
    }

    /// What `item` was reached from first.
    #[must_use]
    pub fn before(&self, item: ItemId) -> Option<ReachedFrom> {
        self.from.get(&item).copied().flatten()
    }

    /// The shortest way to `item`: where it starts first, and `item` last. Empty if there is none.
    #[must_use]
    pub fn way_to(&self, item: ItemId) -> Vec<ReachedFrom> {
        if !self.contains(item) {
            return Vec::new();
        }
        let mut way = vec![ReachedFrom::Item(item)];
        let mut at = Some(item);
        while let Some(before) = at.and_then(|item| self.before(item)) {
            way.push(before);
            at = match before {
                ReachedFrom::Item(item) => Some(item),
                ReachedFrom::Test(_) => None,
            };
        }
        way.reverse();
        way
    }
}
