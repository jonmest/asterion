//! Writes the loops over maps and sets as loops that know the trees of maps (EXP-19, decisions 0079 and 0115).

use crate::tree::{Body, Expr, ExprId, Program};
use crate::ty::Ty;
use crate::whole::maps::leaves::Leaves;
use crate::whole::maps::rounds::Rounds;
use crate::whole::{Known, Walked};

impl Program {
    /// The program with loops over maps and sets that go from leaf to leaf.
    #[must_use]
    pub fn with_loops_over_leaves(mut self) -> Self {
        let functions = self.functions.iter_mut().map(|function| &mut function.body);
        let tests = self.tests.iter_mut().map(|test| &mut test.body);
        for body in functions.chain(tests) {
            change(body, &self.known);
        }
        self
    }
}

fn change(body: &mut Body, known: &Known) {
    let ids: Vec<ExprId> = body.expressions.iter().map(|(id, _)| id).collect();
    for id in ids {
        let Expr::Block { steps, value } = &body.expressions[id] else {
            continue;
        };
        let Some(found) = known.for_loop(body, steps, *value) else {
            continue;
        };
        let is_by_hash = match found.kind {
            Walked::Map | Walked::Set => true,
            Walked::SortedMap | Walked::SortedSet => false,
            Walked::Range(_) | Walked::Array | Walked::List | Walked::Queue => continue,
        };
        let Some(started) = steps.get(1).copied() else {
            continue;
        };
        let Expr::Call { used, .. } = &body.expressions[started.value] else {
            continue;
        };
        // They are those of the implementation: `impl[K, V] Iter for Map[K, V]`, and `impl[T]` for `Set[T]`.
        let (key, value) = match &used.types[..] {
            [key, value] => (key.clone(), value.clone()),
            [item] => (item.clone(), Ty::Unit),
            _ => continue,
        };
        let new = if is_by_hash {
            Rounds::new(body, found).walking()
        } else {
            Leaves::new(body, found, key, value).write(started)
        };
        body.expressions[id] = new;
    }
}
