//! What a trait or an effect has: its functions or operations, and the functions beside a trait, which
//! every type with the trait has. `items.sum()` is one of the module of `Iter` (TYP-83).

use asterion_syntax::ast::{AstNode, Fn, TypeDecl};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::modules::{self, Kind, Member, Role};

/// The operations of an effect, or the functions of a trait. Other nodes have none.
pub(crate) fn members(node: &SyntaxNode, text: &str) -> Vec<Member> {
    if !matches!(modules::kind(node), Some(Kind::Effect | Kind::Trait)) {
        return Vec::new();
    }
    let members = functions(node).filter_map(|function| member(function.syntax(), text));
    // One whose name begins with `_` is only for the module of the trait.
    members
        .filter(|member| !member.name.starts_with('_'))
        .collect()
}

/// The names of the variants of a type. Those of an opaque one are only for its module.
pub(crate) fn variants(node: &SyntaxNode) -> Vec<String> {
    let ty = TypeDecl::cast(node.clone()).filter(|ty| ty.opaque().is_none());
    let variants = ty.iter().flat_map(TypeDecl::variants);
    let names = variants.filter_map(|variant| Some(variant.name()?.text().to_owned()));
    names.collect()
}

/// A function of a trait or beside one, or an operation.
fn member(node: &SyntaxNode, text: &str) -> Option<Member> {
    let code = modules::shown(node, text)?;
    Some(Member {
        name: modules::name(node)?,
        comment: modules::comment(node),
        other_names: asterion_syntax::other_names(node),
        code: without_indent(code, column(text, code)),
        role: if has_body(node) {
            Role::Given
        } else {
            Role::Own
        },
    })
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

/// The code of a trait without the bodies of its functions, which `text` has, and without those that
/// are only for the module of the trait.
pub(crate) fn without_bodies(node: &SyntaxNode, code: &str, text: &str) -> String {
    let mut code = code.to_owned();
    for function in functions(node) {
        let function = function.syntax();
        let range = function.text_range();
        let Some(whole) = text.get(range.start().into()..range.end().into()) else {
            continue;
        };
        if modules::name(function).is_none_or(|name| name.starts_with('_')) {
            // The empty line before it goes as well.
            code = code.replacen(&format!("\n\n  {}", whole.trim()), "", 1);
        } else if has_body(function)
            && let Some(signature) = modules::shown(function, text)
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

/// The public functions of a file whose first parameter has a type parameter with the trait `of` as
/// its type.
pub(crate) fn beside(file: &SyntaxNode, text: &str, of: &str) -> Vec<Member> {
    let functions = file.children().filter_map(Fn::cast);
    let beside = functions.filter(|function| is_beside(function.syntax(), of));
    let members = beside.filter_map(|function| member(function.syntax(), text));
    members.collect()
}

fn is_beside(function: &SyntaxNode, of: &str) -> bool {
    let part = |node: &SyntaxNode, kind| node.children().find(|child| child.kind() == kind);
    let is_public = part(function, SyntaxKind::Visibility).is_some();
    let (true, Some(parameters), Some(generics)) = (
        is_public,
        part(function, SyntaxKind::ParamList),
        part(function, SyntaxKind::GenericParams),
    ) else {
        return false;
    };
    let mut generics = generics.children();
    let with_bound = generics.find(|generic| {
        let bounds = asterion_syntax::descendant_tokens(generic);
        bounds.skip(1).any(|token| token.text() == of)
    });
    let first = parameters.children().next();
    let (Some(name), Some(first)) = (with_bound.and_then(|it| modules::name(&it)), first) else {
        return false;
    };
    let mut words = asterion_syntax::descendant_tokens(&first);
    words.any(|word| word.text() == name)
}
