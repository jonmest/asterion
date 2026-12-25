//! Something that has documentation, and what it is called (CMD-06).

use asterion_spec::library;

use crate::modules::{Item, Kind, Member, Module};

/// Something that has documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found<'modules> {
    /// A module.
    Module(&'modules Module),
    /// A declaration of a module.
    Item(&'modules Module, &'modules Item),
    /// An operation of an effect, or a function of a trait.
    Member(&'modules Module, &'modules Item, &'modules Member),
}

impl<'modules> Found<'modules> {
    /// How code writes the name, such as `list.map` or `Files.open`. Names of the prelude have
    /// nothing before them, and a module is written as an import has it.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Module(module) => module.path.clone(),
            Self::Item(module, item)
                if item.is_type() || (module.path == "prelude" && item.of.is_none()) =>
            {
                item.name.clone()
            }
            Self::Item(module, item) => {
                let before = item.of.as_deref().or(item.written_with.as_deref());
                format!("{}.{}", before.unwrap_or(module.name()), item.name)
            }
            Self::Member(_, item, member) => format!("{}.{}", item.name, member.name),
        }
    }

    /// The module that it is in, or that it is.
    #[must_use]
    pub fn module(&self) -> &'modules Module {
        match self {
            Self::Module(module) | Self::Item(module, _) | Self::Member(module, ..) => module,
        }
    }

    /// Its comment, as Markdown.
    #[must_use]
    pub fn comment(&self) -> &'modules str {
        match self {
            Self::Module(module) => &module.about,
            Self::Item(_, item) => &item.comment,
            Self::Member(_, _, member) => &member.comment,
        }
    }

    /// What people may call it instead (MOD-32).
    #[must_use]
    pub fn other_names(&self) -> &'modules [String] {
        match self {
            Self::Module(_) => &[],
            Self::Item(_, item) => &item.other_names,
            Self::Member(_, _, member) => &member.other_names,
        }
    }

    fn is_type(&self) -> bool {
        matches!(self, Self::Item(_, item) if item.is_type())
    }

    /// Whether `name` is another name for it, or a way to write its own name.
    pub(super) fn is_known_as(&self, name: &str) -> bool {
        let last = name.rsplit_once('.').map_or(name, |(_, last)| last);
        let is_it = self.other_names().iter().any(|other| other == last);
        let own = self.name();
        let own = own.rsplit_once('.').map_or(&*own, |(_, own)| own);
        let start = name.strip_suffix(last).unwrap_or_default();
        is_it && self.is_called(&format!("{start}{own}"))
    }

    /// Whether `name` is a way to name it: `map`, `list.map`, or `std/core/list.map`, and for a function
    /// that is called on a value also `List.map`.
    pub(super) fn is_called(&self, name: &str) -> bool {
        let module = self.module();
        let own = match self {
            Self::Module(_) => return name == module.path || name == module.name(),
            Self::Item(_, item) => &item.name,
            Self::Member(_, _, member) => &member.name,
        };
        let Some((before, last)) = name.rsplit_once('.') else {
            return name == own || (self.is_type() && is_module_of(name, own));
        };
        let of_type = before.to_lowercase() == module.name()
            && before.starts_with(|first: char| first.is_ascii_uppercase());
        let is_before = match self {
            Self::Member(_, item, _) => {
                let of = before.rsplit(['.', '/']).next().unwrap_or(before);
                // A trait gives its functions to types, as `map` to `Array` (TYP-70).
                let mut types = item.types.iter();
                of == item.name || types.any(|ty| ty == of || ty.to_lowercase() == of)
            }
            Self::Item(_, Item { of: Some(of), .. }) => {
                of == before.rsplit('.').next().unwrap_or(before) || is_module_of(before, of)
            }
            Self::Module(_) | Self::Item(..) => {
                let written = match self {
                    Self::Item(_, item) => item.written_with.as_deref(),
                    Self::Module(_) | Self::Member(..) => None,
                };
                before == module.name()
                    || before == module.path
                    || of_type
                    || written == before.rsplit(['.', '/']).next()
            }
        };
        last == own && is_before
    }

    /// Whether it is a type with the variant `name`, such as `Violated`, `DatabaseError.Violated`, or
    /// `database.DatabaseError.Violated`.
    pub(super) fn has_variant(&self, name: &str) -> bool {
        let Self::Item(_, item) = self else {
            return false;
        };
        let (before, last) = name.rsplit_once('.').unwrap_or(("", name));
        let is_it = item.variants.iter().any(|variant| variant == last);
        is_it && (before.is_empty() || self.is_called(before))
    }

    /// Whether it is a trait that only types of numbers have, and `name` is one of them, such as
    /// `i32`. Such a type has no module of its own (TYP-73).
    pub(super) fn is_of_number(&self, name: &str) -> bool {
        let Self::Item(_, item) = self else {
            return false;
        };
        item.kind == Kind::Trait
            && library::OF_NUMBERS.contains(&&*item.name)
            && item.types.iter().any(|ty| ty == name)
    }
}

/// Whether `name` is the module with the functions of a type of the prelude, such as `map` or
/// `std/core/map` for `Map`. Nobody imports it, but its path is what others call it.
fn is_module_of(name: &str, ty: &str) -> bool {
    library::module_with_functions_of(ty)
        .is_some_and(|module| module == name || module.rsplit('/').next() == Some(name))
}

/// Whether the module at `path` is somewhere in `folder`. A single word is no folder, because people who
/// write one search for it.
pub(super) fn is_in_folder(path: &str, folder: &str) -> bool {
    let folder = folder.trim_end_matches('/');
    let rest = path.strip_prefix(folder);
    folder.contains('/') && rest.is_some_and(|rest| rest.starts_with('/'))
}

/// Everything in the modules, each module before what is in it.
pub(crate) fn everything(modules: &[Module]) -> Vec<Found<'_>> {
    let mut all = Vec::new();
    for module in modules {
        all.push(Found::Module(module));
        for item in &module.items {
            all.push(Found::Item(module, item));
            let members = item.members.iter();
            all.extend(members.map(|member| Found::Member(module, item, member)));
        }
    }
    all
}
