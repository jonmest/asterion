//! A function of a type, and one of a trait that somebody else implements for it, with the same name
//! (EXP-39).

use asterion_diag::{Edit, Hint, Report};
use asterion_resolve::{CalledOn, Definition, Owner, PackageId};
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
            "`{owner}` has a function `{name}` itself, and so has the trait `{}`",
            names.collect::<Vec<_>>().join("`, `")
        );
        let of_traits = traits.iter().map(|of| {
            let written = self.name_here(*of, Definition::Trait(*of));
            form(&written.unwrap_or_else(|| self.text(of.name)))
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
        if let Some(written) = self.name_here(item, Definition::Type(item)) {
            return plain(start, &form(&written));
        }
        let (name, program) = (self.text(item.name), self.context.program());
        let path = program
            .import_path(item, self.item.file)
            .unwrap_or_default();
        Hint {
            message: format!("{start} `import {path} ({name})` and {}", form(&name)),
            edits: vec![Edit::Import {
                file: self.item.file,
                path,
                name: Some(name),
            }],
        }
    }

    /// How this file writes the name of a declaration: `Order`, or `shop.Order` if it imports the module.
    fn name_here(&self, item: ItemId, itself: Definition) -> Option<String> {
        let names = self.context.names;
        let name = self.text(item.name);
        if names.find(item.name) == Some(itself) {
            return Some(name);
        }
        let mut modules = names.own.names().iter().filter(|module| {
            let Some(Definition::Module(file)) = names.own.find(**module) else {
                return false;
            };
            let given = self.context.program().given(file, item.name);
            given.is_some_and(|given| given.item.id == item)
        });
        let module = modules.next()?;
        Some(format!("{}.{name}", self.text(*module)))
    }
}

fn plain(start: &str, call: &str) -> Hint {
    Hint {
        message: format!("{start} {call}"),
        edits: Vec::new(),
    }
}
