//! The functions that the traits of a type give it, for messages about one that is not there
//! (MOD-32, TYP-70).

use asterion_resolve::{Head, Member};
use asterion_span::ItemId;

use crate::checker::Checker;
use crate::types::ty::TyId;

impl Checker<'_, '_> {
    /// The functions of the traits that a type implements and that code in this file can name.
    fn trait_functions(&self, ty: TyId) -> Vec<Member> {
        let traits = self.traits_of(ty).into_iter();
        let declared = traits.filter_map(|of| self.context.declared_trait(of));
        let members = declared.flat_map(|declared| declared.members.iter().copied());
        members.collect()
    }

    fn traits_of(&self, ty: TyId) -> Vec<ItemId> {
        let all = &self.context.implementations;
        let traits = all.traits().filter(|of| {
            let named = self.context.names.can_name_trait(*of, self.item.file);
            named && all.of(*of).iter().any(|own| self.is_for(*own, ty))
        });
        traits.collect()
    }

    /// Whether an implementation is for a type, whatever is in the brackets of both.
    pub(super) fn is_for(&self, implementation: ItemId, ty: TyId) -> bool {
        let found = self.context.implementation(implementation);
        found.is_some_and(|found| {
            let all = self.context.signatures;
            let target = found.signature.head(found.implementation.target, all);
            self.owner_of_type(ty)
                .is_some_and(|owner| target == Head::Of(owner))
        })
    }

    /// The names of these functions.
    pub(super) fn names_from_traits(&self, ty: TyId) -> Vec<String> {
        let members = self.trait_functions(ty).into_iter();
        members.map(|member| self.text(member.name)).collect()
    }

    /// What these functions are called that people may call `written`.
    pub(super) fn other_names_from_traits(&self, ty: TyId, written: &str) -> Vec<String> {
        let program = self.context.program();
        let members = self.trait_functions(ty).into_iter();
        let called = members.filter(|member| {
            // Others know the trait from the module that passes it on.
            let file = program.modules.place_of(member.item);
            let others = program.known_as(file, written, self.item.file).into_iter();
            others
                .map(|other| other.name)
                .any(|name| name == member.item.name)
        });
        called.map(|member| self.text(member.name)).collect()
    }

    /// The function `name` of a trait of the type.
    pub(super) fn trait_function_named(&self, ty: TyId, name: &str) -> Option<ItemId> {
        let mut members = self.trait_functions(ty).into_iter();
        let found = members.find(|member| self.text(member.name) == name)?;
        Some(found.item)
    }
}
