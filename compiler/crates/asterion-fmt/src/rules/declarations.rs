//! Files and types, whose parts go on lines of their own.

use std::mem;

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

use super::imports;
use crate::comments::{self, Content, Entry};
use crate::doc::Doc;
use crate::lists;

/// Formats a whole file. Imports are followed by a blank line.
pub(crate) fn file(root: &SyntaxNode) -> Doc {
    let mut parts = Vec::new();
    let mut after_import = false;
    let entries = comments::entries(root.children_with_tokens());
    for entry in imports::arranged(entries) {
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

/// How many parameters a signature needs for them to go on lines of their own.
const MIN_BROKEN_PARAMS: usize = 1;

/// Formats a function declaration (ARC-24). A signature that does not fit on one line puts each
/// parameter on its own line, and the result and the effects after the closing bracket. If that
/// line is too long, or there are too few parameters, `does` and the effects go on the next line
/// instead, and effects that do not fit there either fill the lines after it. The parameters break
/// before anything in the type of the result does.
pub(super) fn function(function: &SyntaxNode) -> Doc {
    let kind = function.kind();
    if comments::direct_comments(function).next().is_some() {
        return comments::verbatim(function);
    }
    let mut head: Vec<SyntaxElement> = function.children_with_tokens().collect();
    let body = split_at(&mut head, SyntaxKind::Block);
    // The `=` of a body that is one expression is written with the body.
    head.retain(|child| child.kind() != SyntaxKind::Eq);
    let effects = split_at(&mut head, SyntaxKind::DoesKw);
    let signature = split_at(&mut head, SyntaxKind::ParamList);
    let breaks_params = parameters(&signature) >= MIN_BROKEN_PARAMS;
    let start = head
        .iter()
        .rposition(|child| child.kind() == SyntaxKind::DocComment)
        .map_or(0, |index| index + 1);
    let name = head.split_off(start);
    let docs = super::join(kind, head);
    let mut signature = self::signature(kind, signature);
    if !breaks_params {
        signature = signature.group();
    }
    let mut parts = vec![super::join(kind, name), signature];
    let mut space = Doc::text(if body.is_empty() { "" } else { " " });
    if !effects.is_empty() {
        let effects = Doc::from([Doc::Line, super::join(kind, effects)]).indent();
        if is_block(&body) {
            // After effects on a line of their own, the `{` separates them from the body.
            space = Doc::Line;
        }
        parts.push(Doc::from([effects, space]).group());
        space = Doc::nothing();
    }
    let mut whole = Doc::Concat(parts);
    if breaks_params {
        whole = whole.group();
    }
    let before = whole.length() + space.length();
    let mut whole = vec![docs, whole, space];
    if !body.is_empty() {
        whole.push(self::body(kind, body, before));
    }
    Doc::Concat(whole)
}

/// Whether the body of a function is written with braces.
fn is_block(body: &[SyntaxElement]) -> bool {
    let block = body.first().and_then(SyntaxElement::as_node);
    block.is_some_and(|block| {
        let value = expression_body(block);
        value.is_none_or(|value| value.kind() == SyntaxKind::Block)
    })
}

/// Formats the body of a function. The expression after `=` goes on the next line if it fits there
/// but not after the signature, as the value of a `let` does. `= { ... }` is written as the block
/// alone, which means the same (EXP-26). A block is on one line only if it is short together with
/// the signature, which has `before` characters.
fn body(kind: SyntaxKind, body: Vec<SyntaxElement>, before: usize) -> Doc {
    let block = body.first().and_then(SyntaxElement::as_node);
    let value = block.and_then(expression_body);
    let block = match &value {
        Some(value) if value.kind() == SyntaxKind::Block => Some(value),
        Some(value) => {
            let content = super::node(value);
            return ["=".into(), super::node::value(value, content)].into();
        }
        None => block,
    };
    match block.zip(lists::style(SyntaxKind::Block)) {
        Some((block, style)) => lists::list_after(block, style, before),
        None => super::join(kind, body),
    }
}

/// The expression of a function body that is written with `=`: the parser puts it alone in a block
/// without braces.
pub(crate) fn expression_body(block: &SyntaxNode) -> Option<SyntaxNode> {
    let is_braced =
        asterion_syntax::child_tokens(block).any(|token| token.kind() == SyntaxKind::LBrace);
    let is_body = block
        .parent()
        .is_some_and(|parent| parent.kind() == SyntaxKind::Fn);
    if is_braced || !is_body || block.kind() != SyntaxKind::Block {
        return None;
    }
    block.first_child()?.first_child()
}

/// The number of parameters in the list at the start of `signature`.
fn parameters(signature: &[SyntaxElement]) -> usize {
    let list = signature.iter().find_map(SyntaxElement::as_node);
    let list = list.filter(|list| list.kind() == SyntaxKind::ParamList);
    list.map_or(0, |list| {
        list.children()
            .filter(|child| child.kind() == SyntaxKind::Param)
            .count()
    })
}

/// Formats `(a: A, b: B) -> T`. The parameters break together with the type of the result, so that
/// brackets in that type never break while the parameters could. The caller groups the result.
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
    // `main` can leave out the type of its result (PRG-78), and then only spaces follow.
    if rest.iter().all(|child| child.kind().is_trivia()) {
        return params;
    }
    Doc::from([params, " ".into(), super::join(kind, rest)])
}

/// Splits `children` before the first one of the given kind, and returns the second part.
fn split_at(children: &mut Vec<SyntaxElement>, kind: SyntaxKind) -> Vec<SyntaxElement> {
    let position = children.iter().position(|child| child.kind() == kind);
    position.map_or_else(Vec::new, |index| children.split_off(index))
}

/// Formats a type declaration. It is on one line together with its `deriving`, or each field or
/// variant is on a line of its own. Then `deriving` follows the closing bracket of the fields, or
/// stands under the variants.
pub(super) fn type_declaration(declaration: &SyntaxNode) -> Doc {
    let kind = declaration.kind();
    let mut head: Vec<_> = declaration.children_with_tokens().collect();
    let mut body = split_after(&mut head, SyntaxKind::Eq);
    let has_variants = body.iter().any(|child| child.kind() == SyntaxKind::Variant);
    let in_order = if has_variants { &head } else { &body };
    if head.iter().chain(in_order).any(is_plain_comment) {
        return comments::verbatim(declaration);
    }
    let docs_end = head
        .iter()
        .rposition(|child| child.kind() == SyntaxKind::DocComment)
        .map_or(0, |index| index + 1);
    let code = head.split_off(docs_end);
    let docs = super::join(kind, head);
    let head = super::join(kind, code);
    let deriving = body
        .iter()
        .position(|child| child.kind() == SyntaxKind::DerivingClause);
    let deriving = deriving.map_or_else(Vec::new, |index| body.split_off(index));
    if has_variants {
        let line = variants_line(&body);
        let variants = variants(body, &line).indent();
        let clause = clause(deriving, Doc::Line).indent();
        return [docs, Doc::from([head, variants, clause]).group()].into();
    }
    let mut nodes = body.iter().filter_map(SyntaxElement::as_node);
    let fields = nodes.find(|node| node.kind() == SyntaxKind::FieldList);
    let body = if let Some((fields, style)) = fields.zip(lists::style(SyntaxKind::FieldList)) {
        let clause = clause(deriving, " ".into());
        let most = lists::most(fields, style).saturating_add(clause.length());
        Doc::from([lists::ungrouped(fields, style), clause]).group_within(most)
    } else {
        let clause = clause(deriving, Doc::Line).indent().group();
        [super::join(kind, body), clause].into()
    };
    [docs, head, " ".into(), body].into()
}

/// Formats `deriving` with `line` before it.
fn clause(children: Vec<SyntaxElement>, line: Doc) -> Doc {
    match children.into_iter().find_map(SyntaxElement::into_node) {
        Some(clause) => [line, super::node(&clause)].into(),
        None => Doc::nothing(),
    }
}

/// Splits `children` after the first one of the given kind, and returns the second part.
fn split_after(children: &mut Vec<SyntaxElement>, kind: SyntaxKind) -> Vec<SyntaxElement> {
    let position = children.iter().position(|child| child.kind() == kind);
    position.map_or_else(Vec::new, |index| children.split_off(index + 1))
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

/// Keeps the line break before a variant that has its own `|`. A line break after `=` before the
/// first variant without `|` does not make the type a list of lines.
fn variants_line(children: &[SyntaxElement]) -> Doc {
    let starts = children
        .iter()
        .filter_map(SyntaxElement::as_node)
        .filter(|node| node.kind() == SyntaxKind::Variant)
        .filter_map(SyntaxNode::first_token)
        .any(|token| token.kind() == SyntaxKind::Pipe && comments::breaks_before(&token));
    if starts { Doc::HardLine } else { Doc::Line }
}
