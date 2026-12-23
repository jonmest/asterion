//! What a module offers to others.

use asterion_spec::OnlyOn;
use asterion_syntax::ast::{AstNode, Fn, TypeDecl};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::names::Names;

/// The source of a module.
#[derive(Debug, Clone, Copy)]
pub struct ModuleText<'text> {
    /// The package that it is in, or nothing for the program itself, whose modules are imported
    /// without its name.
    pub package: &'text str,
    /// How others import it, such as `std/list`.
    pub path: &'text str,
    /// Its code.
    pub text: &'text str,
}

/// The documentation of a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// How others import it, such as `std/list`. The prelude, which nobody imports, is `prelude`.
    pub path: String,
    /// What the comment at its top says, as Markdown. Empty if there is none.
    pub about: String,
    /// Where it works, if that is not everywhere (PKG-03).
    pub place: Option<String>,
    /// What others can import from it: what it passes on (MOD-33), in the order of its imports, and
    /// then its public declarations, in the order of the code.
    pub items: Vec<Item>,
    /// What the names in its code mean.
    pub(crate) names: Names,
}

/// What a declaration is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A record, a sum type, or another name for a type.
    Type,
    /// A type whose content only its module knows.
    Opaque,
    /// An effect.
    Effect,
    /// A trait.
    Trait,
    /// A function.
    Function,
    /// A value outside of functions.
    Value,
}

/// A public declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// What it is.
    pub kind: Kind,
    /// Its name, such as `map`.
    pub name: String,
    /// The comment above it, as Markdown. Empty if there is none.
    pub comment: String,
    /// What people may call it instead (MOD-32).
    pub other_names: Vec<String>,
    /// The declaration without what only its module has to know: the body of a function, and the
    /// content of an opaque type.
    pub code: String,
    /// The public traits that a type implements.
    pub traits: Vec<String>,
    /// The operations of an effect, or the functions of a trait.
    pub members: Vec<Member>,
    /// The types that implement a trait.
    pub(crate) types: Vec<String>,
    /// Where it comes from, if the module only passes it on.
    pub(crate) passed_on: Option<PassedOn>,
    /// The type that it is called on or with, if it is a function in a part of an index, which others
    /// cannot import (MOD-40).
    pub(crate) of: Option<String>,
}

/// What is known of a declaration that an index passes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PassedOn {
    /// The comment above the import that starts its group. Empty before the first one.
    pub(crate) heading: String,
    /// The modules that it goes through, from the one that declares it.
    pub(crate) homes: Vec<String>,
    /// What the names in its code mean, which is in the module that declares it.
    pub(crate) names: Names,
}

/// An operation of an effect, or a function of a trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Its name, such as `read`.
    pub name: String,
    /// The comment above it, as Markdown.
    pub comment: String,
    /// What people may call it instead (MOD-32).
    pub other_names: Vec<String>,
    /// Its signature.
    pub code: String,
    /// Whether a type gets it from the trait and does not have to write it (TYP-70).
    pub(crate) is_given: bool,
}

impl Module {
    /// The last part of the path, which code writes before the names of the module: `list` for
    /// `std/list`.
    #[must_use]
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

/// Some of the declarations of a module, under a heading.
pub(crate) struct Group<'module> {
    pub(crate) heading: String,
    /// What the comment says after its first paragraph.
    pub(crate) text: String,
    pub(crate) items: Vec<&'module Item>,
}

/// The headings of declarations that are in no group of an index.
const KINDS: [(&str, &[Kind]); 5] = [
    ("Types", &[Kind::Type, Kind::Opaque]),
    ("Effects", &[Kind::Effect]),
    ("Traits", &[Kind::Trait]),
    ("Values", &[Kind::Value]),
    ("Functions", &[Kind::Function]),
];

