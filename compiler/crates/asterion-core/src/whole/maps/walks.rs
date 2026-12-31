//! The loop over a `Map` or a `Set`.
//!
//! A `Map` gives some entries at a time, in the order of the keys, and keeps where it is itself:
//!
//! ```text
//! let items = map; let mut walk = map_walk(items); let mut position = 0
//! loop {
//!   if position == map_walk_count(walk) {
//!     if map_walk_left(walk) == 0 { break }
//!     walk = map_walk_on(walk); position = 0
//!   }
//!   let (key, value) = (map_walk_key(walk, position), map_walk_value(walk, position))
//!   ..
//! }
//! ```

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::tree::{Expr, ExprId, Literal, VariableId};
use crate::whole::maps::rounds::{self, Rounds};

impl Rounds<'_> {
    /// The block in place of the one with the loop.
    pub(super) fn walking(mut self) -> Expr {
        // What a loop has is of the runtime libraries, which know from the type of the map what is in it.
        let ty = self.body.variables[self.found.items].ty.clone();
        let walk = rounds::variable(self.body, "walk", ty);
        let items = self.read(self.found.items);
        let start = self.of_map(CollectionOperation::MapWalk, &[items]);
        let steps = vec![self.found.kept, self.keep(walk, start)];

        let next = self.next_entries(walk);
        let (position, own) = (self.read(self.position), self.read(walk));
        let count = self.of_map(CollectionOperation::MapWalkCount, &[own]);
        let is_end = self.same(position, count);
        let end = self.when(is_end, next);
        let entry = [
            CollectionOperation::MapWalkKey,
            CollectionOperation::MapWalkValue,
        ];
        let entry = entry.map(|operation| {
            let (own, position) = (self.read(walk), self.read(self.position));
            self.of_map(operation, &[own, position])
        });
        self.loop_with(steps, end, entry)
    }

    /// `if map_walk_left(walk) == 0 { break }; walk = map_walk_on(walk); position = 0`
    fn next_entries(&mut self, walk: VariableId) -> ExprId {
        let own = self.read(walk);
        let left = self.of_map(CollectionOperation::MapWalkLeft, &[own]);
        let zero = self.number(0);
        let is_over = self.same(left, zero);
        let ends = self.expr(Expr::Break(self.found.id));
        let own = self.read(walk);
        let next = self.of_map(CollectionOperation::MapWalkOn, &[own]);
        let zero = self.number(0);
        let steps = [
            self.when(is_over, ends),
            self.assign(walk, next),
            self.assign(self.position, zero),
        ];
        let nothing = self.expr(Expr::Literal(Literal::Unit));
        self.expr(Expr::Block {
            steps: steps.into(),
            value: nothing,
        })
    }

    fn of_map(&mut self, operation: CollectionOperation, arguments: &[ExprId]) -> ExprId {
        self.built_in(BuiltIn::Collection(operation), arguments)
    }
}
