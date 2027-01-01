//! The `Option` values whose payload is one object pointer, and so an absent value of zero.

use asterion_core::{Definition, Ty};

use crate::context::Context;
use crate::problem::Lowered;
use crate::types::TypeScope;

use super::layout::Layout;

/// What the lowering needs of an `Option` that is its payload or zero.
#[derive(Debug, Clone)]
pub(crate) struct ImmediateOption {
    /// The position of the variant `Some`.
    pub(crate) some_tag: u16,
    /// The position of the variant `None`.
    pub(crate) none_tag: u16,
}

impl Context<'_> {
    /// The immediate form of a type, if it is an `Option` of an object that is never null.
    pub(crate) fn immediate_option(
        &self,
        ty: &Ty,
        scope: &TypeScope,
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<ImmediateOption>> {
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
        let Some(inner) = arguments.first().cloned() else {
            return Ok(None);
        };
        let layout = self.layout_of_inside(&inner, scope, around)?;
        let one_object = matches!(
            layout,
            Layout::Object { .. } | Layout::Array { .. } | Layout::Function { .. }
        );
        Ok(one_object.then_some(ImmediateOption { some_tag, none_tag }))
    }
}
