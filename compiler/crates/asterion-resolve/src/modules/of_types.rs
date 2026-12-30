//! Where a dot looks: each type and each effect has one module, and this is what the module has for it
//! (EXP-39, EXP-40, MOD-45). The checker, the editor, the warnings, and the messages all ask here.

use asterion_span::{FileId, ItemId, Symbol};

use crate::Modules;
use crate::modules::item_tree::{Item, ItemKind, Visibility};
use crate::modules::names::{BuiltIn, Program};
use crate::signature::{Head, Signature, Signatures};

/// A type without what is in its brackets, which does not matter for its functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// A type that a module declares.
    Named(ItemId),
    /// A type that is built into the language.
    BuiltIn(BuiltIn),
}

/// What stands before the dot of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalledOn {
    /// A value, as in `shape.area()`.
    Value,
    /// A type, as in `Shape.unit()`.
    Type,
}

/// What stands before a dot.
#[derive(Debug, Clone, Copy)]
pub struct Before {
    /// The type, or that of the value.
    pub owner: Owner,
    /// Which of the two it is.
    pub called: CalledOn,
}

/// What the module of a type has under a name.
#[derive(Debug, Clone, Copy)]
pub enum OfType<'program> {
    /// The function that a dot calls.
    Function(&'program Item),
    /// A function that is for something else (EXP-64).
    Other(&'program Item),
    /// Nothing that the calling file can use.
    Nothing,
}

impl Signature {
    /// Whether this is a function that a dot finds for a type.
    #[must_use]
    pub fn fits(&self, owner: Owner, called: CalledOn, all: &Signatures<'_>) -> bool {
        match called {
            CalledOn::Value => self.takes(Some(owner), all),
            CalledOn::Type => self.takes_or_gives(owner, all),
        }
    }
}

/// The type or the effect of the same file that a function comes with, which others can use (MOD-45): the
/// one that it takes first, or else the first one that it takes or gives.
#[must_use]
pub fn comes_with(
    function: ItemId,
    beside: &[Item],
    modules: &Modules,
    all: &Signatures<'_>,
) -> Option<ItemId> {
    let signature = all(function)?;
    let first = signature.first(all);
    let of = beside.iter().filter(|of| {
        let is_it = match of.kind {
            ItemKind::Type(..) | ItemKind::BuiltIn(_) => crate::owner_of(of, all)
                .is_some_and(|owner| signature.fits(owner, CalledOn::Type, all)),
            ItemKind::Effect(_) => signature.has_effect(of.id, all),
            ItemKind::Function
            | ItemKind::ExternFunction(_)
            | ItemKind::TraitFunction { .. }
            | ItemKind::ImplFunction
            | ItemKind::Const
            | ItemKind::Trait
            | ItemKind::TraitAlias
            | ItemKind::EffectAlias
            | ItemKind::Impl
            | ItemKind::Test => false,
        };
        is_it && of.audience(modules) == Visibility::Public
    });
    let of: Vec<_> = of.collect();
    let taken = of
        .iter()
        .find(|of| crate::owner_of(of, all).is_some_and(|owner| first == Some(Head::Of(owner))));
    taken.or(of.first()).map(|of| of.id)
}

fn is_function(item: &Item) -> bool {
    let is_function = matches!(item.kind, ItemKind::Function | ItemKind::ExternFunction(_));
    is_function && item.has_own_name()
}

impl<'program> Program<'program> {
    /// The declaration of a type, also of one that is built into the language (TYP-105).
    #[must_use]
    pub fn declaration_of(&self, owner: Owner) -> Option<ItemId> {
        let built_in = match owner {
            Owner::Named(item) => return Some(item),
            Owner::BuiltIn(built_in) => built_in,
        };
        let name = self.symbols.find(built_in.name())?;
        let given = self.given(self.modules.prelude()?, name)?;
        (given.item.kind == ItemKind::BuiltIn(Some(built_in))).then_some(given.item.id)
    }

    /// The module of a type or an effect: the one that others import it from. Nobody imports what every
    /// module knows, so that has the module which it came from to the prelude.
    #[must_use]
    pub fn module_of(&self, item: ItemId) -> FileId {
        let homes = self.modules.homes(item);
        let prelude = self.modules.prelude();
        let imported = homes.filter(|home| Some(*home) != prelude);
        imported.last().unwrap_or(item.file)
    }

    /// The files whose functions a dot finds for the type or effect `item`: its own, and then its module,
    /// which is another one if an index passes it on.
    pub fn files_for(&self, item: ItemId) -> impl Iterator<Item = FileId> + use<> {
        let module = self.module_of(item);
        let other = Some(module).filter(|module| *module != item.file);
        [item.file].into_iter().chain(other)
    }

    /// The functions `name` that the module of the type or effect `item` has, if code in the file `from`
    /// can use them: one that stands beside it, and one that the module declares or passes on. No more
    /// than one of them is for `item` (MOD-45).
    #[must_use]
    pub fn functions_named(&self, item: ItemId, name: Symbol, from: FileId) -> Vec<&'program Item> {
        let mut found: Vec<&Item> = Vec::new();
        for file in self.files_for(item) {
            let given = self.given(file, name);
            let given = given.filter(|given| given.is_for(from, self.modules));
            if let Some(given) = given.filter(|given| is_function(given.item))
                && !found.iter().any(|found| found.id == given.item.id)
            {
                found.push(given.item);
            }
        }
        found
    }

    /// The function `name` that the module of the type `item` has, but that code in the file `from` cannot
    /// use.
    #[must_use]
    pub fn hidden_function(
        &self,
        item: ItemId,
        name: Symbol,
        from: FileId,
    ) -> Option<&'program Item> {
        let given = self
            .files_for(item)
            .filter_map(|file| self.given(file, name));
        let mut hidden = given.filter(|given| !given.is_for(from, self.modules));
        hidden
            .find(|given| is_function(given.item))
            .map(|given| given.item)
    }

    /// All functions that the module of the type or effect `item` has and that code in the file `from` can
    /// use, also those that are for something else.
    #[must_use]
    pub fn functions_beside(&self, item: ItemId, from: FileId) -> Vec<&'program Item> {
        let mut found: Vec<&Item> = Vec::new();
        for file in self.files_for(item) {
            for given in self.all_given(file) {
                if is_function(given.item)
                    && given.is_for(from, self.modules)
                    && !found.iter().any(|found| found.id == given.item.id)
                {
                    found.push(given.item);
                }
            }
        }
        found
    }

    /// The function `name` that a dot after a value or the name of a type finds in the module of the type.
    #[must_use]
    pub fn function_of_type(
        &self,
        Before { owner, called }: Before,
        name: Symbol,
        from: FileId,
        all: &Signatures<'_>,
    ) -> OfType<'program> {
        let Some(item) = self.declaration_of(owner) else {
            return OfType::Nothing;
        };
        let found = self.functions_named(item, name, from);
        // One that belongs to the type comes before one that is for every type, or that only gives the type. So
        // `day.next()` and `Day.next(day)` are the same call.
        let belongs = |function: &&&Item| {
            let first = all(function.id).and_then(|signature| signature.first(all));
            first == Some(Head::Of(owner))
        };
        // What is wrong with a function without a signature is reported where it is declared.
        let fits = |function: &&&Item| {
            all(function.id).is_none_or(|signature| signature.fits(owner, called, all))
        };
        let function = found.iter().find(belongs);
        match (function.or_else(|| found.iter().find(fits)), found.first()) {
            (Some(function), _) => OfType::Function(function),
            (None, Some(other)) => OfType::Other(other),
            (None, None) => OfType::Nothing,
        }
    }

    /// All functions that a dot after a value or the name of a type finds in the module of the type.
    #[must_use]
    pub fn functions_of_type(
        &self,
        Before { owner, called }: Before,
        from: FileId,
        all: &Signatures<'_>,
    ) -> Vec<&'program Item> {
        let Some(item) = self.declaration_of(owner) else {
            return Vec::new();
        };
        let mut found = self.functions_beside(item, from);
        found.retain(|function| {
            all(function.id).is_none_or(|signature| signature.fits(owner, called, all))
        });
        found
    }

    /// The types that every module knows and that another module declares.
    pub(crate) fn types_of_prelude(&self) -> Vec<&'program Item> {
        let Some(prelude) = self.modules.prelude() else {
            return Vec::new();
        };
        let given = self.all_given(prelude).into_iter().map(|given| given.item);
        let types = given.filter(|item| {
            matches!(item.kind, ItemKind::Type(..) | ItemKind::BuiltIn(_))
                && item.id.file != prelude
        });
        types.collect()
    }
}
