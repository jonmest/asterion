//! Writes the loops over maps and sets as loops over arrays (EXP-19, decisions 0079 and 0115).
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
//!
//! A `Map` gives all its keys and values at once, in the order of the keys. It is as one leaf:
//!
//! ```text
//! let items = map; let { keys, values } = map_entries(items); let mut position = 0
//! loop {
//!   if position == keys.len() { break }
//!   ..
//! }
//! ```

use crate::built_in::{BuiltIn, CollectionOperation, Comparison, WrappingOperation};
use crate::in_place::Holds;
use crate::pattern::{FieldPattern, Pattern};
use crate::tree::{
    Arm, Body, Effects, Expr, ExprId, Literal, PatternId, Program, Step, Variable, VariableId,
};
use crate::ty::{Integer, Ty};
use crate::whole::{ForLoop, Known, Walked};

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
        let is_at_once = match found.kind {
            Walked::Map | Walked::Set => true,
            Walked::SortedMap | Walked::SortedSet => false,
            Walked::Range(_) | Walked::Array | Walked::List => continue,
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
        let leaves = Leaves::new(body, found, key, value);
        let new = if is_at_once {
            leaves.write_at_once()
        } else {
            leaves.write(started)
        };
        body.expressions[id] = new;
    }
}

/// The variables of a loop over leaves.
struct Leaves<'body> {
    body: &'body mut Body,
    found: ForLoop,
    keys: VariableId,
    values: VariableId,
    position: VariableId,
    key: Ty,
    value: Ty,
}

impl<'body> Leaves<'body> {
    fn new(body: &'body mut Body, found: ForLoop, key: Ty, value: Ty) -> Self {
        let mut variable = |name: &str, ty: Ty| {
            body.variables.alloc(Variable {
                name: name.to_owned(),
                ty,
                is_mutable: true,
                holds: Holds::Value,
            })
        };
        let keys = variable("keys", Ty::Array(Box::new(key.clone())));
        let values = variable("values", Ty::Array(Box::new(value.clone())));
        let position = variable("position", Ty::Integer(Integer::Usize));
        // The state is that of `Iter`, which got another value in each round before.
        body.variables[found.state].is_mutable = true;
        Self {
            body,
            found,
            keys,
            values,
            position,
            key,
            value,
        }
    }

    /// The block in place of the one with the loop.
    fn write(mut self, started: Step) -> Expr {
        let mut steps = vec![self.found.kept, started];
        for (variable, element) in [
            (self.keys, self.key.clone()),
            (self.values, self.value.clone()),
        ] {
            let empty = self.expr(Expr::Array {
                ty: Ty::Array(Box::new(element)),
                elements: Box::default(),
            });
            steps.push(self.keep(variable, empty));
        }
        let end = self.at_the_end_of_a_leaf();
        self.rounds(steps, end)
    }

    /// The same for a map that gives all its entries at once.
    fn write_at_once(mut self) -> Expr {
        let mut fields = Vec::new();
        for (name, variable) in [("keys", self.keys), ("values", self.values)] {
            self.body.variables[variable].is_mutable = false;
            fields.push(FieldPattern {
                name: name.to_owned(),
                pattern: self.pattern(Pattern::Variable(variable, None)),
            });
        }
        let items = self.read(self.found.items);
        let entries = Step {
            pattern: self.pattern(Pattern::Fields {
                variant: None,
                fields: fields.into(),
            }),
            value: self.built_in(
                BuiltIn::Collection(CollectionOperation::MapEntries),
                &[items],
            ),
        };
        let is_end = self.is_at_the_end();
        let ends = self.expr(Expr::Break(self.found.id));
        let end = self.when(is_end, ends);
        let steps = vec![self.found.kept, entries];
        self.rounds(steps, end)
    }

    /// The block with these steps before the loop, and one that each round begins with.
    fn rounds(mut self, mut steps: Vec<Step>, end: Step) -> Expr {
        let zero = self.number(0);
        steps.push(self.keep(self.position, zero));

        let mut round = vec![end];
        round.extend(self.item());
        let (position, one) = (self.read(self.position), self.number(1));
        let after = self.built_in(
            BuiltIn::Wrapping(WrappingOperation::Add, Integer::Usize),
            &[position, one],
        );
        round.push(self.assign(self.position, after));
        let body = self.expr(Expr::Block {
            steps: round.into(),
            value: self.found.round,
        });
        let value = self.expr(Expr::Loop {
            id: self.found.id,
            body,
        });
        Expr::Block {
            steps: steps.into(),
            value,
        }
    }

    /// `if position == keys.len() { .. }`
    fn at_the_end_of_a_leaf(&mut self) -> Step {
        let ends = self.expr(Expr::Break(self.found.id));
        let is_over = self.state_is_zero();
        let over = self.when(is_over, ends);
        let leaf = self.next_leaf();
        let next = self.expr(Expr::Block {
            steps: [over].into(),
            value: leaf,
        });
        let is_end = self.is_at_the_end();
        self.when(is_end, next)
    }

    /// `position == keys.len()`
    fn is_at_the_end(&mut self) -> ExprId {
        let (position, keys) = (self.read(self.position), self.read(self.keys));
        let length = self.built_in(BuiltIn::ArrayLength, &[keys]);
        self.same(position, length)
    }

