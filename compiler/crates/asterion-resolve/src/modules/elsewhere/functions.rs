//! How a function is called that a name is not enough for: it belongs to a type, a trait, or an
//! effect.

use asterion_diag::{Edit, Hint, Location};
use asterion_span::FileId;
use asterion_spec::library;

use crate::modules::checks::indexes;
use crate::modules::elsewhere::Written;
use crate::modules::elsewhere::missing::{Advice, Meant, Missing, OPERATION, Role};
use crate::modules::item_tree::{Item, ItemKind};
use crate::modules::names::{Names, Primitive};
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
    /// called like a function of the module. `whole` is the module and the name, as they are written.
    // [EXP-40]
    pub(crate) fn operation_of(
        &self,
        file: FileId,
        names: &Names<'_>,
        whole: Option<Location>,
    ) -> Option<Advice> {
        let Meant {
            item: effect,
            role: Role::Part {
                what: OPERATION, ..
            },
        } = self.meant_in(file)?
        else {
            return None;
        };
        let (name, effect_name) = (self.program.text(self.name), self.program.text(effect.name));
        let Written {
            text: owner,
            import,
            edit,
        } = names.written(effect, self.from);
        let mut edits = Vec::from_iter(edit);
        edits.extend(whole.map(|location| Edit::Replace {
            location,
            replacement: format!("{owner}.{name}"),
        }));
        Some(Advice::Changes(vec![Hint {
            message: format!(
                "`{name}` is an operation of the effect `{effect_name}`: write {import}`{owner}.{name}(...)`"
            ),
            edits,
        }]))
    }

    /// Says how to call a function with this name that belongs to a type of the index `file`, which
    /// does not give it to others by name (MOD-40).
    pub(crate) fn function_of_a_part(&self, file: FileId) -> Option<Advice> {
        let (program, modules) = (self.program, self.program.modules);
        let mut parts = modules.parts_of(file);
        let is_it =
            |item: &&Item| item.kind == ItemKind::Function && item.visible_to(self.from, modules);
        parts.find(|part| {
            let item = (program.trees)(*part).named(self.name);
            item.as_ref().is_some_and(is_it)
        })?;
        let name = program.text(self.name);
        Some(Advice::Note(indexes::by_the_dot(&name)))
    }

    /// Says that the name is a function of a trait that every module knows, such as `map` of `Iter`,
    /// if the module `file` is of another package and declares a type, which can have it from the trait.
    pub(crate) fn function_of_a_trait(&self, file: FileId) -> Option<Advice> {
        let modules = self.program.modules;
        let is_type = |item: &Item| matches!(item.kind, ItemKind::Type(..) | ItemKind::BuiltIn(_));
        let is_of_others = modules.package_of(file) != modules.package_of(self.from);
        if !is_of_others || !(self.program.trees)(file).items.iter().any(is_type) {
            return None;
        }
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

    /// The trait that every module knows and that has a function with this name.
    fn trait_with_it(&self) -> Option<OfTrait> {
        let program = self.program;
        let name = program.text(self.name);
        let given = program.all_given(program.modules.prelude()?).into_iter();
        let traits = given.filter(|given| given.item.kind == ItemKind::Trait);
        let mut found = traits.filter_map(|given| {
            let of = program.text(given.item.id.name);
            let tree = (program.trees)(given.item.id.file);
            let function = tree.named(program.symbols.intern(&format!("{of}.{name}")))?;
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
        // [MOD-19]
        let mut found = self.program.types_of_prelude();
        found.retain(|ty| self.role_in(ty.id.file) == Some(Role::Declared));
        let types: Vec<_> = found
            .iter()
            .map(|ty| self.program.text(ty.id.name))
            .collect();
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
