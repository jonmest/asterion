//! A function of a type, and one of a trait that somebody else implements for it, with the same name
//! (EXP-39).

use asterion_diag::{Hint, Report};
use asterion_resolve::{CalledOn, Owner, PackageId, Written};
use asterion_span::{ItemId, Symbol};
use asterion_spec::SpecRule;

use super::MethodCall;
use crate::checker::Checker;
use crate::traits::search::Search;
use crate::types::ty::TyId;

impl Checker<'_, '_> {
    /// The function `found` that the type `ty` has for a call with a dot, or an error if a trait has one with
    /// this name for the type as well: a new version of a package can bring a function that the program
    /// already has from a trait, and the call would then mean something else without a word.
    // [EXP-39]
    pub(super) fn only_function(
        &mut self,
        ty: TyId,
        found: ItemId,
        call: MethodCall<'_>,
    ) -> Result<ItemId, TyId> {
        let traits = self.traits_from_others(ty, call.name);
        if traits.is_empty() {
            return Ok(found);
        }
        // With the mistake fixed, the trait may not fit.
        if let Some(error) = self.unifier.error_in(ty) {
            return Err(self.poison(error));
        }
        let (owner, name) = (self.writer().text(ty), self.text(call.name));
        let value = self.receiver_text(call.receiver);
        let more = if call.arguments.is_empty() {
            ""
        } else {
            ", ..."
        };
        let form = |of: &str| format!("`{of}.{name}({value}{more})`");
        let names = traits.iter().map(|of| self.text(of.name));
        let message = format!(
            "both the type `{owner}` and the trait `{}` have a function `{name}`",
            names.collect::<Vec<_>>().join("`, `")
        );
        let of_traits = traits.iter().map(|of| {
            // This file can name each of them.
            let written = self.context.names.written(*of, self.item.file);
            form(&written.text)
        });
        let of_traits = of_traits.collect::<Vec<_>>().join(" or ");
        let place = self.place(self.node(call.id));
        let report = Report::new(SpecRule::EXP_39, place, message)
            .hint(self.for_the_type(ty, form))
            .hint(plain("for that of the trait, write", &of_traits));
        let error = self.report(report);
        Err(self.poison(error))
    }

    /// The traits with a function `name` that this file can name and that are implemented for the type `ty`,
    /// but not by the package of the type: that one knows both.
    fn traits_from_others(&mut self, ty: TyId, name: Symbol) -> Vec<ItemId> {
        let modules = self.context.program().modules;
        let declared = self.declaration_of_type(ty);
        let home = declared.map_or(PackageId::LIBRARY, |item| modules.package_of(item.file));
        let mut traits = self.traits_with(name, CalledOn::Value);
        traits.retain(|of| {
            if self.context.is_hidden(*of) {
                return false;
            }
            let all = self.context.implementations;
            let own = all.that_can_be_for(*of, self.unifier.get(ty));
            own.iter().any(|own| {
                let mut search = Search::new(self.context, self.signature, &mut self.unifier);
                modules.package_of(own.file) != home
                    && matches!(search.could_be(*own, ty), Ok(true))
            })
        });
        traits
    }

    /// Says how the function of the type `ty` is called without a dot after a value, with the name that the
    /// type has in this file, or with the import that it needs. `form` writes the call for that name.
    fn for_the_type(&self, ty: TyId, form: impl Fn(&str) -> String) -> Hint {
        let start = "for that of the type, write";
        let item = match self.owner_of_type(ty) {
            Some(Owner::Named(item)) => item,
            Some(Owner::BuiltIn(built_in)) => return plain(start, &form(built_in.name())),
            None => return plain(start, &form(&self.name_of_type(ty))),
        };
        let Written { text, import, edit } = self.context.names.written(item, self.item.file);
        Hint {
            message: format!("{start} {import}{}", form(&text)),
            edits: Vec::from_iter(edit),
        }
    }
}

fn plain(start: &str, call: &str) -> Hint {
    Hint {
        message: format!("{start} {call}"),
        edits: Vec::new(),
    }
}
