//! What a module offers to others.

use asterion_spec::OnlyOn;
use asterion_syntax::ast::{AstNode, TypeDecl};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::members;
use crate::names::Names;
use crate::written;

/// The source of a module.
#[derive(Debug, Clone, Copy)]
pub struct ModuleText<'text> {
    /// The package that it is in, or nothing for the program itself, whose modules are imported
    /// without its name.
    pub package: &'text str,
    /// How others import it, such as `std/core/list`.
    pub path: &'text str,
    /// Its code.
    pub text: &'text str,
}

/// The documentation of a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    /// How others import it, such as `std/core/list`. The prelude, which nobody imports, is `prelude`.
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
    /// A type whose content only its module knows, or that is built into the language.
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
    /// The names of the variants of a type that others can see.
    pub(crate) variants: Vec<String>,
    /// The types that implement a trait.
    pub(crate) types: Vec<String>,
    /// Where it comes from, if the module only passes it on.
    pub(crate) passed_on: Option<PassedOn>,
    /// The type that it is called on or with, if it is a function in a part of an index, which others
    /// cannot import (MOD-40).
    pub(crate) of: Option<String>,
    /// The type that code writes before a function which others can also import, such as `Regex` for
    /// `find`, because it takes one first. `None` for one that is called with the name of its module.
    pub(crate) written_with: Option<String>,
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
    /// Who has to know it.
    pub(crate) role: Role,
}

/// Who has to know an operation of an effect or a function of a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// Who calls the operation, or who writes the trait for a type.
    Own,
    /// Who calls the function: a type gets it from the trait and does not have to write it (TYP-70).
    Given,
    /// Who writes a handler. Programs do not call the operation.
    ForHandlers,
}

impl Module {
    /// The last part of the path, which code writes before the names of the module: `list` for
    /// `std/core/list`.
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
    /// The effect whose operations are here, and no items then.
    pub(crate) effect: Option<&'module Item>,
}

impl<'module> Group<'module> {
    fn new(heading: String, items: Vec<&'module Item>) -> Self {
        Self {
            heading,
            text: String::new(),
            items,
            effect: None,
        }
    }

    /// The operations that programs call.
    pub(crate) fn operations(&self) -> impl Iterator<Item = &'module Member> + use<'module> {
        let members = self.effect.into_iter().flat_map(|effect| &effect.members);
        members.filter(|member| member.role != Role::ForHandlers)
    }
}

/// The headings of declarations that are no functions and in no group of an index.
const KINDS: [(&str, &[Kind]); 4] = [
    ("Types", &[Kind::Type, Kind::Opaque]),
    ("Effects", &[Kind::Effect]),
    ("Traits", &[Kind::Trait]),
    ("Values", &[Kind::Value]),
];

/// How the comment of something begins that only a handler of an effect needs.
const FOR_HANDLERS: &str = "For a handler of ";

