//! The code of the function of `Ord` that gives a map the hash of a key (TYP-91, decision 0115).
//!
//! It goes through the same parts as the derived `compare`, so equal values have equal hashes. If a part has
//! none, because its order is written by hand, the whole value has none.

use asterion_span::ItemId;
use asterion_spec::library::paths::COMPARE;

use crate::code::tree::{Argument, Expr, ExprId, Literal, LocalId};
use crate::derive::code::{Definition, RecordField, Writer};
use crate::derive::signature;
use crate::modules::names::{Names, Primitive};

impl Writer<'_> {
    /// The hash of a value: `hash_both(hash_both(1, value.a._hash()), value.b._hash())`.
    pub(in crate::derive) fn hash(
        &mut self,
        definition: &Definition,
        of: LocalId,
        names: &Names<'_>,
    ) -> Option<ExprId> {
        let both = signature::in_library(names, COMPARE, "_hash_both")?;
        Some(match definition {
            Definition::Record(fields) => {
                let mut parts = Vec::new();
                for RecordField { name, node, .. } in fields.iter().copied() {
                    let part = self.field(of, name, node);
                    parts.push(self.call(&[part], node));
                }
                self.hash_of_all(1, &parts, both)
            }
            Definition::Variants(all) => {
                let mut arms = Vec::new();
                for (parts, position) in all.iter().zip(1..) {
                    let (pattern, values) = self.open(parts, "part");
                    let values = values.iter().zip(&parts.nodes);
                    let hashes: Vec<_> = values
                        .map(|(value, node)| self.call(&[*value], *node))
                        .collect();
                    arms.push((pattern, self.hash_of_all(position, &hashes, both)));
                }
                let value = self.read(of);
                self.choose(value, arms)
            }
        })
    }

    /// The hash of several, after a number that is not 0.
    fn hash_of_all(&mut self, first: u64, others: &[ExprId], both: ItemId) -> ExprId {
        let number = Literal::Integer {
            value: first,
            suffix: Some(Primitive::U64),
        };
        let mut hash = self.literal(number);
        // A number alone is no good hash: those of two variants would hardly differ.
        let mixed = others.is_empty().then_some(hash);
        for other in mixed.iter().chain(others) {
            let function = self.add(Expr::Function(both), self.node);
            let node = self.node;
            let arguments = [hash, *other].map(|value| Argument {
                label: None,
                value,
                node,
            });
            let call = Expr::Call {
                function,
                arguments: arguments.into(),
            };
            hash = self.add(call, node);
        }
        hash
    }
}
