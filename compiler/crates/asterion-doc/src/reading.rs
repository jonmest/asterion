//! Reads what modules offer to others, with what an index passes on (MOD-33).

use asterion_syntax::ast::{AstNode, Import, ImportList};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::modules::{self, Item, Module, ModuleText, PassedOn};
use crate::names::Names;
use crate::traits::Traits;

/// Who can import a declaration from a module, or what an import passes on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Audience {
    Package,
    Everyone,
}

/// A module before it is known what others pass on.
struct Read {
    path: String,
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
    for (text, read) in modules.iter().zip(&all) {
        let items = items(read, &all);
        // Nobody imports the prelude, and other packages do not import the parts of an index.
        let is_nothing = items.is_empty() && read.path != "prelude";
        if is_nothing || parts.contains(&&read.path) {
            continue;
        }
        found.push(Module {
            path: read.path.clone(),
            about: modules::about(text.text),
            place: modules::place(&read.path),
            items,
            names: read.names.clone(),
        });
    }
    found
}

fn parts(module: &ModuleText<'_>, traits: &Traits) -> Read {
    let file = asterion_syntax::parse(module.text).syntax();
    let own = file.children().filter_map(|node| {
        let traits = modules::type_name(&node).map(|name| traits.of(&name));
        let item = || modules::item(&node, module.text, traits.unwrap_or_default());
        Some((audience(&node)?, item()?))
    });
    Read {
        path: module.path.to_owned(),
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
fn items(module: &Read, all: &[Read]) -> Vec<Item> {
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
    items.extend(functions_of_types(module, all));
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
fn functions_of_types(index: &Read, all: &[Read]) -> Vec<Item> {
    let mut found = Vec::new();
    for path in parts_of(index, all) {
        let Some(part) = all.iter().find(|module| module.path == *path) else {
            continue;
        };
        let types = part.own.iter().map(|(_, item)| item);
        let types: Vec<_> = types.filter(|item| item.is_type()).collect();
        let own = part.own.iter();
        let own = own.filter(|(audience, _)| *audience == Audience::Everyone);
        for (_, item) in own {
            let mut words = item
                .code
                .split(|end: char| !end.is_alphanumeric() && end != '_');
            let named = words.find_map(|word| types.iter().find(|ty| ty.name == word));
            let Some(ty) = named.or(types.first()) else {
                continue;
            };
            found.push(Item {
                passed_on: Some(PassedOn {
                    heading: format!("Functions of `{}`", ty.name),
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
    use crate::{markdown, terminal, website};

    const PARSER: &str = "/// The parser.\n\n/// What a text holds.\npub(pkg) type Json = | Null\n\n\
        /// Reads one.\n/// also: load\npub(pkg) fn parse(text: String) -> Json { Null }\n\n\
        pub(pkg) fn inside() -> Unit {}\n";
    const WRITER: &str = "import yaml/parser with Json\n\n/// Writes one.\n\
        pub(pkg) fn to_text(json: Json) -> String { \"\" }\n";
    const INDEX: &str = "/// YAML.\n\n/// Writing\npub import yaml/writer with to_text\n\n\
        /// Reading\n///\n/// From text.\npub import yaml/parser with parse, Json\n\n\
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
    fn the_groups_of_an_index_have_the_headings_of_its_imports() {
        let modules = yaml();
        let page = terminal::page(&Found::Module(modules.first().unwrap()));
        let expected = "shop/yaml\n\nYAML.\n\nWriting\n  yaml.to_text  Writes one.\n\n\
                        Reading\n\nFrom text.\n\n  yaml.parse  Reads one.\n  \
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

    // [CMD-06], [MOD-40]
    #[test]
    fn the_functions_of_the_types_of_an_index_are_on_its_page() {
        let texts = [
            (
                "shop/calendar",
                "/// Days.\n\n/// Days\npub import calendar/day with Day, today\n",
            ),
            (
                "shop/calendar/day",
                "/// A day.\npub(pkg) opaque type Day = i32\n\n/// This one.\n\
                 pub(pkg) fn today() -> Day { Day(1) }\n\n/// Reads one.\n\
                 pub fn parse(text: String) -> Option[Day] { None }\n",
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
                        calendar.today  This one.\n\nFunctions of `Day`\n  Day.parse  Reads one.\n";
        assert_eq!(terminal::page(&Found::Module(index)), expected);
        let found = crate::find(&modules, "Day.parse");
        assert!(matches!(found, Answer::Named(all) if all.len() == 1));
    }
}
