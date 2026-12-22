//! The page that lists what the standard library offers.

use std::fmt::Write;

use asterion_syntax::ast::{AstNode, TypeDecl};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use super::rules::{OnlyOn, only_on};
use super::traits::Traits;
use crate::Result;
use crate::files::{Repository, TextFile};
use crate::spec::Rule;

const START: &str = "\
# The standard library

What every program can use, module by module: each public type, effect, trait, and function with \
the comment above it. Under each type, `Traits:` lists the public traits that it implements, \
derived or written anywhere in the library. A function of the module of a type is called on a value, so `text.trim()` \
is `trim` of `std/string` (`[EXP-39]`). For the page library `ui` of the examples, see \
[its page](6-ui.md).

This page is generated from `stdlib/src/` by `cargo xtask codegen`. Do not edit it.
";

const UI_START: &str = "\
# The page library `ui`

What the pages of the examples use, module by module: each public type, effect, trait, and \
function with the comment above it. `ui` is an example package of the repository, not part of the \
standard library, and a package that uses it names it under `[dependencies]` and `[trust]` as \
part 8 of [the language](1-language.md) says. Under each type, `Traits:` lists the public traits \
that it implements. A function of the module of a type is called on a value, so `page.div` is \
called as `page.div { ... }` (`[EXP-39]`).

This page is generated from `examples/ui/src/` by `cargo xtask codegen`. Do not edit it.
";

/// The public declarations of a module, by kind.
#[derive(Default)]
struct Items {
    /// Each opaque type as a line of the page.
    opaque: Vec<String>,
    /// Types, effects, and traits as code.
    declarations: Vec<String>,
    /// Functions as code, without `pub` and without what they do.
    functions: Vec<String>,
}

/// How one page is made from a folder of modules.
struct Listing<'folder> {
    /// The folder with the modules.
    folder: &'folder str,
    /// What the modules are below, as `std` or `ui`.
    prefix: &'folder str,
    /// The heading of the page.
    start: &'folder str,
    /// Whether the prelude comes first, and is named as the prelude.
    prelude_first: bool,
    /// Which targets have a module, for the standard library (PKG-03).
    rules: &'folder [Rule],
}

/// The whole page of the standard library. `rules` say which targets have a module (PKG-03).
pub(super) fn page(repository: &Repository, rules: &[Rule]) -> Result<String> {
    let listing = Listing {
        folder: "stdlib/src",
        prefix: "std",
        start: START,
        prelude_first: true,
        rules,
    };
    page_with(repository, &listing)
}

/// The whole page of the example page library `ui`.
pub(super) fn ui_page(repository: &Repository) -> Result<String> {
    let listing = Listing {
        folder: "examples/ui/src",
        prefix: "ui",
        start: UI_START,
        prelude_first: false,
        rules: &[],
    };
    page_with(repository, &listing)
}

/// The page of every module in the folder of `listing`.
fn page_with(repository: &Repository, listing: &Listing<'_>) -> Result<String> {
    let mut out = String::from(listing.start);
    let mut files = repository.files(listing.folder, "ast")?;
    files.retain(|file| !file.path.ends_with("_test.ast"));
    if listing.prelude_first {
        // The prelude comes first, because every program has it.
        files.sort_by_key(|file| !file.path.ends_with("/prelude.ast"));
    }
    let traits = Traits::collect(files.iter().map(|file| file.text.as_str()));
    for TextFile { path, text } in files {
        let name = path.strip_prefix(listing.folder).unwrap_or(&path);
        let name = name.trim_start_matches('/');
        let name = name.strip_suffix(".ast").unwrap_or(name);
        let items = items(&text, &traits);
        if listing.prelude_first && name == "prelude" {
            out.push_str("\n## The prelude: what needs no import\n");
        } else {
            write!(out, "\n## `{}/{name}`\n", listing.prefix)?;
        }
        if let Some(about) = about(&text) {
            writeln!(out, "{about}")?;
        }
        if let Some(place) = place(name, listing.rules) {
            write!(out, "\n{place}\n")?;
        }
        if !items.opaque.is_empty() {
            write!(out, "\n{}\n", items.opaque.join("\n"))?;
        }
        for code in [items.declarations, items.functions] {
            if !code.is_empty() {
                write!(out, "\n```ml\n{}\n```\n", code.join("\n\n"))?;
            }
        }
    }
    Ok(out)
}

