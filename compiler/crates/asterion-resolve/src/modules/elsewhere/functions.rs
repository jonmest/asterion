//! How a function is called that a name is not enough for: it belongs to a type, a trait, or an
//! effect.

use asterion_span::FileId;
use asterion_spec::library;

use crate::modules::checks::indexes;
use crate::modules::elsewhere::missing::{Advice, Missing, OPERATION, Role};
use crate::modules::item_tree::{Item, ItemKind, Visibility};
use crate::modules::names::Primitive;
use crate::modules::suggest;

/// Whether a function of the library with this name makes a value, and is not called on one.
fn makes_a_value(name: &str) -> bool {
    ["new", "parse", "from"].contains(&name) || name.starts_with("from_")
}

/// The trait of a function.
struct OfTrait {
    of: String,
    /// Whether the function is called on a value.
    takes_self: bool,
}

impl Missing<'_> {
    /// Says how to perform the operation with this name of an effect of the module `file`, which was
    /// called like a function of the module.
    pub(crate) fn operation_of(&self, file: FileId) -> Option<Advice> {
        let Some(Role::Part {
            what: OPERATION,
            owner,
        }) = self.role_in(file)
        else {
            return None;
        };
        let name = self.program.text(self.name);
        Some(Advice::Note(format!(
            "`{name}` is an operation of the effect `{owner}`: write `{owner}.{name}(...)`"
        )))
    }

    /// Says how to call a function with this name that belongs to a type of the index `file`, which
    /// does not give it to others by name (MOD-40).
    pub(crate) fn function_of_a_part(&self, file: FileId) -> Option<Advice> {
        let (program, modules) = (self.program, self.program.modules);
        let mut parts = modules.parts_of(file);
        let is_it =
            |item: &&Item| item.kind == ItemKind::Function && item.visible_to(self.from, modules);
        let part = parts.find(|part| {
            let item = (program.trees)(*part).named(self.name);
            item.as_ref().is_some_and(is_it)
        })?;
        let name = program.text(self.name);
        // The functions next to an effect are those of the effect.
        let mut given = program.all_given(file).into_iter();
        let effect = given.find(|given| {
            matches!(given.item.kind, ItemKind::Effect(_)) && given.item.id.file == part
        });
        Some(Advice::Note(match effect {
            Some(effect) => {
                let owner = program.text(effect.item.id.name);
                format!("`{name}` belongs to the effect `{owner}`: write `{owner}.{name}(...)`")
            }
            None => indexes::by_the_dot(&name),
        }))
    }

    /// Says that the name is a function of a trait that every module knows, such as `map` of `Iter`,
    /// if the module `file` has the functions of a type that every module knows.
    pub(crate) fn function_of_a_trait(&self, file: FileId) -> Option<Advice> {
        let modules = self.program.modules;
        let mut types = library::FUNCTIONS_OF.iter();
        types.find(|known| modules.find_in_library(known.module) == Some(file))?;
        self.as_a_function_of_a_trait().map(Advice::Note)
    }

    fn as_a_function_of_a_trait(&self) -> Option<String> {
        let OfTrait { of, takes_self } = self.trait_with_it()?;
        let name = self.program.text(self.name);
        // [TYP-73]
        let is_of_numbers = library::OF_NUMBERS.contains(&&*of);
        if is_of_numbers && takes_self {
            return Some(format!(
                "`{name}` is called on a number: write `value.{name}(...)`"
            ));
        }
        // [TYP-37]
        let before = match (takes_self, is_of_numbers) {
            (true, _) => "value",
            (false, true) if of == "Float" => Primitive::F64.name(),
            (false, true) => Primitive::I32.name(),
            (false, false) => "Type",
        };
        Some(format!(
            "`{name}` is a function of the trait `{of}`: write `{before}.{name}(...)`"
        ))
    }

    /// The trait that every module knows and that has a function with this name, or one beside it
    /// (TYP-83).
    fn trait_with_it(&self) -> Option<OfTrait> {
        let program = self.program;
        let name = program.text(self.name);
        let given = program.all_given(program.modules.prelude()?).into_iter();
        let traits = given.filter(|given| given.item.kind == ItemKind::Trait);
        let mut found = traits.filter_map(|given| {
            let of = program.text(given.item.id.name);
            let tree = (program.trees)(given.item.id.file);
            let own = tree.named(program.symbols.intern(&format!("{of}.{name}")));
            let is_public = |item: &&Item| {
                item.kind == ItemKind::Function && item.visibility == Visibility::Public
            };
            let function = own.or_else(|| tree.named(self.name).filter(is_public))?;
            let is_static = function.kind == ItemKind::TraitFunction { takes_self: false };
            Some(OfTrait {
                of,
                takes_self: !is_static,
            })
        });
        let first = found.next()?;
        // Whole numbers are the usual ones.
        Some(found.find(|found| found.of == "Integer").unwrap_or(first))
    }

    /// What to write for a function in the module of a type that every module knows, such as `sum`
    /// of `std/core/array`. It needs no import.
    pub(super) fn function_of_a_type(&self) -> Option<String> {
        if self.is_upper() {
            return None;
        }
        let name = self.program.text(self.name);
        let modules = self.program.modules;
        let has = |path: &str| {
            let role = modules.find(path).and_then(|file| self.role_in(file));
            role == Some(Role::Declared)
        };
        // [MOD-19]
        let found = library::FUNCTIONS_OF.iter();
        let found = found.filter(|known| has(known.module));
        let types: Vec<_> = found.map(|known| known.name).collect();
        if types.is_empty() {
            return self.as_a_function_of_a_trait();
        }
        if makes_a_value(&name) {
            let calls: Vec<_> = types.iter().map(|ty| format!("{ty}.{name}(...)")).collect();
            return Some(format!(
                "`{name}` comes after the name of a type: write {}",
                suggest::either(&calls)
            ));
        }
        let of = self.trait_with_it().filter(|found| found.takes_self);
        if let ([ty], None) = (&types[..], &of) {
            return Some(format!(
                "`{name}` belongs to `{ty}`: write `value.{name}(...)`, or `{ty}.{name}(...)` with \
                 the value inside of the parentheses"
            ));
        }
        let or = of.map_or(String::new(), |found| {
            format!(", or of a type with `{}`", found.of)
        });
        let types = suggest::either(&types);
        Some(format!(
            "`{name}` is called on a value of {types}{or}: write `value.{name}(...)`"
        ))
    }
}
