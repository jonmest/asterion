//! How a function is called that a name is not enough for: it belongs to a type, a trait, or an
//! effect.

use asterion_span::FileId;
use asterion_spec::library;

use crate::modules::checks::indexes;
use crate::modules::elsewhere::missing::{Advice, Missing, OPERATION, Role};
use crate::modules::item_tree::ItemKind;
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
        let has_it = |part: FileId| {
            let item = (program.trees)(part).named(self.name);
            item.is_some_and(|item| {
                item.kind == ItemKind::Function && item.visible_to(self.from, modules)
            })
        };
        parts
            .any(has_it)
            .then(|| Advice::Note(indexes::by_the_dot(&program.text(self.name))))
    }

    /// Says that the name is a function of a trait that every module knows, such as `map` of `Iter`,
    /// if the module `file` has the functions of a type that every module knows.
    pub(crate) fn function_of_a_trait(&self, file: FileId) -> Option<Advice> {
        let modules = self.program.modules;
        let mut types = library::FUNCTIONS_OF.iter();
        let known = types.find(|known| modules.find_in_library(known.module) == Some(file))?;
        let is_hidden = known.module.rsplit('/').next() == Some(known.name);
        if is_hidden && self.imported.is_none() {
            // `i32.max(a, b)` is right without the import.
            let OfTrait { of, .. } = self.trait_with_it()?;
            let (name, ty) = (self.program.text(self.name), known.name);
            return Some(Advice::Note(format!(
                "`{name}` is a function of the trait `{of}`, and `import {}` makes `{ty}` the module: \
                 leave the import out, and `{ty}.{name}(...)` is right",
                known.module
            )));
        }
        self.as_a_function_of_a_trait().map(Advice::Note)
    }

    fn as_a_function_of_a_trait(&self) -> Option<String> {
        let OfTrait { of, takes_self } = self.trait_with_it()?;
        let name = self.program.text(self.name);
        // [TYP-37]
        let before = if takes_self { "value" } else { "Type" };
        Some(format!(
            "`{name}` is a function of the trait `{of}`: write `{before}.{name}(...)`"
        ))
    }

    /// The trait that every module knows and that has a function with this name.
    fn trait_with_it(&self) -> Option<OfTrait> {
        let program = self.program;
        let name = program.text(self.name);
        let given = program.all_given(program.modules.prelude()?).into_iter();
        let mut traits = given.filter(|given| given.item.kind == ItemKind::Trait);
        traits.find_map(|given| {
            let of = program.text(given.item.id.name);
            let tree = (program.trees)(given.item.id.file);
            let function = tree.named(program.symbols.intern(&format!("{of}.{name}")))?;
            let takes_self = function.kind == ItemKind::TraitFunction { takes_self: true };
            Some(OfTrait { of, takes_self })
        })
    }

    /// What to write for a function in the module of a type that every module knows, such as `sum`
    /// of `std/array`. It needs no import.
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
        let is_number = |ty: &str| Primitive::named(ty).is_some_and(Primitive::is_number);
        let found = library::FUNCTIONS_OF
            .iter()
            .filter(|known| has(known.module));
        let found: Vec<_> = found.map(|known| known.name).collect();
        let is_of_numbers = found.iter().filter(|ty| is_number(ty)).count() > 1;
        let mut types = found;
        types.retain(|ty| !is_of_numbers || !is_number(ty));
        if types.is_empty() && !is_of_numbers {
            return self.as_a_function_of_a_trait();
        }
        if makes_a_value(&name) {
            types.extend(is_of_numbers.then(|| Primitive::I32.name()));
            let calls: Vec<_> = types.iter().map(|ty| format!("{ty}.{name}(...)")).collect();
            return Some(format!(
                "`{name}` comes after the name of a type: write {}",
                suggest::either(&calls)
            ));
        }
        let of = self.trait_with_it().filter(|found| found.takes_self);
        if let ([ty], false, None) = (&types[..], is_of_numbers, &of) {
            return Some(format!(
                "`{name}` belongs to `{ty}`: write `value.{name}(...)`, or `{ty}.{name}(...)` with \
                 the value inside of the parentheses"
            ));
        }
        let on = match (types.is_empty(), is_of_numbers) {
            (true, _) => "a number".to_owned(),
            (false, true) => format!("a value of {}, or on a number", suggest::either(&types)),
            (false, false) => {
                let or = of.map_or(String::new(), |found| {
                    format!(", or of a type with `{}`", found.of)
                });
                format!("a value of {}{or}", suggest::either(&types))
            }
        };
        Some(format!(
            "`{name}` is called on {on}: write `value.{name}(...)`"
        ))
    }
}