/// What the comment of an effect says if programs do not call its operations.
const OPERATIONS_FOR_HANDLERS: &str = "Its operations are for a handler";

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
            effect: None,
        });
        groups.collect()
    }

    /// The functions that are called on or with a type of this module.
    pub(crate) fn functions_of(&self, ty: &Item) -> Option<Group<'_>> {
        let heading = format!("Functions of `{}`", ty.name);
        let mut sections = self.sections().into_iter();
        let section = sections.find(|section| ty.is_type() && section.heading == heading);
        // An index can have more of them, which it passes on by name.
        let section = section.map(|mut section| {
            let more = self.items.iter().filter(|item| {
                item.kind == Kind::Function
                    && item.of.is_none()
                    && item.written_with.as_ref() == Some(&ty.name)
            });
            let more: Vec<_> = more
                .filter(|item| !section.items.iter().any(|own| own.name == item.name))
                .collect();
            section.items.extend(more);
            section
        });
        section.or_else(|| {
            let own = self.items.iter().filter(|item| {
                // Those that use an effect are called after the module.
                let is_its = if ty.kind == Kind::Effect {
                    item.written_with.is_none()
                        && item.of.is_none()
                        && written::has(&item.code, &ty.name)
                } else {
                    item.written_with.as_ref() == Some(&ty.name)
                };
                item.kind == Kind::Function && is_its
            });
            let own: Vec<_> = own.collect();
            (ty.is_type() && !own.is_empty()).then(|| Group::new(heading, own))
        })
    }

    /// The declarations that are in no group.
    pub(crate) fn others(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| item.heading().is_none())
    }

    /// What a page shows, in this order: the groups that an index names, the functions that are called with the
    /// name of the module, those of each type, and then the types and the rest.
    pub(crate) fn sections(&self) -> Vec<Group<'_>> {
        let (of_types, mut sections): (Vec<_>, Vec<_>) = self
            .groups()
            .into_iter()
            .partition(|group| group.items.iter().any(|item| item.of.is_some()));
        let others = || self.others().filter(|item| !item.is_for_handlers());
        let mut by_type = of_types;
        let mut own = Vec::new();
        let functions = others().filter(|item| item.kind == Kind::Function);
        for item in functions {
            let Some(ty) = &item.written_with else {
                own.push(item);
                continue;
            };
            let heading = format!("Functions of `{ty}`");
            match by_type.iter_mut().find(|group| group.heading == heading) {
                Some(group) => group.items.push(item),
                None => by_type.push(Group::new(heading, vec![item])),
            }
        }
        if !own.is_empty() {
            sections.push(Group::new("Functions".to_owned(), own));
        }
        let effects = self.items.iter().filter(|item| item.kind == Kind::Effect);
        let effects = effects.filter(|item| !item.is_for_handlers());
        sections.extend(effects.map(|effect| Group {
            effect: Some(effect),
            ..Group::new(format!("Operations of `{}`", effect.name), Vec::new())
        }));
        sections.extend(by_type);
        for (heading, kinds) in KINDS {
            let items: Vec<_> = others().filter(|item| kinds.contains(&item.kind)).collect();
            if !items.is_empty() {
                sections.push(Group::new(heading.to_owned(), items));
            }
        }
        for section in &mut sections {
            section.items.retain(|item| !item.is_for_handlers());
        }
        sections.retain(|it| !it.items.is_empty() || it.operations().next().is_some());
        sections
    }

    /// What only a handler of an effect needs. A page has only the names of it.
    pub(crate) fn for_handlers(&self) -> Vec<&Item> {
        self.items
            .iter()
            .filter(|item| item.is_for_handlers())
            .collect()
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

    /// Whether only a handler of an effect needs it, as its comment says at the start.
    pub(crate) fn is_for_handlers(&self) -> bool {
        self.comment.starts_with(FOR_HANDLERS)
    }

    /// Notes which operations of an effect are only for its handler: all if its comment says so, and otherwise
    /// those that take or give one of the types `inner`, which only a handler needs.
    pub(crate) fn note_operations(&mut self, inner: &[String]) {
        // The comment can go on in the next line there.
        let words: Vec<_> = self.comment.split_whitespace().collect();
        let all = words.join(" ").contains(OPERATIONS_FOR_HANDLERS);
        if self.kind != Kind::Effect {
            return;
        }
        for member in &mut self.members {
            let mut words = member.code.split(|letter: char| !letter.is_alphanumeric());
            if all || words.any(|word| inner.iter().any(|name| name == word)) {
                member.role = Role::ForHandlers;
            }
        }
    }

    /// Whether it is a type, an effect, or a trait, which share their names.
    pub(crate) fn is_type(&self) -> bool {
        !matches!(self.kind, Kind::Function | Kind::Value)
    }
}

/// The comment above a declaration, and then its other names.
pub(crate) fn comment(node: &SyntaxNode) -> String {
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
            Kind::Trait => members::without_bodies(node, &format!("pub {without_pub}"), text),
        },
        traits,
        members: members::members(node, text),
        variants: members::variants(node),
        types: Vec::new(),
        passed_on: None,
        of: None,
        written_with: None,
    })
}

pub(crate) fn kind(node: &SyntaxNode) -> Option<Kind> {
    let of_type = if is_opaque(node) {
        Kind::Opaque
    } else {
        Kind::Type
    };
    let kinds = [
        (SyntaxKind::Fn, Kind::Function),
        (SyntaxKind::Const, Kind::Value),
        (SyntaxKind::TypeDecl, of_type),
        (SyntaxKind::BuiltInType, Kind::Opaque),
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

/// Which target has a module, such as `std/crypto/keys`, or its effects, if only one has them.
pub(crate) fn place(module: &str) -> Option<String> {
    let program = |target| match target {
        "browser" => "in the browser",
        _ => "in native programs",
    };
    if let Some(target) = OnlyOn::target_of(module) {
        return Some(format!("Works only {}.", program(target)));
    }
    let rows = OnlyOn::ALL.iter();
    let rows: Vec<_> = rows
        .filter(|row| row.module == module && row.effect.is_some())
        .collect();
    let program = program(rows.first()?.target);
    let effects = rows.iter().filter_map(|row| row.effect);
    let effects: Vec<_> = effects.map(|effect| format!("`{effect}`")).collect();
    let (last, before) = effects.split_last()?;
    Some(match before {
        [] => format!("{last} works only {program}."),
        [first] => format!("{first} and {last} work only {program}."),
        before => format!("{}, and {last} work only {program}.", before.join(", ")),
    })
}

/// The text of a declaration up to where its code begins, without the comments before it.
pub(crate) fn shown<'text>(node: &SyntaxNode, text: &'text str) -> Option<&'text str> {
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
        Kind::Value => equals()?,
        // One that is built into the language is made of nothing that code could write.
        Kind::Opaque => equals().unwrap_or(end),
        Kind::Type | Kind::Effect | Kind::Trait => end,
    })
}

#[cfg(test)]
mod tests {
    use super::{Item, Kind, Module, ModuleText, place};

    #[test]
    fn the_target_of_a_module_is_said_in_a_sentence() {
        let text = "`HttpServer` and `HttpStream` work only in native programs.";
        assert_eq!(place("std/net/http").as_deref(), Some(text));
        let text = "Works only in the browser.";
        assert_eq!(place("std/web/page/browser").as_deref(), Some(text));
    }

    fn read(text: &str) -> Module {
        let module = ModuleText {
            package: "std",
            path: "std/time",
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