/// Which target has the module `name`, such as `crypto/digest`, or its effects, if only one
/// has them.
fn place(name: &str, rules: &[Rule]) -> Option<String> {
    let module = format!("std/{name}");
    let rows = only_on(rules).into_iter();
    let rows: Vec<_> = rows.filter(|row| row.module == module).collect();
    let OnlyOn { target, .. } = rows.first()?;
    let program = match *target {
        "browser" => "in the browser",
        _ => "in native programs",
    };
    let effects = rows.iter().filter_map(|row| row.effect);
    let effects: Vec<_> = effects.map(|effect| format!("`{effect}`")).collect();
    Some(match effects.split_last() {
        None => format!("Works only {program} (`[PKG-03]`)."),
        Some((last, before)) => format!(
            "{}, and {last} work only {program} (`[PKG-03]`).",
            before.join(", ")
        ),
    })
}

/// What the comment at the top of a module says about the module. A `///` comment there is about
/// the module only if an empty line follows it.
fn about(text: &str) -> Option<String> {
    let comment = |line: &&str| line.starts_with("//!") || line.starts_with("///");
    let lines: Vec<&str> = text.lines().take_while(comment).collect();
    let after = text.lines().nth(lines.len()).unwrap_or_default();
    let first = lines.first()?;
    if first.starts_with("///") && !after.trim().is_empty() {
        return None;
    }
    let words: Vec<&str> = lines
        .iter()
        .map(|line| line.get(3..).unwrap_or_default().trim())
        .collect();
    let separator = if words.iter().any(|word| word.starts_with("```")) {
        "\n"
    } else {
        " "
    };
    Some(words.join(separator))
}

/// The public declarations of a module, each with its comment and without its code. A type is
/// followed by the traits it implements.
fn items(text: &str, traits: &Traits) -> Items {
    let parsed = asterion_syntax::parse(text);
    let is_public = |node: &SyntaxNode| {
        let mut children = node.children();
        children.any(|child| {
            child.kind() == SyntaxKind::Visibility
                && !asterion_syntax::child_tokens(&child)
                    .any(|token| token.kind() == SyntaxKind::LParen)
        })
    };
    let mut items = Items::default();
    for node in parsed.syntax().children().filter(is_public) {
        let Some(shown) = shown(&node, text) else {
            continue;
        };
        let comment = comment(&node, text);
        let implemented = type_name(&node).and_then(|name| traits.line(&name));
        if node.kind() == SyntaxKind::Fn {
            let signature = shown.strip_prefix("pub ").unwrap_or(shown);
            items.functions.push(format!("{comment}{signature}"));
        } else if is_opaque(&node) {
            // The name with its parameters, such as `Map[K, V]`.
            let name = shown.split_once("type ").map_or(shown, |(_, name)| name);
            let words = comment.replace("/// ", "").replace("///", "");
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
            let listed = implemented.map(|line| {
                let quoted: Vec<String> =
                    line.split(", ").map(|name| format!("`{name}`")).collect();
                format!(" Traits: {}.", quoted.join(", "))
            });
            let listed = listed.unwrap_or_default();
            let line = format!("- `{name}`, an opaque type. {words}{listed}");
            items.opaque.push(line);
        } else if let Some(implemented) = implemented {
            let declaration = format!("{comment}{shown}\n// Traits: {implemented}");
            items.declarations.push(declaration);
        } else {
            items.declarations.push(format!("{comment}{shown}"));
        }
    }
    items
}

/// The text of a declaration up to where its code begins, without the comment at its start.
fn shown<'text>(node: &SyntaxNode, text: &'text str) -> Option<&'text str> {
    let start = usize::from(node.text_range().start());
    let whole = text.get(start..cut(node)?)?;
    let comment = comment(node, text);
    Some(whole.get(comment.len()..)?.trim())
}

/// The `///` lines at the start of a declaration, each with its line end.
fn comment<'text>(node: &SyntaxNode, text: &'text str) -> &'text str {
    let start = usize::from(node.text_range().start());
    let whole = text.get(start..).unwrap_or_default();
    let is_comment = |line: &&str| line.trim_start().starts_with("///");
    let lines = whole.split_inclusive('\n').take_while(is_comment);
    let length: usize = lines.map(str::len).sum();
    whole.get(..length).unwrap_or_default()
}

