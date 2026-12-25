//! Finding documentation by a name, or by words that are in it (CMD-06).

use std::cmp::Reverse;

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

/// What a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer<'modules> {
    /// Everything with this name.
    Named(Vec<Found<'modules>>),
    /// Nothing has the name, but the words are in these names and comments, the best ones first.
    Similar(Vec<Found<'modules>>),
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
            Self::Item(module, item) => match &item.of {
                Some(ty) => format!("{ty}.{}", item.name),
                None => format!("{}.{}", module.name(), item.name),
            },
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
    fn is_known_as(&self, name: &str) -> bool {
        let last = name.rsplit_once('.').map_or(name, |(_, last)| last);
        let is_it = self.other_names().iter().any(|other| other == last);
        let own = self.name();
        let own = own.rsplit_once('.').map_or(&*own, |(_, own)| own);
        let start = name.strip_suffix(last).unwrap_or_default();
        is_it && self.is_called(&format!("{start}{own}"))
    }

    /// Whether `name` is a way to name it: `map`, `list.map`, or `std/core/list.map`, and for a function
    /// that is called on a value also `List.map`.
    fn is_called(&self, name: &str) -> bool {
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
                before == module.name() || before == module.path || of_type
            }
        };
        last == own && is_before
    }

    /// Whether it is a type with the variant `name`, such as `Violated`, `DatabaseError.Violated`, or
    /// `database.DatabaseError.Violated`.
    fn has_variant(&self, name: &str) -> bool {
        let Self::Item(_, item) = self else {
            return false;
        };
        let (before, last) = name.rsplit_once('.').unwrap_or(("", name));
        let is_it = item.variants.iter().any(|variant| variant == last);
        is_it && (before.is_empty() || self.is_called(before))
    }

    /// Whether it is a trait that only types of numbers have, and `name` is one of them, such as
    /// `i32`. Such a type has no module of its own (TYP-73).
    fn is_of_number(&self, name: &str) -> bool {
        let Self::Item(_, item) = self else {
            return false;
        };
        item.kind == Kind::Trait
            && library::OF_NUMBERS.contains(&&*item.name)
            && item.types.iter().any(|ty| ty == name)
    }

    /// How well the words fit, or `None` if one of them is nowhere: first by where they are, and
    /// then by how much of the name they are.
    fn rank(&self, words: &[String]) -> Option<(u8, Reverse<usize>)> {
        let name = format!("{} {}", self.name(), self.module().path).to_lowercase();
        let comment = self.comment().to_lowercase();
        let first = comment.split("\n\n").next().unwrap_or_default();
        let has = |text: &str| words.iter().all(|word| text.contains(word.as_str()));
        let in_name = words.iter().filter(|word| name.contains(word.as_str()));
        let in_name: usize = in_name.map(String::len).sum();
        let place = if has(&name) {
            0
        } else if has(&format!("{name} {first}")) {
            1
        } else if has(&format!("{name} {comment}")) {
            2
        } else {
            return None;
        };
        Some((place, Reverse(in_name * 100 / name.len().max(1))))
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
fn is_in_folder(path: &str, folder: &str) -> bool {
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

/// Finds what is called `name`, or else what has it as another name, or has all of its words.
#[must_use]
pub fn find<'modules>(modules: &'modules [Module], name: &str) -> Answer<'modules> {
    let all = everything(modules);
    let having = |has_name: &dyn Fn(&Found<'_>) -> bool| -> Vec<_> {
        let having = all.iter().filter(|found| has_name(found));
        having.copied().collect()
    };
    let mut named = having(&|found| found.is_called(name));
    if named.is_empty() {
        // `Array`, `String`, and `Char` are declared nowhere: what is said of them is in their module.
        named = having(
            &|found| matches!(found, Found::Module(module) if library::module_with_functions_of(name) == Some(&*module.path)),
        );
    }
    if named.is_empty() {
        // A folder of modules without one of its own, such as `std/system`.
        named = having(
            &|found| matches!(found, Found::Module(module) if is_in_folder(&module.path, name)),
        );
    }
    if named.is_empty() {
        named = having(&|found| found.has_variant(name));
    }
    if named.is_empty() {
        named = having(&|found| found.is_known_as(name));
    }
    if named.is_empty() {
        named = having(&|found| found.is_of_number(name));
    }
    // A type that has a function of its own does not get that of a trait.
    let is_own = |found: &Found<'_>| !matches!(found, Found::Member(_, item, _) if item.kind == Kind::Trait && !name.starts_with(&item.name));
    if name.contains('.') && named.iter().any(is_own) {
        named.retain(is_own);
    }
    if !named.is_empty() {
        return Answer::Named(named);
    }
    let words = name.to_lowercase();
    let words = words.split(|letter: char| !letter.is_alphanumeric() && letter != '_');
    let words: Vec<_> = words
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    if words.is_empty() {
        return Answer::Similar(Vec::new());
    }
    let ranked = all.into_iter();
    let ranked = ranked.filter_map(|found| Some((found.rank(&words)?, found)));
    let mut ranked: Vec<_> = ranked.collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    Answer::Similar(ranked.into_iter().map(|(_, found)| found).collect())
}
