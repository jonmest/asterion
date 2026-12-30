//! What one function of a trait needs of a type that each implementation chooses, as in
//! `fn sum[Self.Item: Zero](local self) -> Self.Item` (TYP-104). The signature has a type parameter for
//! each of them, which stands for that type and has its bounds.

use asterion_resolve::{ParamId, Signature};
use asterion_span::{ItemId, NodeId};

use crate::checked::Evidence;
use crate::checker::Checker;
use crate::traits::search::Search;
use crate::types::ty::TyId;
use crate::types::written::{Source, Written};

impl Checker<'_, '_> {
    /// Gives these type parameters of a function that is used the types that they stand for.
    pub(crate) fn fill_needs_of_self(
        &mut self,
        signature: &Signature,
        arguments: &[TyId],
        node: NodeId,
    ) {
        for (generic, argument) in signature.generics.iter().zip(arguments) {
            let Some(ty) = generic.stands_for else {
                continue;
            };
            let source = Source::new(signature, arguments);
            let types = &mut self.unifier.types;
            let ty = Written::silent(self.context, self.item, types, |written| {
                written.ty(ty, source)
            });
            let ty = self.simplify(ty, node);
            // Nothing else decides the type parameter, so the two always fit.
            let _is_new = self.unifier.unify(*argument, ty);
        }
    }
}

impl Search<'_, '_> {
    /// How `ty` implements the trait `of` if the function that is checked needs that of a type of `Self`.
    pub(crate) fn need_of_self(&mut self, ty: TyId, of: ItemId) -> Option<Evidence> {
        // To find out what a type stands for, the search can come here again.
        if self.is_in_need {
            return None;
        }
        let signature = self.signature;
        for (position, generic) in signature.generics.iter().enumerate() {
            let Some(stands_for) = generic.stands_for else {
                continue;
            };
            let parameter = ParamId::new(position);
            let Some(path) = self.path(parameter, of) else {
                continue;
            };
            let all = self.own_parameters();
            let wanted = self.written(of, stands_for, signature, &all);
            self.is_in_need = true;
            let simple = self.simplify(wanted, NodeId::ROOT, &mut Vec::new());
            self.is_in_need = false;
            if ty == wanted || simple.is_ok_and(|simple| simple == ty) {
                return Some(Evidence::Parameter { parameter, path });
            }
        }
        None
    }
}