/// The name of a type that a node declares, without its type parameters.
fn type_name(node: &SyntaxNode) -> Option<String> {
    let declared = TypeDecl::cast(node.clone())?;
    Some(declared.name()?.text().to_owned())
}

fn is_opaque(node: &SyntaxNode) -> bool {
    asterion_syntax::child_tokens(node).any(|token| token.kind() == SyntaxKind::OpaqueKw)
}

/// Where the part of a declaration that is shown ends. A function ends before its code, and an
/// opaque type before what it is made of. Other kinds of declarations are not shown.
fn cut(node: &SyntaxNode) -> Option<usize> {
    let end = usize::from(node.text_range().end());
    let before = |kind: SyntaxKind| {
        let child = node.children().find(|child| child.kind() == kind);
        child.map(|child| usize::from(child.text_range().start()))
    };
    let token =
        |kind: SyntaxKind| asterion_syntax::child_tokens(node).find(|token| token.kind() == kind);
    let kind = node.kind();
    if kind == SyntaxKind::Fn {
        // A body that is one expression starts at its `=`.
        let equals = token(SyntaxKind::Eq).map(|equals| usize::from(equals.text_range().start()));
        Some(equals.or_else(|| before(SyntaxKind::Block)).unwrap_or(end))
    } else if kind == SyntaxKind::TypeDecl && is_opaque(node) {
        Some(usize::from(token(SyntaxKind::Eq)?.text_range().start()))
    } else {
        let is_whole = [SyntaxKind::TypeDecl, SyntaxKind::Effect, SyntaxKind::Trait];
        is_whole.contains(&kind).then_some(end)
    }
}

#[cfg(test)]
mod tests {
    use super::super::traits::Traits;
    use super::{about, items};

    #[test]
    fn a_function_is_shown_without_its_code() {
        let text = "/// Adds one.\npub fn next(number: i32) -> i32 { number + 1 }\n\n\
                    /// Package helper.\npub(pkg) fn inside() -> i32 { 1 }\n\n\
                    fn hidden() -> i32 { 1 }\n";
        let expected = ["/// Adds one.\nfn next(number: i32) -> i32"];
        assert_eq!(items(text, &Traits::default()).functions, expected);
    }

    // [EXP-26]
    #[test]
    fn a_function_with_equals_is_shown_without_its_code() {
        let text = "/// Adds one.\npub fn next(number: i32) -> i32 =\n  number + 1\n";
        let expected = ["/// Adds one.\nfn next(number: i32) -> i32"];
        assert_eq!(items(text, &Traits::default()).functions, expected);
    }

    #[test]
    fn an_opaque_type_is_shown_without_what_it_is_made_of() {
        let text = "//! Time.\n\n/// A moment.\npub opaque type Time = i64\n  deriving (Eq)\n\n\
                    /// A day.\npub type Day = | Day(i32)\n";
        let found = items(text, &Traits::default());
        assert_eq!(found.opaque, ["- `Time`, an opaque type. A moment."]);
        assert_eq!(
            found.declarations,
            ["/// A day.\npub type Day = | Day(i32)"]
        );
        assert_eq!(about(text).as_deref(), Some("Time."));
    }

    #[test]
    fn a_type_is_followed_by_its_traits() {
        let prelude = "pub trait Eq {}\npub trait Display {}\n";
        let text = "/// A moment.\npub opaque type Time[K, V] = i64\n  deriving (Eq)\n\n\
                    /// A day.\npub type Day = | Day(i32)\n\n\
                    impl Display for Day { fn display(self) -> String { \"\" } }\n";
        let found = items(text, &Traits::collect([prelude, text].into_iter()));
        let opaque = "- `Time[K, V]`, an opaque type. A moment. Traits: `Eq`.";
        assert_eq!(found.opaque, [opaque]);
        let day = "/// A day.\npub type Day = | Day(i32)\n// Traits: Display";
        assert_eq!(found.declarations, [day]);
    }

    #[test]
    fn a_comment_directly_above_a_declaration_is_not_about_the_module() {
        assert_eq!(about("/// Adds one.\npub fn next() -> i32 { 1 }\n"), None);
        let about_module = about("/// Lists.\n\npub fn next() -> i32 { 1 }\n");
        assert_eq!(about_module.as_deref(), Some("Lists."));
    }
}
