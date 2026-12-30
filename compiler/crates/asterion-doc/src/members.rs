//! What a trait or an effect has: its functions or its operations.

use asterion_syntax::ast::{AstNode, Extern, Fn, MemberList, TypeDecl};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::modules::{self, Kind, Member, Role};

/// The nodes of a file that can declare something: also the types that are built into the language, which
/// stand in a block (TYP-105).
pub(crate) fn declarations(file: &SyntaxNode) -> impl Iterator<Item = SyntaxNode> {
    file.children().flat_map(|node| {
        let block = Extern::cast(node.clone()).and_then(|block| block.members());
        let types = block.iter().flat_map(MemberList::built_in);
        let types: Vec<_> = types.map(|ty| ty.syntax().clone()).collect();
        types.into_iter().chain([node])
    })
}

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

/// A function of a trait, or an operation.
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
