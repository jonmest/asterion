//! Removes what a program never uses, so that a target does not have to look at it.

use std::collections::VecDeque;

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::traits::{Evidence, Implementation, Used};
use crate::tree::{Body, Expr, Function, Program};

/// Where a program starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// At `main`, for a build (PKG-11).
    Main,
    /// At each test.
    Tests,
}

/// What reached an item first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReachedFrom {
    /// A function, value, or implementation.
    Item(ItemId),
    /// The test at this place in the list of tests.
    Test(usize),
}

/// Everything that a program can reach from where it starts, and the shortest way to each.
#[derive(Debug, Clone)]
pub struct Reach {
    found: UnorderedSet<ItemId>,
    from: UnorderedMap<ItemId, ReachedFrom>,
}

impl Reach {
    /// Whether the program can reach `item`.
    #[must_use]
    pub fn contains(&self, item: ItemId) -> bool {
        self.found.contains(&item)
    }

    /// The shortest way from where the program starts to `item`: `main` or a test first, and
    /// `item` last. Empty if the program cannot reach it.
    #[must_use]
    pub fn way_to(&self, item: ItemId) -> Vec<ReachedFrom> {
        if !self.contains(item) {
            return Vec::new();
        }
        let mut way = vec![ReachedFrom::Item(item)];
        let mut at = item;
        // Each item is reached first from another one, so the way is never longer than this.
        for _ in 0..self.found.len() {
            match self.from.get(&at) {
                // A way never comes back to an item, which `main` could do if code that it
                // reaches before it is looked into calls it.
                Some(ReachedFrom::Item(earlier)) if way.contains(&ReachedFrom::Item(*earlier)) => {
                    break;
                }
                Some(ReachedFrom::Item(earlier)) => {
                    way.push(ReachedFrom::Item(*earlier));
                    at = *earlier;
                }
                Some(ReachedFrom::Test(test)) => {
                    way.push(ReachedFrom::Test(*test));
                    break;
                }
                None => break,
            }
        }
        way.reverse();
        way
    }
}

impl Program {
    /// The program with only what its tests need.
    #[must_use]
    pub fn for_tests(self) -> Self {
        let reach = self.reach(Entry::Tests);
        Self { main: None, ..self }.only(&reach)
    }

    /// The program with only what `main` needs.
    #[must_use]
    pub fn for_main(self) -> Self {
        let reach = self.reach(Entry::Main);
        Self {
            tests: Vec::new(),
            ..self
        }
        .only(&reach)
    }

    /// Everything that `main`, or each test, can reach: the functions that reached code calls or
    /// uses as a value, the values outside of functions that it uses, the implementations that its
    /// evidence chooses, and the functions of foreign code among them. A target needs nothing else.
    #[must_use]
    pub fn reach(&self, entry: Entry) -> Reach {
        let mut search = Search::new(self);
        match entry {
            Entry::Tests => {
                for (index, test) in self.tests.iter().enumerate() {
                    search.from = Some(ReachedFrom::Test(index));
                    search.body(&test.body);
                    for failure in &test.failures {
                        search.used(&failure.text);
                    }
                }
            }
            Entry::Main => {
                if let Some(start) = &self.main {
                    search.left.push_back(start.function);
                    search.from = Some(ReachedFrom::Item(start.function));
                    for failure in &start.failures {
                        search.used(&failure.text);
                    }
                }
            }
        }
        search.finish_with_ways()
    }

    /// Everything that any of `starts` can reach, the same way as [`Program::reach`] follows a
    /// program that starts at `main` or at its tests. A way starts at one of `starts`.
    #[must_use]
    pub fn reach_from(&self, starts: &[ItemId]) -> Reach {
        let mut search = Search::new(self);
        for start in starts {
            search.roots.insert(*start);
            search.left.push_back(*start);
        }
        search.finish_with_ways()
    }