    fn state_is_zero(&mut self) -> ExprId {
        let (state, zero) = (self.read(self.found.state), self.number(0));
        self.same(state, zero)
    }

    /// `match map_leaf(items, state) { Leaf(others, more) => { .. }, _ => break }`
    fn next_leaf(&mut self) -> ExprId {
        let mut fields = Vec::new();
        let mut steps = Vec::new();
        for (name, variable) in [("_0", self.keys), ("_1", self.values)] {
            let Variable { ty, .. } = self.body.variables[variable].clone();
            let other = self.body.variables.alloc(Variable {
                name: "others".to_owned(),
                ty,
                is_mutable: false,
                holds: Holds::Value,
            });
            fields.push(FieldPattern {
                name: name.to_owned(),
                pattern: self.pattern(Pattern::Variable(other, None)),
            });
            let other = self.read(other);
            steps.push(self.assign(variable, other));
        }
        let (items, state) = (self.read(self.found.items), self.read(self.found.state));
        let after = self.built_in(
            BuiltIn::Collection(CollectionOperation::MapNextLeaf),
            &[items, state],
        );
        steps.push(self.assign(self.found.state, after));
        let zero = self.number(0);
        steps.push(self.assign(self.position, zero));

        let (items, state) = (self.read(self.found.items), self.read(self.found.state));
        let leaf = self.built_in(
            BuiltIn::Collection(CollectionOperation::MapLeaf),
            &[items, state],
        );
        let nothing = self.expr(Expr::Literal(Literal::Unit));
        let ends = self.expr(Expr::Break(self.found.id));
        let found = Arm {
            pattern: self.pattern(Pattern::Fields {
                variant: Some("Leaf".to_owned()),
                fields: fields.into(),
            }),
            condition: None,
            value: self.expr(Expr::Block {
                steps: steps.into(),
                value: nothing,
            }),
        };
        let others = Arm {
            pattern: self.pattern(Pattern::Any),
            condition: None,
            value: ends,
        };
        self.expr(Expr::Match {
            value: leaf,
            arms: [found, others].into(),
        })
    }

    /// Gives the key, or the pair of the key and its value, to the pattern of the loop.
    fn item(&mut self) -> Vec<Step> {
        let key = self.element(self.keys);
        if matches!(self.found.kind, Walked::Set | Walked::SortedSet) {
            return vec![Step {
                pattern: self.found.item,
                value: key,
            }];
        }
        let value = self.element(self.values);
        if let Pattern::Tuple(parts) = &self.body.patterns[self.found.item]
            && let [first, second] = parts[..]
        {
            let step = |pattern, value| Step { pattern, value };
            return vec![step(first, key), step(second, value)];
        }
        let pair = self.expr(Expr::Tuple([key, value].into()));
        vec![Step {
            pattern: self.found.item,
            value: pair,
        }]
    }

    fn element(&mut self, array: VariableId) -> ExprId {
        let (array, position) = (self.read(array), self.read(self.position));
        self.built_in(BuiltIn::ArrayElement, &[array, position])
    }

    fn expr(&mut self, expr: Expr) -> ExprId {
        self.body.expressions.alloc(expr)
    }

    fn pattern(&mut self, pattern: Pattern) -> PatternId {
        self.body.patterns.alloc(pattern)
    }

    fn read(&mut self, variable: VariableId) -> ExprId {
        self.expr(Expr::Variable(variable))
    }

    fn number(&mut self, number: i128) -> ExprId {
        self.expr(Expr::Literal(Literal::Integer(number, Integer::Usize)))
    }

    fn built_in(&mut self, function: BuiltIn, arguments: &[ExprId]) -> ExprId {
        self.expr(Expr::BuiltIn {
            function,
            arguments: arguments.into(),
            effects: Effects::none(),
        })
    }

    fn same(&mut self, left: ExprId, right: ExprId) -> ExprId {
        self.expr(Expr::Compare {
            operator: Comparison::Equal,
            ty: Ty::Integer(Integer::Usize),
            left,
            right,
        })
    }

    /// `let variable = value`
    fn keep(&mut self, variable: VariableId, value: ExprId) -> Step {
        Step {
            pattern: self.pattern(Pattern::Variable(variable, None)),
            value,
        }
    }

    /// `variable = value`
    fn assign(&mut self, variable: VariableId, value: ExprId) -> Step {
        Step {
            pattern: self.pattern(Pattern::Any),
            value: self.expr(Expr::Assign { variable, value }),
        }
    }

    /// `if condition { value }`
    fn when(&mut self, condition: ExprId, value: ExprId) -> Step {
        let nothing = self.expr(Expr::Literal(Literal::Unit));
        let yes = self.pattern(Pattern::Literal(Literal::Bool(true)));
        let no = self.pattern(Pattern::Any);
        let arm = |pattern, value| Arm {
            pattern,
            condition: None,
            value,
        };
        let value = self.expr(Expr::Match {
            value: condition,
            arms: [arm(yes, value), arm(no, nothing)].into(),
        });
        Step {
            pattern: self.pattern(Pattern::Any),
            value,
        }
    }
}