impl Module {
    /// The groups that an index makes (CMD-06), without what is in none of them.
    pub(crate) fn groups(&self) -> Vec<Group<'_>> {
        let mut groups: Vec<(&str, Vec<&Item>)> = Vec::new();
        for item in &self.items {
            let Some(comment) = item.heading() else {
                continue;
            };
            match groups.last_mut() {
                Some((last, items)) if *last == comment => items.push(item),
                _ => groups.push((comment, vec![item])),
            }
        }
        let groups = groups.into_iter().map(|(comment, items)| Group {
            heading: summary(comment),
            text: comment
                .split_once("\n\n")
                .map_or(String::new(), |(_, text)| text.to_owned()),
            items,
        });
        groups.collect()
    }

    /// The declarations that are in no group.
    pub(crate) fn others(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| item.heading().is_none())
    }

    /// The groups, and then the others by what they are.
    pub(crate) fn sections(&self) -> Vec<Group<'_>> {
        let mut sections = self.groups();
        for (heading, kinds) in KINDS {
            let items = self.others().filter(|item| kinds.contains(&item.kind));
            let items: Vec<_> = items.collect();
            if !items.is_empty() {
                sections.push(Group {
                    heading: heading.to_owned(),
                    text: String::new(),
                    items,
                });
            }
        }
        sections
    }
}

impl Item {
    /// The type that code writes before a function which nobody can import, as `Date` in
    /// `Date.parse(text)` (MOD-40).
    #[must_use]
    pub fn is_written_with(&self) -> Option<&str> {
        self.of.as_deref()
    }

    /// The comment that starts its group in an index, if it is in one.
    fn heading(&self) -> Option<&str> {
        let passed_on = self.passed_on.as_ref()?;
        Some(&*passed_on.heading).filter(|heading| !heading.is_empty())
    }

    /// Whether it is a type, an effect, or a trait, which share their names.
    pub(crate) fn is_type(&self) -> bool {
        !matches!(self.kind, Kind::Function | Kind::Value)
    }
}

/// The comment above a declaration, and then its other names.
fn comment(node: &SyntaxNode) -> String {
    let comment = asterion_syntax::documentation(node);
    match also_known_as(&asterion_syntax::other_names(node)) {
        Some(others) if comment.is_empty() => others,
        Some(others) => format!("{comment}\n\n{others}"),
        None => comment,
    }
}

/// A sentence with the other names of something, if it has any.
pub(crate) fn also_known_as(others: &[String]) -> Option<String> {
    let others: Vec<_> = others.iter().map(|other| format!("`{other}`")).collect();
    (!others.is_empty()).then(|| format!("Also known as {}.", others.join(", ")))
}

/// The first paragraph of a comment on one line.
pub(crate) fn summary(comment: &str) -> String {
    let lines = comment.lines().map(str::trim);
    let first = lines.skip_while(|line| line.is_empty());
    let first: Vec<_> = first.take_while(|line| !line.is_empty()).collect();
    first.join(" ")
}

pub(crate) fn item(node: &SyntaxNode, text: &str, traits: Vec<String>) -> Option<Item> {
    let kind = kind(node)?;
    let code = shown(node, text)?;
    // What an index passes on has `pub(pkg)` in its own module, and is for everyone here (MOD-34).
    let without_pub = code.strip_prefix("pub(pkg) ");
    let without_pub = without_pub.or_else(|| code.strip_prefix("pub "));
    let without_pub = without_pub.unwrap_or(code);
    Some(Item {
        kind,
        name: name(node)?,
        comment: comment(node),
        other_names: asterion_syntax::other_names(node),
        code: match kind {
            Kind::Function | Kind::Value => without_pub.to_owned(),
            Kind::Type | Kind::Opaque | Kind::Effect => format!("pub {without_pub}"),
            Kind::Trait => without_bodies(node, &format!("pub {without_pub}"), text),
        },
        traits,
        members: members(node, text),
        types: Vec::new(),
        passed_on: None,
        of: None,
    })
}

fn kind(node: &SyntaxNode) -> Option<Kind> {
    let of_type = if is_opaque(node) {
        Kind::Opaque
    } else {
        Kind::Type
    };
    let kinds = [
        (SyntaxKind::Fn, Kind::Function),
        (SyntaxKind::Const, Kind::Value),
        (SyntaxKind::TypeDecl, of_type),
        (SyntaxKind::Effect, Kind::Effect),
        (SyntaxKind::Trait, Kind::Trait),
    ];
    let mut kinds = kinds.into_iter();
    let (_, kind) = kinds.find(|(syntax, _)| *syntax == node.kind())?;
    Some(kind)
}

/// The name that a node declares.
pub(crate) fn name(node: &SyntaxNode) -> Option<String> {
    let is_name = |kind| [SyntaxKind::LowerIdent, SyntaxKind::UpperIdent].contains(&kind);
    let mut tokens = asterion_syntax::child_tokens(node);
    let name = tokens.find(|token| is_name(token.kind()))?;
    Some(name.text().to_owned())
}

