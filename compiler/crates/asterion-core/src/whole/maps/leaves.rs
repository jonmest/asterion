//! The loop over a sorted map or set.
//!
//! `Iter.next` of a sorted map looks for the leaf of each entry again and makes an `Option` and pairs. This loop
//! keeps the arrays of the leaf that it is in, and looks for another one only at the end of it:
//!
//! ```text
//! let items = map; let mut state = Iter.start(items)
//! let mut keys = []; let mut values = []; let mut position = 0
//! loop {
//!   if position == keys.len() {
//!     if state == 0 { break }
//!     match map_leaf(items, state) {
//!       Leaf(others, more) => { keys = others; values = more; state = map_next_leaf(items, state); position = 0 }
//!       _ => break
//!     }
//!   }
//!   let (key, value) = (keys[position], values[position])
//!   position = position + 1
//!   ..
//! }
//! ```

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::Holds;
use crate::pattern::{FieldPattern, Pattern};
use crate::tree::{Arm, Body, Expr, ExprId, Literal, Step, Variable, VariableId};
use crate::ty::Ty;
use crate::whole::ForLoop;
use crate::whole::maps::rounds::{self, Rounds};

/// The variables of a loop over leaves.
pub(super) struct Leaves<'body> {
    rounds: Rounds<'body>,
    keys: VariableId,
    values: VariableId,
    key: Ty,
    value: Ty,
}

impl<'body> Leaves<'body> {
    pub(super) fn new(body: &'body mut Body, found: ForLoop, key: Ty, value: Ty) -> Self {
        let mut array = |name, element: &Ty| {
            let ty = Ty::Array(Box::new(element.clone()));
            rounds::variable(body, name, ty)
        };
        let (keys, values) = (array("keys", &key), array("values", &value));
        // The state is that of `Iter`, which got another value in each round before.
        body.variables[found.state].is_mutable = true;
        Self {
            rounds: Rounds::new(body, found),
            keys,
            values,
            key,
            value,
        }
    }

    /// The block in place of the one with the loop.
    pub(super) fn write(mut self, started: Step) -> Expr {
        let mut steps = vec![self.rounds.found.kept, started];
        for (variable, element) in [
            (self.keys, self.key.clone()),
            (self.values, self.value.clone()),
        ] {
            let empty = self.rounds.expr(Expr::Array {
                ty: Ty::Array(Box::new(element)),
                elements: Box::default(),
            });
            steps.push(self.rounds.keep(variable, empty));
        }
        let end = self.at_the_end_of_a_leaf();
        let entry = [self.keys, self.values].map(|array| self.element(array));
        self.rounds.loop_with(steps, end, entry)
    }

    /// `if position == keys.len() { .. }`
    fn at_the_end_of_a_leaf(&mut self) -> Step {
        let ends = self.rounds.expr(Expr::Break(self.rounds.found.id));
        let is_over = self.state_is_zero();
        let over = self.rounds.when(is_over, ends);
        let leaf = self.next_leaf();
        let next = self.rounds.expr(Expr::Block {
            steps: [over].into(),
            value: leaf,
        });
        let is_end = self.is_at_the_end();
        self.rounds.when(is_end, next)
    }

    /// `position == keys.len()`
    fn is_at_the_end(&mut self) -> ExprId {
        let (position, keys) = (
            self.rounds.read(self.rounds.position),
            self.rounds.read(self.keys),
        );
        let length = self.rounds.built_in(BuiltIn::ArrayLength, &[keys]);
        self.rounds.same(position, length)
    }

    fn state_is_zero(&mut self) -> ExprId {
        let (state, zero) = (
            self.rounds.read(self.rounds.found.state),
            self.rounds.number(0),
        );
        self.rounds.same(state, zero)
    }

    /// `match map_leaf(items, state) { Leaf(others, more) => { .. }, _ => break }`
    fn next_leaf(&mut self) -> ExprId {
        let mut fields = Vec::new();
        let mut steps = Vec::new();
        for (name, variable) in [("_0", self.keys), ("_1", self.values)] {
            let Variable { ty, .. } = self.rounds.body.variables[variable].clone();
            let other = self.rounds.body.variables.alloc(Variable {
                name: "others".to_owned(),
                ty,
                is_mutable: false,
                holds: Holds::Value,
            });
            fields.push(FieldPattern {
                name: name.to_owned(),
                pattern: self.rounds.pattern(Pattern::Variable(other, None)),
            });
            let other = self.rounds.read(other);
            steps.push(self.rounds.assign(variable, other));
        }
        let (items, state) = (
            self.rounds.read(self.rounds.found.items),
            self.rounds.read(self.rounds.found.state),
        );
        let after = self.rounds.built_in(
            BuiltIn::Collection(CollectionOperation::MapNextLeaf),
            &[items, state],
        );
        steps.push(self.rounds.assign(self.rounds.found.state, after));
        let zero = self.rounds.number(0);
        steps.push(self.rounds.assign(self.rounds.position, zero));

        let (items, state) = (
            self.rounds.read(self.rounds.found.items),
            self.rounds.read(self.rounds.found.state),
        );
        let leaf = self.rounds.built_in(
            BuiltIn::Collection(CollectionOperation::MapLeaf),
            &[items, state],
        );
        let nothing = self.rounds.expr(Expr::Literal(Literal::Unit));
        let ends = self.rounds.expr(Expr::Break(self.rounds.found.id));
        let found = Arm {
            pattern: self.rounds.pattern(Pattern::Fields {
                variant: Some("Leaf".to_owned()),
                fields: fields.into(),
            }),
            condition: None,
            value: self.rounds.expr(Expr::Block {
                steps: steps.into(),
                value: nothing,
            }),
        };
        let others = Arm {
            pattern: self.rounds.pattern(Pattern::Any),
            condition: None,
            value: ends,
        };
        self.rounds.expr(Expr::Match {
            value: leaf,
            arms: [found, others].into(),
        })
    }

    fn element(&mut self, array: VariableId) -> ExprId {
        let (array, position) = (
            self.rounds.read(array),
            self.rounds.read(self.rounds.position),
        );
        self.rounds
            .built_in(BuiltIn::ArrayElement, &[array, position])
    }
}
