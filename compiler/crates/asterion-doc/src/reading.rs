//! Reads what modules offer to others, with what an index passes on (MOD-33).

use std::collections::BTreeMap;

use asterion_syntax::ast::{AstNode, Import, ImportList};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::members;
use crate::modules::{self, Item, Kind, Module, ModuleText, PassedOn, Role};
use crate::names::Names;
use crate::traits::Traits;
use crate::written;

/// The module that every other one knows.
pub(crate) const PRELUDE: &str = "prelude";

/// Who can import a declaration from a module, or what an import passes on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Audience {
    Package,
    Everyone,
}

/// A module before it is known what others pass on.
struct Read {
    path: String,
    /// What the comment at its top says.
    about: String,
    names: Names,
    /// What it declares for others.
    own: Vec<(Audience, Item)>,
    /// The imports that pass on names.
    passing: Vec<Passing>,
}

/// An import that passes on names.
struct Passing {
    audience: Audience,
    path: String,
    names: Vec<String>,
    /// The comment above it.
    heading: String,
}

/// Reads the documentation of modules, which can use each other. The traits of a type can be
/// written in any of them. A module that has nothing for other packages is left out.
#[must_use]
pub fn read(modules: &[ModuleText<'_>]) -> Vec<Module> {
    let traits = Traits::collect(modules.iter().map(|module| module.text));
    let all: Vec<Read> = modules
        .iter()
        .map(|module| parts(module, &traits))
        .collect();
    let parts: Vec<_> = all.iter().flat_map(|index| parts_of(index, &all)).collect();
    let mut found = Vec::new();
    for read in &all {
        let mut items = items(read, &all, &traits);
        written::note(&read.path, &mut items);
        let inner = items.iter().filter(|item| item.is_for_handlers());
        let inner: Vec<_> = inner.map(|item| item.name.clone()).collect();
        for item in &mut items {
            item.note_operations(&inner);
        }
        // Nobody imports the prelude, and other packages do not import the parts of an index.
        let is_nothing = items.is_empty() && read.path != PRELUDE;
        if is_nothing || parts.contains(&&read.path) {
            continue;
        }
        found.push(Module {
            path: read.path.clone(),
            about: read.about.clone(),
            place: modules::place(&read.path),
            items,
            names: read.names.clone(),
        });
    }
    found
}

/// What the traits that every module knows give the type `ty` (TYP-70).
fn given(ty: &str, traits: &Traits, all: &[Read]) -> Option<String> {
    let prelude = all.iter().find(|module| module.path == PRELUDE)?;
    let passed_on = prelude.passing.iter().flat_map(|import| &import.names);
    let own = prelude.own.iter().map(|(_, item)| &item.name);
    let known: Vec<_> = passed_on.chain(own).collect();
    let mut of = traits.of(ty);
    of.retain(|name| known.contains(&name));
    let items = all.iter().flat_map(|module| &module.own);
    let items = items.map(|(_, item)| item);
    let items = items.filter(|item| item.kind == Kind::Trait && of.contains(&item.name));
    let given = items.filter_map(|item| {
        let names = item
            .members
            .iter()
            .filter(|member| member.role == Role::Given);
        let names: Vec<_> = names.map(|member| format!("`{}`", member.name)).collect();
        (!names.is_empty()).then(|| format!("- `{}`: {}", item.name, names.join(", ")))
    });
    let given: Vec<_> = given.collect();
    (!given.is_empty()).then(|| {
        let given = given.join("\n");
        format!("\n\nTraits give `{ty}` more functions, which need no import either:\n{given}")
    })
}

fn parts(module: &ModuleText<'_>, traits: &Traits) -> Read {
    let file = asterion_syntax::parse(module.text).syntax();
    let own = members::declarations(&file).filter_map(|node| {
        let of_type = modules::type_name(&node).map(|name| traits.of(&name));
        let mut item = modules::item(&node, module.text, of_type.unwrap_or_default())?;
        if item.kind == Kind::Trait {
            item.types = traits.types_with(&item.name);
        }
        Some((audience(&node)?, item))
    });
    Read {
        path: module.path.to_owned(),
        about: modules::about(module.text),
        own: own.collect(),
        passing: file
            .children()
            .filter_map(Import::cast)
            .filter_map(|import| passing(&import))
            .collect(),
        names: Names::of(module.package, &file),
    }
}

/// Who can use a declaration other than its own module. `pub(pkg)` is only for its own package.
fn audience(node: &SyntaxNode) -> Option<Audience> {
    let mut parts = node.children();
    let visibility = parts.find(|part| part.kind() == SyntaxKind::Visibility)?;
    let mut tokens = asterion_syntax::child_tokens(&visibility);
    Some(if tokens.any(|token| token.kind() == SyntaxKind::LParen) {
        Audience::Package
    } else {
        Audience::Everyone
    })
}

fn passing(import: &Import) -> Option<Passing> {
    let names = import.names();
    let names = names.iter().flat_map(ImportList::names);
    let names = names.filter_map(|name| modules::name(name.syntax()));
    Some(Passing {
        audience: audience(import.syntax())?,
        path: Names::path_of(import),
        names: names.collect(),
        heading: asterion_syntax::documentation(import.syntax()),
    })
}

/// What a module has for everyone.
fn items(module: &Read, all: &[Read], traits: &Traits) -> Vec<Item> {
    let mut items = Vec::new();
    let mut heading = String::new();
    let passing = module.passing.iter();
    let passing = passing.filter(|import| import.audience == Audience::Everyone);
    for import in passing {
        if !import.heading.is_empty() {
            heading.clone_from(&import.heading);
        }
        for name in &import.names {
            items.extend(passed_on(module, import, name, all).map(|mut item| {
                if let Some(passed_on) = &mut item.passed_on {
                    passed_on.heading.clone_from(&heading);
                }
                item
            }));
        }
    }
    let own = module.own.iter();
    let own = own.filter(|(audience, _)| *audience == Audience::Everyone);
    items.extend(own.map(|(_, item)| item.clone()));
    items.extend(functions_of_types(module, all, traits));
    items
}

/// The parts of an index: the modules that declare what it passes on to everyone, and those that it
/// goes through (MOD-40).
fn parts_of<'all>(index: &Read, all: &'all [Read]) -> Vec<&'all String> {
    let mut parts = Vec::new();
    let passing = index.passing.iter();
    let passing = passing.filter(|import| import.audience == Audience::Everyone);
    for import in passing {
        for name in &import.names {
            let item = passed_on(index, import, name, all);
            let homes = item.and_then(|item| item.passed_on).into_iter();
            let homes = homes.flat_map(|passed_on| passed_on.homes);
            for home in homes {
                let part = all.iter().find(|module| module.path == home);
                let new = part.filter(|part| !parts.contains(&&part.path));
                parts.extend(new.map(|part| &part.path));
            }
        }
    }
    parts
}