/// The operations of an effect, or the functions of a trait. Other nodes have none.
fn members(node: &SyntaxNode, text: &str) -> Vec<Member> {
    if !matches!(kind(node), Some(Kind::Effect | Kind::Trait)) {
        return Vec::new();
    }
    let members = functions(node).filter_map(|function| {
        let node = function.syntax();
        let code = shown(node, text)?;
        Some(Member {
            name: name(node)?,
            comment: comment(node),
            other_names: asterion_syntax::other_names(node),
            code: without_indent(code, column(text, code)),
            is_given: has_body(node),
        })
    });
    members.collect()
}

/// The operations of an effect, or the functions of a trait, as they are in its code.
fn functions(node: &SyntaxNode) -> impl Iterator<Item = Fn> {
    let lists = node.children();
    let lists = lists.filter(|child| child.kind() == SyntaxKind::MemberList);
    lists.flat_map(|list| list.children().filter_map(Fn::cast))
}

fn has_body(function: &SyntaxNode) -> bool {
    let mut parts = function.children();
    parts.any(|part| part.kind() == SyntaxKind::Block)
}

/// The code of a trait without the bodies of its functions, which `text` has.
fn without_bodies(node: &SyntaxNode, code: &str, text: &str) -> String {
    let mut code = code.to_owned();
    let with_body = functions(node).filter(|function| has_body(function.syntax()));
    for function in with_body {
        let range = function.syntax().text_range();
        let whole = text.get(range.start().into()..range.end().into());
        let signature = shown(function.syntax(), text);
        if let (Some(whole), Some(signature)) = (whole, signature)
            && let Some((before, _)) = whole.split_once(signature)
        {
            code = code.replacen(whole, &format!("{before}{signature}"), 1);
        }
    }
    code
}

/// The column in which `code` starts, which is a part of `text`.
fn column(text: &str, code: &str) -> usize {
    let before = text.split_once(code).map_or("", |(before, _)| before);
    before.len() - before.rfind('\n').map_or(0, |at| at + 1)
}

