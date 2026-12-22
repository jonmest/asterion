//! Formats a node of any kind.

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

use super::{chains, declarations};
use crate::doc::Doc;
use crate::{comments, lists};

/// Formats any node.
pub(crate) fn node(node: &SyntaxNode) -> Doc {
    let kind = node.kind();
    if kind == SyntaxKind::StringLit {
        return comments::verbatim(node);
    }
    if kind == SyntaxKind::TypeDecl {
        return declarations::type_declaration(node);
    }
    if kind == SyntaxKind::Fn {
        return declarations::function(node);
    }
    if kind == SyntaxKind::UpdateExpr {
        return lists::update(node);
    }
    if kind == SyntaxKind::ArgList {
        return lists::arguments(node);
    }
    if let Some(style) = lists::style(kind) {
        return lists::list(node, style);
    }
    if let Some(chain) = chains::chain(node) {
        return chain;
    }
    if kind == SyntaxKind::IfExpr {
        return if_expr(node).group();
    }
    spaced(node)
}

/// Formats a node by joining its parts.
pub(crate) fn spaced(node: &SyntaxNode) -> Doc {
    if comments::direct_comments(node).next().is_some() {
        return comments::verbatim(node);
    }
    join(node.kind(), node.children_with_tokens().collect())
}

/// Joins parts of a node of kind `parent` with spaces where they belong. Doc comments get their own
/// lines.
pub(crate) fn join(parent: SyntaxKind, children: Vec<SyntaxElement>) -> Doc {
    join_with(parent, children, node)
}

fn join_with(
    parent: SyntaxKind,
    children: Vec<SyntaxElement>,
    format: fn(&SyntaxNode) -> Doc,
) -> Doc {
    let mut parts = Vec::new();
    let mut previous: Option<SyntaxKind> = None;
    for child in children {
        let kind = child.kind();
        if kind == SyntaxKind::Whitespace {
            continue;
        }
        let is_value = previous
            .is_some_and(|previous| previous == SyntaxKind::FatArrow || previous.is_assignment());
        if !(is_value && child.as_node().is_some())
            && previous.is_some_and(|previous| has_space(parent, previous, kind))
        {
            parts.push(" ".into());
        }
        previous = Some(kind);
        match child {
            SyntaxElement::Node(child) if is_value => {
                parts.push(Doc::Value(Box::new(format(&child))));
            }
            SyntaxElement::Node(child) => parts.push(format(&child)),
            SyntaxElement::Token(token) => parts.push(Doc::text(token.text().trim_end())),
        }
        if kind == SyntaxKind::DocComment {
            parts.push(Doc::HardLine);
            previous = None;
        }
    }
    Doc::Concat(parts)
}

/// The blocks of an `if` are either all on one line or all on several.
fn if_expr(node: &SyntaxNode) -> Doc {
    if comments::direct_comments(node).next().is_some() {
        return comments::verbatim(node);
    }
    join_with(
        node.kind(),
        node.children_with_tokens().collect(),
        |child| {
            let kind = child.kind();
            if kind == SyntaxKind::IfExpr {
                return if_expr(child);
            }
            match lists::style(kind) {
                Some(style) if kind == SyntaxKind::Block => lists::ungrouped(child, style),
                _ => self::node(child),
            }
        },
    )
}

/// Whether there is a space between two parts of a node.
fn has_space(parent: SyntaxKind, left: SyntaxKind, right: SyntaxKind) -> bool {
    /// Nodes whose parts all touch.
    const TIGHT: &[SyntaxKind] = &[
        SyntaxKind::Visibility,
        SyntaxKind::TypeName,
        SyntaxKind::UnaryExpr,
        SyntaxKind::RestExpr,
        SyntaxKind::RestPat,
        SyntaxKind::LiteralPat,
        SyntaxKind::HoleExpr,
        SyntaxKind::TemplateExpr,
        SyntaxKind::ParenExpr,
        SyntaxKind::IndexExpr,
        SyntaxKind::Stage,
    ];
    /// Parts that touch what is before them.
    const NONE_BEFORE: &[SyntaxKind] = &[
        SyntaxKind::Comma,
        SyntaxKind::Colon,
        SyntaxKind::Dot,
        SyntaxKind::Question,
        SyntaxKind::LBracket,
        SyntaxKind::RBracket,
        SyntaxKind::ParamList,
        SyntaxKind::ArgList,
        SyntaxKind::GenericParams,
        SyntaxKind::TypeArgs,
        SyntaxKind::PatternList,
    ];
    if parent == SyntaxKind::DerivedTrait {
        // `Remote(list, stats)`: a space only after a comma.
        return left == SyntaxKind::Comma;
    }
    if TIGHT.contains(&parent) || NONE_BEFORE.contains(&right) {
        return false;
    }
    if matches!(left, SyntaxKind::Dot | SyntaxKind::LBracket) {
        return false;
    }
    if parent == SyntaxKind::Import {
        // The names after `with` bring their own space or line break.
        let is_names = left == SyntaxKind::WithKw && right == SyntaxKind::ImportList;
        return !is_names && left != SyntaxKind::Slash && right != SyntaxKind::Slash;
    }
    let is_payload = right == SyntaxKind::TupleType;
    let is_closure = left == SyntaxKind::FnKw && right == SyntaxKind::ClosureParamList;
    !(is_closure || is_payload && matches!(left, SyntaxKind::FnKw | SyntaxKind::UpperIdent))
}
