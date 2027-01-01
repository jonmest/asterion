//! What a function knows of its locals before the code of others comes.

use std::collections::BTreeMap;

use asterion_mir::blocks;
use asterion_mir::{
    Block, FunctionId, LocalId, Statement, Static, StaticField, StaticId, TypeBit, Value,
};

use crate::inline::calls::Inliner;

/// What is known of a local before the code of others comes.
pub(super) enum Known {
    /// A word that says which types hold objects.
    Bits(Vec<TypeBit>),
    Number(u64),
    /// A closure of a function.
    Code(FunctionId),
    /// Another object with fields.
    Object,
    /// The address that stands for a `handle`.
    Token,
    /// An object with fields that is a part of the program.
    Fixed(StaticId),
    /// A text of the program, or anything else without fields.
    Plain(StaticId),
}

impl Inliner<'_> {
    pub(super) fn known_in(&self, Block(statements): &Block, found: &mut BTreeMap<LocalId, Known>) {
        for statement in statements {
            if let Statement::Let(local, value) = statement
                && let Some(known) = self.known(value)
            {
                found.insert(*local, known);
            }
            for inner in blocks::inner_blocks(statement) {
                self.known_in(inner, found);
            }
        }
    }

    fn known(&self, value: &Value) -> Option<Known> {
        if let Value::Types(bits) = value {
            return Some(Known::Bits(bits.clone()));
        }
        if let Value::Number(word) = value {
            return Some(Known::Number(*word));
        }
        if let Value::Closure(function, _) = value {
            return Some(Known::Code(*function));
        }
        if let Value::Token(_) = value {
            return Some(Known::Token);
        }
        let Value::Static(id) = value else {
            return matches!(value, Value::New { .. }).then_some(Known::Object);
        };
        let StaticId(position) = *id;
        let object = self.statics.get(usize::try_from(position).ok()?)?;
        let first = if let Static::Object { fields, .. } = object {
            fields.first()
        } else {
            None
        };
        Some(match first {
            Some(StaticField::Code(function)) => Known::Code(*function),
            Some(StaticField::Static(_) | StaticField::Number(_)) => Known::Fixed(*id),
            None => Known::Plain(*id),
        })
    }
}
