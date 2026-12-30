//! The objects and closures that a function makes, and what goes into their fields.
//!
//! The handlers of a function, for one, are in a local without counts, because whoever calls it keeps them. If its code
//! came to a call, that can be a field of an object that this function made itself. Such a local needs the object just
//! as one with counts does, but its class does not say so.

use std::collections::BTreeMap;

use asterion_mir::blocks;
use asterion_mir::{Block, Class, Function, LocalId, Statement, Value};

/// For each local with an object or a closure that the function makes, its fields that hold objects.
#[derive(Debug, Default)]
pub(crate) struct Made(BTreeMap<LocalId, Vec<u32>>);

impl Made {
    pub(crate) fn of(function: &Function) -> Self {
        let mut made = Self::default();
        let mut left = vec![&function.body];
        while let Some(Block(statements)) = left.pop() {
            for statement in statements {
                if let Statement::Let(local, value) = statement {
                    made.note(function, *local, value);
                }
                left.extend(blocks::inner_blocks(statement));
            }
        }
        made
    }

    fn note(&mut self, function: &Function, local: LocalId, value: &Value) {
        let (first, parts) = if let Value::New { fields, .. } = value {
            (0, fields)
        } else if let Value::Closure(_, captured) = value {
            // The address of the code comes first.
            (1, captured)
        } else {
            return;
        };
        let is_object = |LocalId(part): &LocalId| {
            let position = usize::try_from(*part).ok();
            let part = position.and_then(|position| function.locals.get(position));
            part.is_some_and(|part| Class::is_counted(part.class))
        };
        let objects = (first..).zip(parts).filter(|(_, part)| is_object(part));
        self.0
            .insert(local, objects.map(|(field, _)| field).collect());
    }

    /// Whether a field of an object that the function made holds an object.
    pub(crate) fn holds_object(&self, object: LocalId, field: u32) -> bool {
        let fields = self.0.get(&object);
        fields.is_some_and(|fields| fields.contains(&field))
    }
}