/// The functions that the parts of an index have for everyone, each with the type that it is called
/// on or with.
fn functions_of_types(index: &Read, all: &[Read], traits: &Traits) -> Vec<Item> {
    let mut found = Vec::new();
    let passing = index.passing.iter();
    let passing = passing.filter(|import| import.audience == Audience::Everyone);
    let names: Vec<_> = passing.flat_map(|import| &import.names).collect();
    for path in parts_of(index, all) {
        let Some(part) = all.iter().find(|module| module.path == *path) else {
            continue;
        };
        let types = part.own.iter().map(|(_, item)| item);
        // A trait is what a type parameter needs, and not what a function is about.
        let types = types.filter(|item| {
            item.is_type() && item.kind != Kind::Trait && names.contains(&&item.name)
        });
        let types: Vec<_> = types.collect();
        let headings = types
            .iter()
            .map(|ty| (&ty.name, heading_of(&ty.name, part, index, traits, all)));
        let headings: BTreeMap<_, _> = headings.collect();
        let own = part.own.iter();
        let own = own.filter(|(audience, item)| {
            *audience == Audience::Everyone && item.kind == Kind::Function
        });
        for (_, item) in own {
            // Nobody can call one that is about none of them.
            let Some(ty) = subject(&item.code, &types) else {
                continue;
            };
            found.push(Item {
                passed_on: Some(PassedOn {
                    heading: headings.get(&ty.name).cloned().unwrap_or_default(),
                    homes: vec![part.path.clone()],
                    names: part.names.clone(),
                }),
                of: Some(ty.name.clone()),
                ..item.clone()
            });
        }
    }
    found
}

