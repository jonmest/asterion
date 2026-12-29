//! The type of one field of a record, without a look at the others.

use asterion_resolve::TypeDefinition;
use asterion_span::{ItemId, NodeId, Symbol};

use crate::checker::Checker;
use crate::context::Context;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written::{Source, Written};

/// The type of one field of a record, or `None` if `item` is no record or has no such field.
fn field_type(
    item: ItemId,
    arguments: &[TyId],
    name: Symbol,
    context: Context<'_>,
    types: &mut Types,
) -> Option<TyId> {
    let declared = context.declared(item)?;
    let TypeDefinition::Record(fields) = declared.definition else {
        return None;
    };
    let field = fields.iter().find(|field| field.name == name)?;
    let source = Source::new(declared.signature, arguments);
    Written::silent(context, item, types, |written| {
        Some(written.ty(field.ty, source))
    })
}

impl Checker<'_, '_> {
    /// The type of the field `name` of a value of the type `ty`, if it is a record whose fields can be used
    /// here and that has one. It looks at no other field, so that code that uses each field of a large
    /// record, as `deriving` writes it, takes no longer for each of them.
    pub(crate) fn one_field(&mut self, ty: TyId, name: Symbol, node: NodeId) -> Option<TyId> {
        self.find_out(ty, node);
        let Ty::Named(item, arguments) = self.unifier.get(ty).clone() else {
            return None;
        };
        if !self.context.is_open(item, self.item) {
            return None;
        }
        let types = &mut self.unifier.types;
        let found = field_type(item, &arguments, name, self.context, types)?;
        Some(self.simplify_field(found, node))
    }
}
