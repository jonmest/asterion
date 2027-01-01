//! The shapes of type parameters that a copy of a generic function is made for.
//!
//! A call that knows for each type parameter whether its values are numbers or objects uses a
//! copy of the function in which that is fixed. Within the copy the classes of the locals and the
//! words about types are constants, so the code asks no questions about the classes at run time.

use asterion_abi::CLOSES;
use asterion_core::{Expr, Function, Ty};
use asterion_span::ItemId;

use crate::context::Context;
use crate::problem::{Lowered, Problem};
use asterion_mir::{FunctionId, TypeBit};

/// How many bits one type parameter takes in a shape.
const BITS: u32 = 2;

/// The classes of the type parameters of one copy, in their order, two bits for each.
pub(crate) type Key = u64;

/// A Core function and the shape of its type parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Specialization {
    /// The Core function.
    pub(crate) item: ItemId,
    /// The shape of its type parameters.
    pub(crate) shape: Key,
}

/// The shape with these classes, or `None` if one is only known at run time or there are too many.
pub(crate) fn encode(bits: &[TypeBit]) -> Option<Key> {
    if bits.len() > usize::try_from(CLOSES).unwrap_or(usize::MAX) {
        return None;
    }
    let mut key = 0;
    for (position, bit) in bits.iter().enumerate() {
        let code = match bit {
            TypeBit::Number => 0,
            TypeBit::Object => 1,
            TypeBit::Closing => 2,
            TypeBit::From { .. } => return None,
        };
        let position = u32::try_from(position).ok()?.checked_mul(BITS)?;
        key |= code << position;
    }
    Some(key)
}

/// The classes that a shape stands for.
pub(crate) fn decode(key: Key, count: usize) -> Lowered<Vec<TypeBit>> {
    let mut bits = Vec::new();
    for position in 0..count {
        let position = u32::try_from(position)
            .ok()
            .and_then(|position| position.checked_mul(BITS));
        let position = position.ok_or(Problem::Broken("a shape that is too large"))?;
        let bit = match (key >> position) & 3 {
            0 => TypeBit::Number,
            1 => TypeBit::Object,
            2 => TypeBit::Closing,
            _ => return Err(Problem::Broken("a shape with a class that does not exist")),
        };
        bits.push(bit);
    }
    Ok(bits)
}

/// A copy of a generic function that waits to be lowered.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Waiting {
    /// The MIR function that the copy gets.
    pub(crate) id: FunctionId,
    /// The Core function to copy.
    pub(crate) item: ItemId,
    /// The classes of its type parameters.
    pub(crate) shape: Key,
}

impl Context<'_> {
    /// Whether a direct call of a function with known classes of its type parameters can use a copy
    /// for their shape.
    pub(crate) fn can_specialize(&mut self, id: ItemId) -> bool {
        if let Some(found) = self.specializable.get(&id) {
            return *found;
        }
        let can = self.naming.is_none()
            && self.code.get(&id).is_some_and(|function| {
                !function.type_parameters.is_empty() && tail_calls_keep_types(function)
            });
        self.specializable.insert(id, can);
        can
    }

    /// The MIR function of a Core function for the shape of the type parameters of a call, which is
    /// lowered later if it is new.
    pub(crate) fn specialized(&mut self, id: ItemId, shape: Key) -> Lowered<FunctionId> {
        let key = Specialization { item: id, shape };
        if let Some(found) = self.specialized.get(&key) {
            return Ok(*found);
        }
        let function = self.reserve()?;
        self.specialized.insert(key, function);
        self.waiting.push_back(Waiting {
            id: function,
            item: id,
            shape,
        });
        Ok(function)
    }

    /// The next copy of a generic function that is not lowered yet.
    pub(crate) fn next_waiting(&mut self) -> Option<Waiting> {
        self.waiting.pop_front()
    }
}

/// Whether every call that ends the function by calling it again passes its own type parameters
/// on as they are, so that every round has the same shape. A function whose rounds can have
/// other shapes keeps one copy with a word about types.
pub(crate) fn tail_calls_keep_types(function: &Function) -> bool {
    for id in function.body.tail_calls(function.id) {
        let Expr::Call { used, .. } = &function.body.expressions[id] else {
            return false;
        };
        if used.types.len() != function.type_parameters.len() {
            return false;
        }
        for (name, ty) in function.type_parameters.iter().zip(&used.types) {
            let own = Ty::Parameter(name.clone());
            if *ty != own && *ty != Ty::Row(Box::new([own])) {
                return false;
            }
        }
    }
    true
}