/// The type that a function is about: that of its first parameter, or of its result, or else one that
/// its code names.
fn subject<'types>(code: &str, types: &[&'types Item]) -> Option<&'types Item> {
    let named = |code: &str| {
        let mut words = code.split(|end: char| !end.is_alphanumeric() && end != '_');
        words.find_map(|word| types.iter().find(|ty| ty.name == word).copied())
    };
    let (_, parameters) = code.split_once('(').unwrap_or_default();
    let first = parameters.split([',', ')']).next().unwrap_or_default();
    let (_, result) = code.rsplit_once("->").unwrap_or_default();
    named(first)
        .or_else(|| named(result))
        .or_else(|| named(code))
}

/// The heading of the functions of a type in a part of an index. Nobody can import a part of the prelude, so
/// what the comment at its top says stands here, and what traits give the type.
fn heading_of(ty: &str, part: &Read, index: &Read, traits: &Traits, all: &[Read]) -> String {
    let heading = format!("Functions of `{ty}`");
    if index.path != PRELUDE {
        return heading;
    }
    let given = given(ty, traits, all).unwrap_or_default();
    format!("{heading}\n\n{}{given}", part.about)
}

/// The declaration behind the name of an import that passes it on, perhaps through other indexes.
fn passed_on(index: &Read, import: &Passing, name: &str, all: &[Read]) -> Option<Item> {
    let mut homes = Vec::new();
    let (mut index, mut import) = (index, import);
    // Imports can lead in a circle, which the compiler reports.
    for _ in all {
        let paths = index.names.paths(&import.path);
        let from = all.iter().find(|module| paths.contains(&module.path))?;
        homes.push(from.path.clone());
        if let Some((_, item)) = from.own.iter().find(|(_, item)| item.name == name) {
            let names = from.names.clone();
            homes.reverse();
            return Some(Item {
                passed_on: Some(PassedOn {
                    heading: String::new(),
                    homes,
                    names,
                }),
                ..item.clone()
            });
        }
        let has = |import: &&Passing| import.names.iter().any(|other| other == name);
        (index, import) = (from, from.passing.iter().find(has)?);
    }
    None
}

#[cfg(test)]
mod tests {
    use crate::modules::{Module, ModuleText};
    use crate::search::{Answer, Found};
    use crate::{markdown, search, terminal, website};

    const PARSER: &str = "/// The parser.\n\n/// What a text holds.\npub(pkg) type Json = | Null\n\n\
        /// Reads one.\n/// also: load\npub(pkg) fn parse(text: String) -> Json { Null }\n\n\
        pub(pkg) fn inside() -> Unit {}\n";
    const WRITER: &str = "import yaml/parser (Json)\n\n/// Writes one.\n\
        pub(pkg) fn to_text(json: Json) -> String { \"\" }\n";
    const INDEX: &str = "/// YAML.\n\n/// Writing\npub import yaml/writer (to_text)\n\n\
        /// Reading\n///\n/// From text.\npub import yaml/parser (parse, Json)\n\n\
        pub fn own() -> Unit {}\n";

    fn yaml() -> Vec<Module> {
        let texts = [
            ("shop/yaml", INDEX),
            ("shop/yaml/parser", PARSER),
            ("shop/yaml/writer", WRITER),
        ];
        let texts = texts.map(|(path, text)| ModuleText {
            package: "shop",
            path,
            text,
        });
        super::read(&texts)
    }

    // [CMD-06], [MOD-34]
    #[test]
    fn an_index_has_what_it_passes_on_in_its_order_and_its_parts_are_not_there() {
        let modules = yaml();
        let [index] = &*modules else {
            panic!("{modules:?}");
        };
        let items = index.items.iter();
        let items = items.map(|item| (&*item.name, &*item.comment));
        let expected = [
            ("to_text", "Writes one."),
            ("parse", "Reads one.\n\nAlso known as `load`."),
            ("Json", "What a text holds."),
            ("own", ""),
        ];
        assert_eq!(items.collect::<Vec<_>>(), expected);
    }

    // [CMD-06]
    #[test]
    fn the_name_of_a_variant_shows_its_type() {
        let modules = yaml();
        let found = |name: &str| match search::find(&modules, name) {
            Answer::Named(found) => found.iter().map(Found::name).collect(),
            Answer::Known { .. } | Answer::Similar { .. } | Answer::Nothing => Vec::new(),
        };
        for name in ["Null", "Json.Null", "yaml.Json.Null"] {
            assert_eq!(found(name), ["Json"], "{name}");
        }
        assert_eq!(found("Other.Null"), Vec::<String>::new());
    }