/// Code that starts in the column `indent`, as if it started at the left.
fn without_indent(code: &str, indent: usize) -> String {
    let lines = code.lines().enumerate().map(|(number, line)| match number {
        0 => line,
        _ => line.get(indent..).unwrap_or_default(),
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// What the comment at the top of a module says about the module. A comment there is about the
/// module only if an empty line follows it (LEX-05).
pub(crate) fn about(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .take_while(|line| line.starts_with("///"))
        .collect();
    let after = text.lines().nth(lines.len()).unwrap_or_default();
    if !after.trim().is_empty() {
        return String::new();
    }
    let lines = lines.into_iter().map(|line| {
        let line = line.strip_prefix("///").unwrap_or(line);
        line.strip_prefix(' ').unwrap_or(line)
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Which target has a module, such as `std/crypto/digest`, or its effects, if only one has them.
pub(crate) fn place(module: &str) -> Option<String> {
    let rows: Vec<_> = (OnlyOn::ALL.iter())
        .filter(|row| row.module == module)
        .collect();
    let program = match rows.first()?.target {
        "browser" => "in the browser",
        _ => "in native programs",
    };
    let effects = rows.iter().filter_map(|row| row.effect);
    let effects: Vec<_> = effects.map(|effect| format!("`{effect}`")).collect();
    Some(match effects.split_last() {
        None => format!("Works only {program}."),
        Some((only, [])) => format!("{only} works only {program}."),
        Some((last, before)) => {
            format!("{}, and {last} work only {program}.", before.join(", "))
        }
    })
}

/// The text of a declaration up to where its code begins, without the comments before it.
fn shown<'text>(node: &SyntaxNode, text: &'text str) -> Option<&'text str> {
    let mut tokens = asterion_syntax::descendant_tokens(node);
    let first = tokens.find(|token| !token.kind().is_trivia())?;
    let start = usize::from(first.text_range().start());
    Some(text.get(start..cut(node)?)?.trim())
}

/// The name of a type that a node declares.
pub(crate) fn type_name(node: &SyntaxNode) -> Option<String> {
    let declared = TypeDecl::cast(node.clone())?;
    Some(declared.name()?.text().to_owned())
}

fn is_opaque(node: &SyntaxNode) -> bool {
    asterion_syntax::child_tokens(node).any(|token| token.kind() == SyntaxKind::OpaqueKw)
}

/// Where the part of a declaration that is shown ends. A function ends before its code, a value
/// before what it is, and an opaque type before what it is made of.
fn cut(node: &SyntaxNode) -> Option<usize> {
    let end = usize::from(node.text_range().end());
    let before = |kind: SyntaxKind| {
        let child = node.children().find(|child| child.kind() == kind);
        child.map(|child| usize::from(child.text_range().start()))
    };
    let equals = || {
        let mut tokens = asterion_syntax::child_tokens(node);
        let equals = tokens.find(|token| token.kind() == SyntaxKind::Eq)?;
        Some(usize::from(equals.text_range().start()))
    };
    Some(match kind(node)? {
        // A body that is one expression starts at its `=`.
        Kind::Function => equals()
            .or_else(|| before(SyntaxKind::Block))
            .unwrap_or(end),
        Kind::Value | Kind::Opaque => equals()?,
        Kind::Type | Kind::Effect | Kind::Trait => end,
    })
}

#[cfg(test)]
mod tests {
    use super::{Item, Kind, Module, ModuleText};

    fn read(text: &str) -> Module {
        let module = ModuleText {
            package: "std",
            path: "std/clock",
            text,
        };
        crate::read(&[module]).pop().unwrap()
    }

    fn shown(items: &[Item]) -> Vec<(&str, &str)> {
        let shown = items.iter().map(|item| (&*item.comment, &*item.code));
        shown.collect()
    }

    // [EXP-26]
    #[test]
    fn a_function_is_shown_without_its_code() {
        let text = "/// Adds one.\npub fn next(number: i32) -> i32 { number + 1 }\n\n\
                    /// Package helper.\npub(pkg) fn inside() -> i32 { 1 }\n\n\
                    fn hidden() -> i32 { 1 }\n\npub fn last() -> i32 =\n  1\n\n\
                    pub let most: i32 = 7\n";
        let expected = [
            ("Adds one.", "fn next(number: i32) -> i32"),
            ("", "fn last() -> i32"),
            ("", "let most: i32"),
        ];
        assert_eq!(shown(&read(text).items), expected);
    }

    #[test]
    fn an_opaque_type_is_shown_without_what_it_is_made_of() {
        let text = "pub trait Eq {}\n/// A moment.\npub opaque type Time[K] = i64\n  \
                    deriving (Eq)\n\n/// A day.\npub type Day = | Day(i32)\n";
        let items = read(text).items;
        let [_, time, day] = &*items else {
            panic!("{items:?}");
        };
        assert_eq!(
            (time.kind, &*time.code),
            (Kind::Opaque, "pub opaque type Time[K]")
        );
        assert_eq!(time.traits, ["Eq"]);
        assert_eq!(
            (day.kind, &*day.code),
            (Kind::Type, "pub type Day = | Day(i32)")
        );
    }

    // [LEX-05]
    #[test]
    fn a_comment_directly_above_a_declaration_is_not_about_the_module() {
        assert_eq!(
            read("/// Adds one.\npub fn next() -> i32 { 1 }\n").about,
            ""
        );
        assert_eq!(
            read("/// Lists.\n///\n/// More.\n\npub fn f() -> i32 { 1 }\n").about,
            "Lists.\n\nMore."
        );
    }

    #[test]
    fn the_operations_of_an_effect_have_their_own_comments() {
        let text = "pub effect Shop {\n  /// Buys\n  /// one.\n  fn buy(\n    item: i32,\n  ) -> Unit\n}\n";
        let items = read(text).items;
        let member = items.first().and_then(|item| item.members.first()).unwrap();
        assert_eq!((&*member.name, &*member.comment), ("buy", "Buys\none."));
        assert_eq!(member.code, "fn buy(\n  item: i32,\n) -> Unit");
    }

    // [MOD-32]
    #[test]
    fn other_names_are_a_sentence_of_their_own() {
        let text = "/// Leaves out some.\n/// also: drop, slice_from\n///\n/// More.\n\
                    pub fn skip() -> Unit {}\n/// also: this is text\npub fn f() -> Unit {}\n";
        let items = read(text).items;
        let [skip, other] = &*items else {
            panic!("{items:?}");
        };
        assert_eq!(skip.other_names, ["drop", "slice_from"]);
        let comment = "Leaves out some.\n\nMore.\n\nAlso known as `drop`, `slice_from`.";
        assert_eq!(skip.comment, comment);
        assert_eq!(other.comment, "also: this is text");
    }
}
