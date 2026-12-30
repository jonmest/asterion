//! The types of the library that the runtime makes and reads itself, for the fingerprint in `asterion-abi`: a start
//! program that knows one of them in another form would read what lies behind it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use asterion_spec::library::{Known, SYSTEM_EFFECTS, names};
use asterion_syntax::SyntaxNode;
use asterion_syntax::ast::{AstNode, ImportList, Item, SourceFile, TypeDecl, TypeName};

use crate::Result;
use crate::files::Repository;

const START: &str = "\
//! The types of the library that the runtime makes and reads. Generated from `stdlib/src/` by `cargo xtask codegen`. Do
//! not edit it.

/// What the effects of the system take and give, and each type in it, with its parts in their order. The runtime counts
/// the fields and the variants, so with a line here also the code in `compiler/runtime` changes that has them.
pub(crate) const SHAPES: &str = \"\
";

/// What an effect or a type is made of.
struct Shape {
    /// Its operations, or its parts, without comments.
    text: String,
    /// The names of the types in it.
    names: BTreeSet<String>,
}

/// A file of the library.
#[derive(Default)]
struct Module {
    types: BTreeMap<String, Shape>,
    effects: BTreeMap<String, Shape>,
    /// The names of the types that the functions of the runtime take and give which it declares.
    taken: BTreeSet<String>,
    /// Which module it has a name from.
    imports: BTreeMap<String, String>,
}

/// The file with the shapes.
pub(super) fn file(repository: &Repository) -> Result<String> {
    let files = repository.files("stdlib/src", "ast")?;
    // A page has no start program.
    let files = files
        .iter()
        .filter(|file| !file.path.contains("/web/page/"));
    let modules = files.map(|file| {
        let name = file.path.trim_start_matches("stdlib/src/");
        let name = name.trim_end_matches(".ast");
        let name = name.strip_suffix("/lib").unwrap_or(name);
        (name.to_owned(), Module::of(&file.text))
    });
    let modules: BTreeMap<_, _> = modules.collect();
    let mut out = START.to_owned();
    for line in lines(&modules, SYSTEM_EFFECTS) {
        writeln!(out, "{}", line.escape_debug())?;
    }
    out.push_str("\";\n");
    Ok(out)
}

/// A line for each of the effects, and for each type that one of them, a function of the runtime, or another type here
/// names.
fn lines(modules: &BTreeMap<String, Module>, effects: &[Known]) -> BTreeSet<String> {
    let mut lines = BTreeSet::new();
    let effects = effects.iter().filter_map(|effect| {
        let path = effect.module.strip_prefix("std/").unwrap_or(effect.module);
        found(modules, path, effect.name, |module| &module.effects)
    });
    let mut left: Vec<_> = effects.collect();
    // No function of the library gives the runtime a list, and it reads and frees them itself.
    let list = names::LIST.module.trim_start_matches("std/");
    left.extend(found(modules, list, names::LIST.name, |module| {
        &module.types
    }));
    for (path, module) in modules {
        left.extend(types_of(modules, path, &module.taken));
    }
    while let Some((path, name, shape)) = left.pop() {
        if lines.insert(format!("{path} {name} {}", shape.text)) {
            left.extend(types_of(modules, path, &shape.names));
        }
    }
    lines
}

/// Something that is declared, with its module and its name.
type Declared<'all> = (&'all str, &'all str, &'all Shape);

/// What the names in a module stand for, without variables and the types of the language.
fn types_of<'all>(
    modules: &'all BTreeMap<String, Module>,
    path: &'all str,
    names: &'all BTreeSet<String>,
) -> impl Iterator<Item = Declared<'all>> {
    let types = move |name: &'all String| found(modules, path, name, |module| &module.types);
    names.iter().filter_map(types)
}

/// What a name in a module stands for.
fn found<'all>(
    modules: &'all BTreeMap<String, Module>,
    mut path: &'all str,
    name: &'all str,
    kind: impl Fn(&Module) -> &BTreeMap<String, Shape>,
) -> Option<Declared<'all>> {
    // An index can have it from another one. Imports in a circle are a mistake, which the compiler tells.
    for _ in 0..modules.len() {
        let module = modules.get(path)?;
        if let Some(shape) = kind(module).get(name) {
            return Some((path, name, shape));
        }
        let from = module.imports.get(name);
        let of_prelude = || modules.get("prelude")?.imports.get(name);
        path = from.or_else(of_prelude)?;
    }
    None
}

