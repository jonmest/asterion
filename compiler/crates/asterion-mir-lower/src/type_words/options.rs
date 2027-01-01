//! The `Option` values whose payload is one non-null object pointer, and so an absent value of zero.

use asterion_core::{Definition, Ty};

use crate::context::Context;
use crate::problem::{Lowered, Problem};
use crate::types::TypeScope;

use super::layout::Layout;

/// What the lowering needs of an `Option` that is its payload or zero.
#[derive(Debug, Clone)]
pub(crate) struct ImmediateOption {
    /// The position of the variant `Some`.
    pub(crate) some_tag: u16,
    /// The position of the variant `None`.
    pub(crate) none_tag: u16,
    /// The type of the payload.
    pub(crate) inner: Ty,
    /// The bit that says whether the payload is a non-null object, when that is not known now.
    pub(crate) dynamic: Option<asterion_mir::TypeBit>,
}

impl Context<'_> {
    /// The immediate form of a type, if it is an `Option` of an object that is never null.
    pub(crate) fn immediate_option(
        &self,
        ty: &Ty,
        scope: &TypeScope,
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<ImmediateOption>> {
        if self.naming.is_some() || around.contains(ty) {
            return Ok(None);
        }
        let Ty::Named { id, arguments, .. } = ty else {
            return Ok(None);
        };
        let Some(option) = self.core.known.option else {
            return Ok(None);
        };
        if *id != option || arguments.len() != 1 {
            return Ok(None);
        }
        let declaration = self.declaration(*id)?;
        let Definition::Sum(variants) = &declaration.definition else {
            return Ok(None);
        };
        let [first, second] = variants.as_ref() else {
            return Ok(None);
        };
        let (some_tag, none_tag) = match (first.fields.len(), second.fields.len()) {
            (1, 0) => (0, 1),
            (0, 1) => (1, 0),
            _ => return Ok(None),
        };
        let inner = arguments
            .first()
            .cloned()
            .ok_or(Problem::Broken("an option with no type argument"))?;
        around.push(ty.clone());
        let layout = self.layout_of_inside(&inner, scope, around)?;
        around.pop();
        let dynamic = match layout {
            Layout::Object { .. } | Layout::Array { .. } | Layout::Function { .. } => None,
            Layout::Dynamic(asterion_mir::TypeBit::Object | asterion_mir::TypeBit::Closing) => None,
            Layout::Dynamic(asterion_mir::TypeBit::Number | asterion_mir::TypeBit::Nullable) => {
                return Ok(None);
            }
            Layout::Dynamic(bit) => Some(bit),
            Layout::Scalar(_)
            | Layout::Flat(_)
            | Layout::NullableObject
            | Layout::OptionObject
            | Layout::DynamicOption => return Ok(None),
        };
        Ok(Some(ImmediateOption {
            some_tag,
            none_tag,
            inner,
            dynamic,
        }))
    }
}
