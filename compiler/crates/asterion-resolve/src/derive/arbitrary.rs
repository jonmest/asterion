//! The code of derived `Arbitrary` (MOD-25), which makes up a value.

use asterion_span::{ItemId, NodeId};
use asterion_spec::library::paths::TESTING_ARBITRARY;

use crate::code::pattern_tree::{Pattern, Sign};
use crate::code::tree::{Argument, Expr, ExprId, FieldValue, Literal};
use crate::derive::code::{Definition, Parts, Writer};
use crate::derive::signature;
use crate::lowering::Lowering;
use crate::modules::names::{Constructor, Names};
use crate::types::{TypeId, TypeRef};

/// What the code uses of `std/property`.
pub(super) struct Property {
    /// Which of some variants to make.
    variant: ItemId,
    /// A value of any type with the trait.
    made: ItemId,
}

impl Property {
    pub(super) fn find(names: &Names<'_>) -> Option<Self> {
        let find = |name| signature::in_library(names, TESTING_ARBITRARY, name);
        Some(Self {
            variant: find("variant")?,
            made: find("made")?,
        })
    }
}

/// Whether a type names another one, also inside of it.
pub(super) fn names(lowering: &Lowering<'_>, ty: TypeId, other: ItemId) -> bool {
    let within = |types: &[TypeId]| types.iter().any(|ty| names(lowering, *ty, other));
    match &lowering.types[ty].content {
        TypeRef::Named(item, arguments) => *item == other || within(arguments),
        TypeRef::Array(inside) | TypeRef::Own(inside) | TypeRef::WithModes(_, inside) => {
            within(&[*inside])
        }
        TypeRef::Tuple(parts) => within(parts),
        TypeRef::Error(_)
        | TypeRef::Primitive(_)
        | TypeRef::Param(_)
        | TypeRef::Associated(..)
        | TypeRef::Chosen(..)
        | TypeRef::Function(_)
        | TypeRef::Row(_) => false,
    }
}

impl Writer<'_> {
    /// A record whose fields are all made up, or one of the variants:
    ///
    /// ```text
    /// match property.variant(2) {
    ///   0 => Leaf,
    ///   _ => Node { left: property.made(), right: property.made() },
    /// }
    /// ```
    ///
    /// The simplest choice is a variant that cannot have a value of the type itself inside.
    pub(super) fn made_up(&mut self, definition: &Definition, property: &Property) -> ExprId {
        let variants = match definition {
            Definition::Record(fields) => {
                let mut values = Vec::new();
                for field in fields {
                    let value = self.made_part(field.node, property);
                    values.push(FieldValue {
                        name: field.name,
                        value,
                        node: field.node,
                    });
                }
                return self.record_of(Constructor::Type(self.ty), values);
            }
            Definition::Variants(variants) => variants,
        };
        let (with_itself, without): (Vec<_>, Vec<_>) =
            variants.iter().partition(|variant| variant.has_itself);
        let mut arms = Vec::new();
        for (number, variant) in without.into_iter().chain(with_itself).enumerate() {
            let is_last = number + 1 == variants.len();
            let pattern = if is_last {
                Pattern::Wildcard
            } else {
                Pattern::Literal(Sign::Plus, number_literal(number))
            };
            let pattern = self.pattern(pattern);
            arms.push((pattern, self.made_up_variant(variant, property)));
        }
        let count = self.literal(number_literal(variants.len()));
        let chosen = self.call_function(property.variant, &[count]);
        self.choose(chosen, arms)
    }

    /// The value of a variant with parts that are made up.
    fn made_up_variant(&mut self, variant: &Parts, property: &Property) -> ExprId {
        let constructor = Constructor::Variant {
            of: self.ty,
            name: variant.variant,
        };
        let mut values = Vec::new();
        for node in &variant.nodes {
            values.push((self.made_part(*node, property), *node));
        }
        if let Some(labels) = &variant.labels {
            let fields = labels.iter().zip(values);
            let fields = fields.map(|(label, (value, node))| FieldValue {
                name: label.name,
                value,
                node,
            });
            return self.record_of(constructor, fields.collect());
        }
        let function = self.add(Expr::Constructor(constructor), self.node);
        if values.is_empty() {
            return function;
        }
        let arguments = values.into_iter().map(|(value, node)| Argument {
            label: None,
            value,
            node,
        });
        let arguments = arguments.collect();
        self.add(
            Expr::Call {
                function,
                arguments,
            },
            self.node,
        )
    }

    fn record_of(&mut self, constructor: Constructor, fields: Vec<FieldValue>) -> ExprId {
        let fields = fields.into();
        self.add(
            Expr::Record {
                constructor,
                fields,
            },
            self.node,
        )
    }

    /// `property.made()`, at the part, so that a type without `Arbitrary` is reported there.
    fn made_part(&mut self, node: NodeId, property: &Property) -> ExprId {
        let function = self.add(Expr::Function(property.made), node);
        self.apply(function, &[], node)
    }
}

fn number_literal(number: usize) -> Literal {
    Literal::Integer {
        value: u64::try_from(number).unwrap_or(u64::MAX),
        suffix: None,
    }
}
