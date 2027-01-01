//! The order in which the values outside of functions are calculated (PRG-04).

use asterion_span::{ItemId, UnorderedSet};

use crate::tree::Program;
use crate::whole::used::Search;

impl Program {
    /// Puts each value after the values that its code can reach, also through functions. Values
    /// that do not need each other stay in their order.
    #[must_use]
    pub fn with_ordered_values(mut self) -> Self {
        let needed: Vec<_> = self
            .values
            .iter()
            .map(|value| self.reached(*value))
            .collect();
        let mut left: Vec<_> = self.values.iter().copied().zip(needed).collect();
        let mut ordered: Vec<ItemId> = Vec::new();
        while !left.is_empty() {
            let is_ready = |(value, needed): &(ItemId, UnorderedSet<ItemId>)| {
                let mut others = left.iter().map(|(other, _)| other);
                !others.any(|other| other != value && needed.contains(other))
            };
            // The checker reports values that need themselves, so one of them is always ready.
            let next = left.iter().position(is_ready).unwrap_or(0);
            ordered.push(left.remove(next).0);
        }
        self.values = ordered;
        self
    }

    /// Everything that the code of a value can reach.
    fn reached(&self, value: ItemId) -> UnorderedSet<ItemId> {
        let mut search = Search::new(self);
        let mut functions = self.functions.iter();
        if let Some(function) = functions.find(|function| function.id == value) {
            search.body(&function.body);
        }
        search.finish()
    }
}
