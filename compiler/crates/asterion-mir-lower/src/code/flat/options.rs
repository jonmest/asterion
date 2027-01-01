//! Lowering `Option` values that are an object pointer or zero.

use asterion_core::Ty;

use crate::code::function::Lowering;
use crate::problem::Lowered;
use crate::type_words::options::ImmediateOption;

impl Lowering<'_, '_> {
    /// The immediate form of a type, if it is an `Option` of an object that is never null.
    pub(crate) fn immediate_option(&self, ty: &Ty) -> Lowered<Option<ImmediateOption>> {
        let mut around = Vec::new();
        self.context.immediate_option(ty, &self.scope, &mut around)
    }
}
