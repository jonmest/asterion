//! Formats a node of any kind.

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

use super::{arguments, chains, declarations, records};
use crate::comments;
use crate::doc::{Doc, Moves};
use crate::lists::{self, SHORT};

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
    if kind == SyntaxKind::UpdateExpr && records::has_with(node) {
        return records::update(node);
    }
    if kind == SyntaxKind::ArgList {
        return arguments::arguments(node);
    }
    if let Some(style) = lists::style(kind) {
        return lists::list(node, style);
    }
    if let Some(chain) = chains::chain(node) {
        return chain;
    }
    if matches!(
        kind,
        SyntaxKind::IfExpr | SyntaxKind::ForExpr | SyntaxKind::WhileExpr | SyntaxKind::Test
    ) {
        return with_blocks(node).group_within(SHORT);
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
                parts.push(value(&child, format(&child)));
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

/// What stands after `=` or `=>`. A pipeline over several lines begins on a line of its own, so that
/// all of its steps stand under each other.
pub(super) fn value(node: &SyntaxNode, content: Doc) -> Doc {
    Doc::Value {
        content: Box::new(content),
        moves: if chains::is_pipeline(node) {
            Moves::ToStandAlone
        } else {
            Moves::ToStayWhole
        },
    }
}

/// Formats an `if`, `for`, `while`, or `test`, whose blocks are either all on one line together with
/// what is before them, or all on several.
fn with_blocks(node: &SyntaxNode) -> Doc {
    if comments::direct_comments(node).next().is_some() {
        return comments::verbatim(node);
    }
    join_with(
        node.kind(),
        node.children_with_tokens().collect(),
        |child| {
            let kind = child.kind();
            if kind == SyntaxKind::IfExpr {
                return with_blocks(child);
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
        // Names after `with` bring their own space or line break.
        let is_names = left == SyntaxKind::WithKw && right == SyntaxKind::ImportList;
        return !is_names && left != SyntaxKind::Slash && right != SyntaxKind::Slash;
    }
    let is_payload = right == SyntaxKind::TupleType;
    let is_closure = left == SyntaxKind::FnKw && right == SyntaxKind::ClosureParamList;
    !(is_closure || is_payload && matches!(left, SyntaxKind::FnKw | SyntaxKind::UpperIdent))
}
