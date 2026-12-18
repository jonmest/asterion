//! Files and types, whose parts go on lines of their own.

use std::mem;

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

use crate::comments::{self, Content, Entry};
use crate::doc::Doc;
use crate::lists;

/// Formats a whole file. Imports are followed by a blank line.
pub(crate) fn file(root: &SyntaxNode) -> Doc {
    let mut parts = Vec::new();
    let mut after_import = false;
    for entry in comments::entries(root.children_with_tokens()) {
        let is_import = match &entry.content {
            Content::Element(node) => node.kind() == SyntaxKind::Import,
            Content::Comment(_) => false,
        };
        if !parts.is_empty() {
            if entry.blank_before || after_import && !is_import {
                parts.push(Doc::Blank);
            }
            parts.push(Doc::HardLine);
        }
        after_import = is_import;
        parts.push(line(entry));
    }
    if !parts.is_empty() {
        parts.push(Doc::HardLine);
    }
    Doc::Concat(parts)
}

fn line(entry: Entry) -> Doc {
    let content = match entry.content {
        Content::Element(element) => super::node(&element),
        Content::Comment(text) => Doc::text(text),
    };
    [content, Doc::Concat(entry.trailing)].into()
}

/// Formats a function declaration. If its signature does not fit on one line, `does` and the
/// effects go on the next one (GRM-01), and effects that do not fit there either fill the lines
/// after it. If the signature without them does not fit either, the parameters break, each on its
/// own line, before anything in the type of the result does.
pub(super) fn function(function: &SyntaxNode) -> Doc {
    let kind = function.kind();
    if comments::direct_comments(function).next().is_some() {
        return comments::verbatim(function);
    }
    let mut head: Vec<SyntaxElement> = function.children_with_tokens().collect();
    let body = split_at(&mut head, SyntaxKind::Block);
    let effects = split_at(&mut head, SyntaxKind::DoesKw);
    let signature = split_at(&mut head, SyntaxKind::ParamList);
    let mut parts = vec![super::join(kind, head), self::signature(kind, signature)];
    if !effects.is_empty() {
        let effects = Doc::from([Doc::Line, super::join(kind, effects)]);
        parts.push(effects.indent().group());
    }
    if !body.is_empty() {
        parts.extend([" ".into(), super::join(kind, body)]);
    }
    Doc::Concat(parts)
}

/// Formats `(a: A, b: B) -> T`. The parameters break together with the type of the result, so that
/// brackets in that type never break while the parameters could.
fn signature(kind: SyntaxKind, mut children: Vec<SyntaxElement>) -> Doc {
    let rest = children.split_off(children.len().min(1));
    let params = children.into_iter().find_map(SyntaxElement::into_node);
    let Some(params) = params.filter(|params| params.kind() == SyntaxKind::ParamList) else {
        return super::join(kind, rest);
    };
    let params = lists::style(SyntaxKind::ParamList).map_or_else(
        || super::node(&params),
        |style| lists::ungrouped(&params, style),
    );
    if rest.is_empty() {
        return params.group();
    }
    Doc::from([params, " ".into(), super::join(kind, rest)]).group()
}

/// Splits `children` before the first one of the given kind, and returns the second part.
fn split_at(children: &mut Vec<SyntaxElement>, kind: SyntaxKind) -> Vec<SyntaxElement> {
    let position = children.iter().position(|child| child.kind() == kind);
    position.map_or_else(Vec::new, |index| children.split_off(index))
}

/// Formats a type declaration. Variants are either all on one line or each on its own.
pub(super) fn type_declaration(declaration: &SyntaxNode) -> Doc {
    let kind = declaration.kind();
    let mut head: Vec<_> = declaration.children_with_tokens().collect();
    let mut body = split_after(&mut head, SyntaxKind::Eq);
    let has_variants = body.iter().any(|child| child.kind() == SyntaxKind::Variant);
    let in_order = if has_variants { &head } else { &body };
    if head.iter().chain(in_order).any(is_plain_comment) {
        return comments::verbatim(declaration);
    }
    let head = super::join(kind, head);
    let deriving = body
        .iter()
        .position(|child| child.kind() == SyntaxKind::DerivingClause);
    let deriving = deriving.map_or_else(Vec::new, |index| body.split_off(index));
    let deriving_breaks = starts_line(&deriving, SyntaxKind::DerivingClause);
    if !has_variants {
        let line = line_before(&deriving, SyntaxKind::DerivingClause);
        let clause = lines(deriving, &line).indent().group();
        return [head, " ".into(), super::join(kind, body), clause].into();
    }
    let line = line_before(&body, SyntaxKind::Variant);
    let variants = variants(body, &line).indent();
    if deriving_breaks {
        let clause = lines(deriving, &Doc::HardLine).indent();
        return [head, variants.group(), clause].into();
    }
    Doc::from([head, variants, lines(deriving, &line).indent()]).group()
}

