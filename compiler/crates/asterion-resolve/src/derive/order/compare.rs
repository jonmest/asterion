//! The code of derived `Eq` and `Ord`.

use asterion_span::NodeId;

use crate::code::operators::BinaryOperator;
use crate::code::pattern_tree::Pattern;
use crate::code::tree::{Expr, ExprId, Literal, LocalId, PatternId};
use crate::derive::code::{Definition, Parts, RecordField, Writer};
use crate::derive::signature::Derivable;
use crate::modules::names::{Constructor, Primitive};

/// Two values that are compared.
#[derive(Clone, Copy)]
struct Pair {
    left: ExprId,
    right: ExprId,
    /// The place of the field.
    node: NodeId,
}

impl Writer<'_> {
    /// Compares two values of the type.
    pub(in crate::derive) fn comparison(
        &mut self,
        definition: &Definition,
        sides: [LocalId; 2],
    ) -> ExprId {
        match definition {
            Definition::Record(fields) => {
                let mut pairs = Vec::new();
                for RecordField { name, node, .. } in fields.iter().copied() {
                    let [left, right] = sides.map(|side| self.field(side, name, node));
                    pairs.push(Pair { left, right, node });
                }
                self.all(&pairs)
            }
            Definition::Variants(all) => self.variants(all, sides),
        }
    }

    /// `Ordering.Equal`
    fn equal(&self) -> Constructor {
        Constructor::Variant {
            of: self.ordering,
            name: self.symbols.intern("Equal"),
        }
    }

    /// Compares all pairs, the first one first. Both halves are written in the same way, so that
    /// the code is not nested deeply even if there are very many.
    fn all(&mut self, pairs: &[Pair]) -> ExprId {
        let is_equality = self.of == Derivable::Eq;
        match pairs {
            [] if is_equality => self.literal(Literal::Bool(true)),
            [] => {
                let equal = self.equal();
                self.add(Expr::Constructor(equal), self.node)
            }
            [pair] if is_equality => {
                let (left, right) = (pair.left, pair.right);
                let operator = BinaryOperator::Equal;
                let content = Expr::Binary {
                    operator,
                    left,
                    right,
                };
                self.add(content, pair.node)
            }
            [pair] => self.compare(*pair),
            _ => {
                let (first, second) = pairs.split_at(pairs.len() / 2);
                let (first, second) = (self.all(first), self.all(second));
                if !is_equality {
                    return self.unless_equal(first, second);
                }
                let content = Expr::Binary {
                    operator: BinaryOperator::And,
                    left: first,
                    right: second,
                };
                self.add(content, self.node)
            }
        }
    }

    fn compare(&mut self, Pair { left, right, node }: Pair) -> ExprId {
        self.call(&[left, right], node)
    }

    /// `match first { Equal => second, result => result }`
    fn unless_equal(&mut self, first: ExprId, second: ExprId) -> ExprId {
        let constructor = self.equal();
        let equal = self.pattern(Pattern::Constructor {
            constructor,
            payload: None,
        });
        let result = self.local(self.symbols.intern("result"));
        let other = self.pattern(Pattern::Variable(result, None));
        let result = self.read(result);
        self.choose(first, vec![(equal, second), (other, result)])
    }

    /// Compares two values of a sum type: first which variant they are, then what is in them.
    fn variants(&mut self, all: &[Parts], sides: [LocalId; 2]) -> ExprId {
        if self.of == Derivable::Eq || all.len() < 2 {
            return self.same_variant(all, sides);
        }
        let [left, right] = sides.map(|side| self.position(all, side));
        let node = self.node;
        let positions = self.compare(Pair { left, right, node });
        if all.iter().all(|parts| parts.nodes.is_empty()) {
            return positions;
        }
        let same = self.same_variant(all, sides);
        self.unless_equal(positions, same)
    }

    /// Compares what is inside if both values are the same variant. If they are not, this says
    /// `false` or, because their order was found out before, `Equal`.
    fn same_variant(&mut self, all: &[Parts], [left, right]: [LocalId; 2]) -> ExprId {
        let mut arms = Vec::new();
        for parts in all {
            // Nothing is left to compare, and the arm for all others does the same.
            if self.of != Derivable::Eq && parts.nodes.is_empty() && all.len() > 1 {
                continue;
            }
            let (left_pattern, left) = self.open(parts, "left");
            let (right_pattern, right_values) = self.open(parts, "right");
            let pairs = left.into_iter().zip(right_values).zip(&parts.nodes);
            let pairs = pairs.map(|((left, right), node)| Pair {
                left,
                right,
                node: *node,
            });
            let inside = self.all(&pairs.collect::<Vec<_>>());
            let mut inner = vec![(right_pattern, inside)];
            if all.len() > 1 {
                inner.push(self.otherwise());
            }
            let right = self.read(right);
            arms.push((left_pattern, self.choose(right, inner)));
        }
        if arms.len() < all.len() {
            arms.push(self.otherwise());
        }
        let left = self.read(left);
        self.choose(left, arms)
    }

    /// `_ => false` or `_ => Equal`
    fn otherwise(&mut self) -> (PatternId, ExprId) {
        let any = self.pattern(Pattern::Wildcard);
        let value = if self.of == Derivable::Eq {
            self.literal(Literal::Bool(false))
        } else {
            self.all(&[])
        };
        (any, value)
    }

    /// The position of the variant of a value (TYP-25).
    fn position(&mut self, all: &[Parts], of: LocalId) -> ExprId {
        let mut arms = Vec::new();
        for (parts, position) in all.iter().zip(0..) {
            let ignored = parts.nodes.iter().map(|_| Pattern::Wildcard);
            let ignored: Vec<_> = ignored.collect();
            let ignored = ignored.into_iter().map(|any| self.pattern(any)).collect();
            let pattern = self.fitting(parts, ignored);
            let value = Expr::Literal(Literal::Integer {
                value: position,
                suffix: Some(Primitive::I32),
            });
            arms.push((pattern, self.add(value, self.node)));
        }
        let value = self.read(of);
        self.choose(value, arms)
    }
}