    // [CMD-06]
    #[test]
    fn a_folder_without_a_module_shows_the_modules_in_it() {
        let module = |path| ModuleText {
            package: "std",
            path,
            text: "/// Something.\n\npub fn new() -> Unit {}\n",
        };
        let modules = ["std/text/html", "std/text/regex", "std/texts"].map(module);
        let modules = super::read(&modules);
        let Answer::Named(found) = search::find(&modules, "std/text") else {
            panic!("no folder");
        };
        let found: Vec<_> = found.iter().map(Found::name).collect();
        assert_eq!(found, ["std/text/html", "std/text/regex"]);
    }

    // [CMD-06]
    #[test]
    fn a_type_of_the_prelude_has_the_text_and_the_functions_of_its_module() {
        let texts = [
            (
                "prelude",
                "/// Everything.\n\npub import std/core/map (Map)\n",
            ),
            (
                "std/core/map",
                "/// Values by keys.\n///\n/// It is a tree.\n\n/// Keys with values.\n\
                 pub(pkg) opaque type Map[K, V] = Unit\n\n/// How many.\n\
                 pub fn len[K, V](map: Map[K, V]) -> usize { 0 }\n",
            ),
        ];
        let modules = super::read(&texts.map(|(path, text)| ModuleText {
            package: "std",
            path,
            text,
        }));
        let page = |name: &str| match search::find(&modules, name) {
            Answer::Named(found) => found.iter().map(terminal::page).collect(),
            Answer::Known { .. } | Answer::Nothing => Vec::new(),
            Answer::Similar { found, .. } => vec![format!("{} similar ones", found.len())],
        };
        let expected = "prelude\n\npub opaque type Map[K, V]\n\nKeys with values.\n\nIt is a tree.\n\n\
                        Functions\n  Map.len  How many.\n";
        for name in ["Map", "std/core/map"] {
            assert_eq!(page(name), [expected]);
        }
        for name in ["len", "Map.len", "map.len", "std/core/map.len"] {
            let page = page(name);
            assert!(page.len() == 1 && page[0].contains("How many."), "{page:?}");
        }
    }

    // [CMD-06], [MOD-45]
    #[test]
    fn a_type_has_the_functions_of_its_file_and_those_that_the_index_passes_on() {
        let texts = [
            (
                "shop/days",
                "/// Days.\n\npub import days/day (Day)\n\npub import days/weeks (week)\n",
            ),
            (
                "shop/days/day",
                "/// One.\n\n/// A day.\npub(pkg) opaque type Day = i32\n\n/// The one after it.\n\
                 pub fn next(day: Day) -> Day { day }\n",
            ),
            (
                "shop/days/weeks",
                "/// Weeks.\n\nimport days/day (Day)\n\n/// Its week.\n\
                 pub(pkg) fn week(day: Day) -> i32 { 1 }\n",
            ),
        ];
        let modules = super::read(&texts.map(|(path, text)| ModuleText {
            package: "shop",
            path,
            text,
        }));
        let Answer::Named(found) = search::find(&modules, "Day") else {
            panic!("no type");
        };
        let pages: Vec<_> = found.iter().map(terminal::page).collect();
        let expected = "shop/days\n\npub opaque type Day\n\nA day.\n\n\
                        Functions\n  Day.next  The one after it.\n  Day.week  Its week.\n";
        assert_eq!(pages, [expected]);
    }

    // [CMD-06]
    #[test]
    fn the_groups_of_an_index_have_the_headings_of_its_imports() {
        let modules = yaml();
        let page = terminal::page(&Found::Module(modules.first().unwrap()));
        let expected = "shop/yaml\n\nYAML.\n\nWriting\n  Json.to_text  Writes one.\n\n\
                        Reading\n\nFrom text.\n\n  Json.parse  Reads one.\n  \
                        Json        What a text holds.\n\nFunctions\n  yaml.own\n";
        assert_eq!(page, expected);
        let page = markdown::page("", &modules);
        assert!(
            page.contains("\n### Writing\n\n```ml\n/// Writes one.\nfn to_text("),
            "{page}"
        );
        assert!(
            page.contains("\n### Reading\n\nFrom text.\n\n```ml\n"),
            "{page}"
        );
        let site = website::pages("Shop", &modules);
        let page = site
            .iter()
            .find(|page| page.path == "shop/yaml.html")
            .unwrap();
        // The type of another file leads to where the index shows it.
        let link = "<a href=\"../shop/yaml.html#Json\">Json</a>";
        assert_eq!(page.content.matches(link).count(), 3, "{}", page.content);
        assert!(page.content.contains("<h2 class=\"group\">Reading</h2>"));
    }

