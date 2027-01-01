//! Changing arrays whose elements are two words each.

use asterion_abi::RuntimeFunction;
use asterion_core::{ExprId, Ty};
use asterion_mir::Value;

use crate::code::arrays::{self, Change, Extra, Reached};
use crate::code::function::{Lowering, Valued};
use crate::problem::{FlatKey, Lowered, Problem};

/// A change of an array whose elements are two words each.
struct WideChange {
    /// The change.
    change: Change,
    /// The array argument.
    first: ExprId,
    /// The array.
    array: Valued,
    /// The other arguments.
    others: Vec<Valued>,
    /// The flat type of the elements.
    key: FlatKey,
}

impl Lowering<'_, '_> {
    /// A new array from another, with a function of the runtime library. One that changes the array takes it over,
    /// and changes the array itself if nothing else refers to it then.
    pub(crate) fn changed_array(
        &mut self,
        change: Change,
        arguments: &[ExprId],
    ) -> Lowered<Valued> {
        let arguments = match change.reached {
            Reached::Shared | Reached::Owned => arguments,
            // The outer array is a variable.
            Reached::Held => arguments.get(1..).ok_or_else(arrays::arity)?,
        };
        let (first, rest) = arguments.split_first().ok_or_else(arrays::arity)?;
        let (array, others) = self.changed_and_others(change.reached, *first, rest)?;
        let element = array_element(&array.ty);
        let wide = match &element {
            Some(element) => self.flat_words(element)?,
            None => None,
        };
        let array_local = self.one(&array)?;
        if let Some(key) = wide {
            return self.changed_array_wide(WideChange {
                change,
                first: *first,
                array,
                others,
                key,
            });
        }
        let mut values = vec![array_local];
        values.extend(
            others
                .iter()
                .map(Valued::local)
                .collect::<Lowered<Vec<_>>>()?,
        );
        match change.extra {
            Extra::Nothing => {}
            Extra::Objects => {
                let element = element.ok_or_else(arrays::arity)?;
                values.push(self.holds_objects(&element)?);
            }
            Extra::Position => {
                let place = match values.len() {
                    3 => None,
                    4 => values.pop(),
                    _ => return Err(arrays::arity()),
                };
                self.check_position(&values, place)?;
            }
        }
        if change.reached != Reached::Shared {
            self.empty_place(*first)?;
        }
        let value = Value::Runtime(change.runtime, values);
        self.assign("array", array.ty, value)
    }

    /// A change of an array whose elements are two words each.
    fn changed_array_wide(&mut self, wide: WideChange) -> Lowered<Valued> {
        let WideChange {
            change,
            first,
            array,
            mut others,
            key,
        } = wide;
        let runtime =
            wide_runtime(change.runtime).ok_or_else(|| Problem::DisabledFlat(Box::new(key)))?;
        let array_local = self.one(&array)?;
        let mut place = None;
        if change.extra == Extra::Position && others.len() > 2 {
            let last = others.pop().ok_or_else(arrays::arity)?;
            place = Some(self.one(&last)?);
        }
        let mut values = vec![array_local];
        let mut position = None;
        for other in &others {
            if self.flat_words(&other.ty)?.is_some() {
                values.extend(other.locals());
            } else {
                let local = self.one(other)?;
                if change.extra == Extra::Position && position.is_none() {
                    position = Some(local);
                }
                values.push(local);
            }
        }
        if change.extra == Extra::Position {
            let position = position.ok_or_else(arrays::arity)?;
            self.check_position(&[array_local, position], place)?;
        }
        if change.reached != Reached::Shared {
            self.empty_place(first)?;
        }
        let value = Value::Runtime(runtime, values);
        self.assign("array", array.ty, value)
    }
}

/// The type of the elements of an array, if the type is one.
pub(crate) fn array_element(ty: &Ty) -> Option<Ty> {
    match ty {
        Ty::Array(element) => Some((**element).clone()),
        Ty::Named { .. }
        | Ty::Integer(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Parameter(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function { .. }
        | Ty::Row(_)
        | Ty::Effect { .. } => None,
    }
}

/// The wide function for one that works on one-word elements.
fn wide_runtime(runtime: RuntimeFunction) -> Option<RuntimeFunction> {
    let pairs = [
        (
            RuntimeFunction::ArrayPushOwned,
            RuntimeFunction::ArrayPushOwnedWide,
        ),
        (
            RuntimeFunction::ArrayConcatOwned,
            RuntimeFunction::ArrayConcatOwnedWide,
        ),
        (
            RuntimeFunction::ArrayWithOwned,
            RuntimeFunction::ArrayWithOwnedWide,
        ),
        (
            RuntimeFunction::ArrayTakeOwned,
            RuntimeFunction::ArrayTakeOwnedWide,
        ),
        (
            RuntimeFunction::ArrayReverse,
            RuntimeFunction::ArrayReverseWide,
        ),
        (
            RuntimeFunction::ArraySliceOwned,
            RuntimeFunction::ArraySliceOwnedWide,
        ),
        (
            RuntimeFunction::ArrayInsertOwned,
            RuntimeFunction::ArrayInsertOwnedWide,
        ),
        (
            RuntimeFunction::ArrayRemoveOwned,
            RuntimeFunction::ArrayRemoveOwnedWide,
        ),
    ];
    pairs
        .into_iter()
        .find_map(|(narrow, wide)| (runtime == narrow).then_some(wide))
}