    /// Keeps the functions and implementations in `reach`. Everything that is left is in the same
    /// order as before. Traits only describe, so all of them stay.
    fn only(mut self, reach: &Reach) -> Self {
        let used = &reach.found;
        self.functions
            .retain(|function| used.contains(&function.id));
        self.values.retain(|value| used.contains(value));
        self.foreign.retain(|foreign| used.contains(&foreign.id));
        self.implementations
            .retain(|implementation| used.contains(&implementation.id));
        self
    }
}

/// The search for everything that is used.
pub(crate) struct Search<'program> {
    functions: UnorderedMap<ItemId, &'program Function>,
    implementations: UnorderedMap<ItemId, &'program Implementation>,
    found: UnorderedSet<ItemId>,
    /// What was found, but not looked into yet, in the order in which it was found.
    left: VecDeque<ItemId>,
    /// What is being looked into.
    from: Option<ReachedFrom>,
    /// What reached each item first.
    ways: UnorderedMap<ItemId, ReachedFrom>,
    /// The items that the search starts at, which have no earlier item on their way.
    roots: UnorderedSet<ItemId>,
}

impl<'program> Search<'program> {
    pub(crate) fn new(program: &'program Program) -> Self {
        let mut functions = UnorderedMap::default();
        for function in &program.functions {
            functions.insert(function.id, function);
        }
        let mut implementations = UnorderedMap::default();
        for implementation in &program.implementations {
            implementations.insert(implementation.id, implementation);
        }
        Self {
            functions,
            implementations,
            found: UnorderedSet::default(),
            left: VecDeque::new(),
            from: None,
            ways: UnorderedMap::default(),
            roots: UnorderedSet::default(),
        }
    }

    pub(crate) fn finish(self) -> UnorderedSet<ItemId> {
        self.finish_with_ways().found
    }

    /// Looks into everything that is left. Each item is looked into after everything that was
    /// found before it, so the first item that reaches another one is on the shortest way to it.
    fn finish_with_ways(mut self) -> Reach {
        while let Some(item) = self.left.pop_front() {
            if !self.found.insert(item) {
                continue;
            }
            self.from = Some(ReachedFrom::Item(item));
            if let Some(function) = self.functions.get(&item).copied() {
                self.body(&function.body);
            }
            if let Some(implementation) = self.implementations.get(&item).copied() {
                self.implementation(implementation);
            }
        }
        Reach {
            found: self.found,
            from: self.ways,
        }
    }

    /// Adds an item to look into.
    fn push(&mut self, item: ItemId) {
        let is_new = !self.found.contains(&item)
            && self.ways.get(&item).is_none()
            && !self.roots.contains(&item);
        if let Some(from) = self.from.filter(|_| is_new) {
            self.ways.insert(item, from);
        }
        self.left.push_back(item);
    }

    pub(crate) fn body(&mut self, body: &Body) {
        for (_, expr) in body.expressions.iter() {
            if let Expr::Call { used, .. } | Expr::Function(used) = expr {
                self.used(used);
            }
            if let Expr::Value(value) = expr {
                self.push(*value);
            }
            if let Expr::Perform { evidence, .. } = expr {
                for evidence in evidence {
                    self.evidence(evidence);
                }
            }
        }
    }

    /// All functions of an implementation stay together, because a call through a type parameter
    /// does not say which implementation it reaches.
    fn implementation(&mut self, implementation: &Implementation) {
        for member in &implementation.functions {
            self.used(&member.used);
        }
        for required in &implementation.required {
            self.evidence(&required.evidence);
        }
    }

    fn used(&mut self, used: &Used) {
        // Otherwise, the function comes from an implementation, which is found where the evidence
        // for it is created.
        if used.member.is_none() {
            self.push(used.function);
        }
        for evidence in &used.evidence {
            self.evidence(evidence);
        }
    }

    fn evidence(&mut self, evidence: &Evidence) {
        if let Evidence::Implementation { id, evidence, .. } = evidence {
            self.push(*id);
            for evidence in evidence {
                self.evidence(evidence);
            }
        }
    }
}
