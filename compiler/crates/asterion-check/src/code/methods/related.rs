//! The functions of a type that were probably meant.

use asterion_span::Symbol;

use super::found::is_function;
use crate::checker::Checker;
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// Suggests functions of a type with a name that is close to `name` or another name for it.
    pub(super) fn related_methods(&self, ty: TyId, name: Symbol) -> Option<String> {
        let text = self.text(name);
        if !is_count_name(&text) {
            return None;
        }
        let modules = [self.home(ty), self.own_module(ty)].into_iter().flatten();
        if modules
            .clone()
            .any(|module| self.function_of_module(module, name).is_some())
        {
            return None;
        }
        let mut names = Vec::new();
        for module in modules {
            let items = (self.context.program().trees)(module).items.iter();
            for item in items {
                let visible = item.visible_to(self.item.file, self.context.program().modules);
                let candidate = self.text(item.id.name);
                if is_function(&item.kind)
                    && visible
                    && is_count_name(&candidate)
                    && !names.contains(&candidate)
                {
                    names.push(candidate);
                }
            }
        }
        if names.is_empty() {
            return None;
        }
        let listed: Vec<String> = names.iter().map(|name| format!("`{name}()`")).collect();
        let type_name = if let Ty::Named(owner, _) = self.unifier.get(ty) {
            self.text(owner.name)
        } else {
            self.writer().text(ty)
        };
        Some(format!(
            "the functions of `{type_name}` that count are {}",
            listed.join(" and ")
        ))
    }

    /// What to write instead of `value.name`, if the type `ty` has a function `name` or one like
    /// it.
    pub(crate) fn advice_for_field(&self, ty: TyId, name: Symbol) -> Option<String> {
        let mut modules = [self.home(ty), self.own_module(ty)].into_iter().flatten();
        if modules.any(|module| self.function_of_module(module, name).is_some()) {
            let name = self.text(name);
            return Some(format!("`{name}` is a function, so write `.{name}()`"));
        }
        self.related_methods(ty, name)
    }
}

/// Whether `name` is one of the names that functions that count use.
fn is_count_name(name: &str) -> bool {
    let last = name.rsplit('_').next().unwrap_or(name);
    matches!(last, "len" | "length" | "size" | "count")
}