/// Splits `children` after the first one of the given kind, and returns the second part.
fn split_after(children: &mut Vec<SyntaxElement>, kind: SyntaxKind) -> Vec<SyntaxElement> {
    let position = children.iter().position(|child| child.kind() == kind);
    position.map_or_else(Vec::new, |index| children.split_off(index + 1))
}

/// Puts `line` before every element.
fn lines(children: Vec<SyntaxElement>, line: &Doc) -> Doc {
    let mut parts = Vec::new();
    for entry in comments::entries(children.into_iter()) {
        if entry.blank_before {
            parts.push(Doc::Blank);
        }
        parts.extend([line.clone(), self::line(entry)]);
    }
    Doc::Concat(parts)
}

/// Puts `line` before every variant. Each begins with `|`, but the first one of several does
/// not when all are on one line (GRM-05).
fn variants(children: Vec<SyntaxElement>, line: &Doc) -> Doc {
    let is_variant = |child: &SyntaxElement| child.kind() == SyntaxKind::Variant;
    let has_several = children.iter().filter(|child| is_variant(child)).count() > 1;
    let mut first_bar = Doc::IfBroken {
        broken: "| ",
        flat: if has_several { "" } else { "| " },
    };
    let mut parts = Vec::new();
    for entry in comments::entries(children.into_iter()) {
        if entry.blank_before {
            parts.push(Doc::Blank);
        }
        let content = match entry.content {
            Content::Element(element) if element.kind() == SyntaxKind::Variant => {
                variant(&element, mem::replace(&mut first_bar, Doc::text("| ")))
            }
            Content::Element(element) => super::node(&element),
            Content::Comment(text) => Doc::text(text),
        };
        parts.extend([line.clone(), content, Doc::Concat(entry.trailing)]);
    }
    Doc::Concat(parts)
}

/// Formats a variant with `bar` before its name, after its doc comments.
fn variant(variant: &SyntaxNode, bar: Doc) -> Doc {
    if comments::direct_comments(variant).next().is_some() {
        return comments::verbatim(variant);
    }
    let parts = variant.children_with_tokens();
    let mut parts: Vec<_> = parts
        .filter(|child| child.kind() != SyntaxKind::Pipe)
        .collect();
    let is_before = |child: &SyntaxElement| {
        matches!(
            child.kind(),
            SyntaxKind::DocComment | SyntaxKind::Whitespace
        )
    };
    let start = parts.iter().position(|child| !is_before(child));
    let rest = parts.split_off(start.unwrap_or(0));
    let kind = SyntaxKind::Variant;
    [super::join(kind, parts), bar, super::join(kind, rest)].into()
}

fn is_plain_comment(child: &SyntaxElement) -> bool {
    matches!(
        child.kind(),
        SyntaxKind::LineComment | SyntaxKind::BlockComment
    )
}

/// Whether any of the nodes of this kind started a line.
fn starts_line(children: &[SyntaxElement], kind: SyntaxKind) -> bool {
    let nodes = children.iter().filter_map(SyntaxElement::as_node);
    let mut first_tokens = nodes
        .filter(|node| node.kind() == kind)
        .filter_map(SyntaxNode::first_token);
    first_tokens.any(|token| comments::breaks_before(&token))
}

/// Keeps the line break before nodes of this kind if there was one.
fn line_before(children: &[SyntaxElement], kind: SyntaxKind) -> Doc {
    if starts_line(children, kind) {
        Doc::HardLine
    } else {
        Doc::Line
    }
}