impl Module {
    fn of(text: &str) -> Module {
        let mut module = Module::default();
        let Some(source) = SourceFile::cast(asterion_syntax::parse(text).syntax()) else {
            return module;
        };
        for import in source.imports() {
            let words: Vec<_> = import.path().map(|word| word.text().to_owned()).collect();
            let path = words.join("/");
            let path = path.strip_prefix("std/").unwrap_or(&path);
            let names = import.names();
            let names = names.iter().flat_map(ImportList::names);
            let types = names.filter_map(|name| name.upper());
            for name in types {
                let name = name.text().to_owned();
                module.imports.insert(name, path.to_owned());
            }
        }
        for item in source.items() {
            match item {
                Item::TypeDecl(declared) => {
                    let name = declared.name();
                    let shape = parts(&declared);
                    module
                        .types
                        .extend(name.map(|name| (name.text().to_owned(), shape)));
                }
                Item::Effect(effect) => {
                    let name = effect.name();
                    let shape = effect
                        .members()
                        .map(|members| Shape::of([members.syntax().clone()]));
                    let named = name.zip(shape);
                    module
                        .effects
                        .extend(named.map(|(name, shape)| (name.text().to_owned(), shape)));
                }
                Item::Extern(functions) => {
                    let names = Shape::of([functions.syntax().clone()]).names;
                    module.taken.extend(names);
                }
                Item::Fn(_)
                | Item::Trait(_)
                | Item::Impl(_)
                | Item::BuiltInType(_)
                | Item::Const(_)
                | Item::Test(_) => {}
            }
        }
        module
    }
}

/// What decides how a value of a type lies in the memory: its fields or its variants, or the type that it stands for.
fn parts(declared: &TypeDecl) -> Shape {
    let fields = declared.fields().map(|fields| fields.syntax().clone());
    let alias = declared.alias().map(|alias| alias.syntax().clone());
    let variants = declared.variants().map(|variant| variant.syntax().clone());
    Shape::of(fields.into_iter().chain(alias).chain(variants))
}

impl Shape {
    fn of(parts: impl IntoIterator<Item = SyntaxNode>) -> Shape {
        let (mut words, mut names) = (Vec::new(), BTreeSet::new());
        for part in parts {
            let tokens =
                asterion_syntax::descendant_tokens(&part).filter(|token| !token.kind().is_trivia());
            words.extend(tokens.map(|token| token.text().to_owned()));
            let types = part.descendants().filter_map(TypeName::cast);
            let found = types.filter_map(|ty| ty.name());
            names.extend(found.map(|name| name.text().to_owned()));
        }
        Shape {
            text: words.join(" "),
            names,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Known, Module, lines};

    // [ARC-18]
    #[test]
    fn each_type_that_an_effect_leads_to_has_a_line_and_no_other() {
        let modules = [
            ("prelude", "pub import std/option (Option)\n"),
            ("option", "pub type Option[T] = Some(T) | None\n"),
            (
                "net",
                "pub import std/net/inner (Settings)\n\
                 import std/core (Other)\n\
                 pub effect Net {\n  /// Opens it.\n  fn open(with: Settings) -> Option[i32]\n}\n\
                 pub effect Far { fn go(to: Other) -> Unit }\n",
            ),
            (
                "net/inner",
                "/// How.\npub type Settings = {\n  most: usize, // At most.\n  kind: Kind }\ntype Kind = Fast | Slow\n\
                 type Fast = { no: i32 }\n",
            ),
            ("core", "pub type Other = { a: i32 }\ntype Kind = One\n"),
            (
                "cell",
                "extern \"intrinsic\" { fn cell_get(cell: Cell) -> i32 does () }\ntype Cell = { at: i32 }\n",
            ),
        ];
        let modules = modules.map(|(path, text)| (path.to_owned(), Module::of(text)));
        let effects = [Known {
            module: "std/net",
            name: "Net",
        }];
        let found: Vec<_> = lines(&BTreeMap::from(modules), &effects)
            .into_iter()
            .collect();
        assert_eq!(
            found,
            [
                "cell Cell { at : i32 }",
                "net Net { fn open ( with : Settings ) -> Option [ i32 ] }",
                "net/inner Kind Fast | Slow",
                "net/inner Settings { most : usize , kind : Kind }",
                "option Option Some ( T ) | None",
            ]
        );
    }
}