    // [CMD-06], [TYP-70]
    #[test]
    fn a_page_says_what_traits_give_a_type_that_every_module_knows() {
        let texts = [
            (
                "prelude",
                "pub import std/core/iter (Iter, Range)\npub import std/core/array (Array)\n",
            ),
            (
                "std/core/iter",
                "pub(pkg) trait Iter {\n  fn next(self) -> Self\n\n  /// Changes each.\n  \
                 fn map(self) -> Self { self }\n}\nimpl[T] Iter for Array[T] {}\n\
                 trait Step {}\npub(pkg) opaque type Range[T] = T\n\
                 pub fn step_by[T: Step](range: Range[T], count: usize) -> Range[T] { range }\n",
            ),
            (
                "std/core/array",
                "/// Arrays.\n\nextern \"intrinsic\" {\n  pub(pkg) type Array[T]\n}\n\n\
                 pub fn len[T](items: Array[T]) -> usize { 0 }\n",
            ),
        ];
        let texts = texts.map(|(path, text)| ModuleText {
            package: "std",
            path,
            text,
        });
        let modules = super::read(&texts);
        let groups = modules.iter().flat_map(Module::groups);
        let mut array = groups.filter(|group| group.heading == "Functions of `Array`");
        let about = array.next().map(|group| group.text);
        let expected = "Arrays.\n\nTraits give `Array` more functions, which need no import \
                        either:\n- `Iter`: `map`";
        assert_eq!(about.as_deref(), Some(expected));
        let name = |name| match crate::find(&modules, name) {
            Answer::Named(all) => all.iter().map(Found::name).collect(),
            Answer::Known { .. } | Answer::Similar { .. } | Answer::Nothing => Vec::new(),
        };
        // The bound of a function is not the type that it is about.
        assert_eq!(name("Range.step_by"), ["Range.step_by"]);
        assert_eq!(name("Array.map"), ["Iter.map"]);
        assert_eq!(name("array.map"), ["Iter.map"]);
        let shown = crate::find(&modules, "Iter");
        let Answer::Named(shown) = shown else {
            panic!("{shown:?}");
        };
        let page: String = shown.iter().map(terminal::page).collect();
        assert!(page.contains("fn map(self) -> Self\n}"), "{page}");
    }

    // [CMD-06], [MOD-40]
    #[test]
    fn the_functions_of_the_types_of_an_index_are_on_its_page() {
        let texts = [
            (
                "shop/calendar",
                "/// Days.\n\n/// Days\npub import calendar/day (Day, Order, today)\n",
            ),
            (
                "shop/calendar/day",
                "/// A day.\npub(pkg) opaque type Day = i32\n\n/// This one.\n\
                 pub(pkg) fn today() -> Day { Day(1) }\n\n/// Reads one.\n\
                 pub fn parse(text: String) -> Option[Day] { None }\n\n\
                 /// Reads one in another order.\n\
                 pub fn read(text: String, order: Order) -> Option[Day] { None }\n\n\
                 /// Which part is first.\npub(pkg) type Order = i32\n\n\
                 pub fn helper() -> i32 { 1 }\npub type Lost = i32\n",
            ),
        ];
        let texts = texts.map(|(path, text)| ModuleText {
            package: "shop",
            path,
            text,
        });
        let modules = super::read(&texts);
        let [index] = &*modules else {
            panic!("{modules:?}");
        };
        let expected = "shop/calendar\n\nDays.\n\nDays\n  Day             A day.\n  \
                        Order           Which part is first.\n  \
                        calendar.today  This one.\n\nFunctions of `Day`\n  \
                        Day.parse  Reads one.\n  \
                        Day.read   Reads one in another order.\n";
        assert_eq!(terminal::page(&Found::Module(index)), expected);
        let found = crate::find(&modules, "Day.parse");
        assert!(matches!(found, Answer::Named(all) if all.len() == 1));
    }
}
