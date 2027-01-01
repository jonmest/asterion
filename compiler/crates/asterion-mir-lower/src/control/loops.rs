//! The loop that `for pattern in items { body }` stands for in Core (EXP-19), lowered without the calls of
//! `Iter` where Core finds it (`Known::for_loop`).

use asterion_core::{ExprId, Step, Walked};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};

impl Lowering<'_, '_> {
    /// The loop that a `for` over a range of whole numbers, an array, or a list is, lowered without
    /// the calls of `Iter`. `None` for any other steps.
    pub(crate) fn known_loop(&mut self, steps: &[Step], value: ExprId) -> Lowered<Option<Valued>> {
        let known = &self.context.core.known;
        let Some(found) = known.for_loop(self.body, steps, value) else {
            return Ok(None);
        };
        match found.kind {
            Walked::Range(integer) => self.counting_loop(&found, integer),
            Walked::Array => self.array_loop(&found),
            Walked::List => self.list_loop(&found),
            Walked::Queue => self.queue_loop(&found),
            Walked::Map | Walked::Set | Walked::SortedMap | Walked::SortedSet => {
                Err(Problem::Broken("a loop over a map that Core left"))
            }
        }
        .map(Some)
    }
}

/// Whether a range includes its upper end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RangeEnd {
    /// `a..b`, without the upper end.
    Excluded,
    /// `a..=b`, with the upper end.
    Included,
}
