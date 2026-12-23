//! The arguments of a call.

use std::rc::Rc;

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

use crate::comments;
use crate::doc::{Doc, Hug, Whole};
use crate::lists::{self, Parts, VALUES};

/// Formats arguments. If the last one has its own brackets, the others fit on the line before it, and
/// there is no blank line between them, only that one breaks:
/// ```text
/// Async.scope(fn(s) {
///   ...
/// })
/// ```
/// The same goes for a call that is the only argument. A text that is the only argument always
/// stays with the call, because a line of its own would not make it much shorter.
pub(super) fn arguments(node: &SyntaxNode) -> Doc {
    let nodes: Vec<_> = node.children().collect();
    let has_comments = comments::direct_comments(node).next().is_some();
    let has_blank = comments::entries(node.children_with_tokens())
        .iter()
        .any(|entry| entry.blank_before);
    let last = nodes.split_last().filter(|_| !has_comments && !has_blank);
    let Some((last, others)) = last else {
        return lists::list(node, VALUES);
    };
    if others.is_empty() && value(last).is_some_and(|value| is_text(value.kind())) {
        return ["(".into(), super::node(last), ")".into()].into();
    }
    // Both ways to write the arguments share them, so that nested calls are not formatted twice.
    let docs = nodes.iter().map(super::node);
    let docs: Vec<_> = docs.map(|doc| Doc::Shared(Rc::new(doc))).collect();
    let lines = listed(node, &nodes, &docs);
    let Some((last_doc, others_docs)) = docs.split_last() else {
        return lines;
    };
    let inside = last_doc.as_hug().filter(|hug| {
        // A comparison with a list, or a chain that ends with a block.
        others.is_empty() && (hug.whole.is_some() || hug.last.as_hug().is_some())
    });
    if !(inside.is_some() || hugs(node, last, others)) || others_docs.iter().any(Doc::forces_break)
    {
        return lines;
    }
    let mut before = vec!["(".into()];
    for other in others_docs {
        before.extend([other.clone(), ", ".into()]);
    }
    let mut whole = inside.and_then(|inside| inside.whole.clone());
    if value(last).is_some_and(|value| has_only_call(&value)) {
        // The brackets of the call would break, which are not what this call is about.
        whole = Some(Whole {
            content: last_doc.clone(),
            levels: 1,
        });
    }
    Doc::Hug(Box::new(Hug {
        before: Doc::Concat(before),
        last: [last_doc.clone(), ")".into()].into(),
        otherwise: lines,
        whole: whole.map(|whole| Whole {
            levels: whole.levels + 1,
            ..whole
        }),
    }))
}

/// Whether the brackets of the last argument may stand directly inside those of the call.
fn hugs(node: &SyntaxNode, last: &SyntaxNode, others: &[SyntaxNode]) -> bool {
    let followed_by_block = node
        .next_sibling()
        .is_some_and(|next| next.kind() == SyntaxKind::BlockArg);
    let is_only_call = others.is_empty() && value(last).is_some_and(|value| is_plain_call(&value));
    // Two blocks after each other would be hard to tell apart.
    let has_place = is_only_call || has_brackets(last) && !followed_by_block;
    let has_lists = |other: &SyntaxNode| has_brackets(other) && !is_array(other);
    has_place && !others.iter().any(has_lists)
}

/// Formats the arguments all on one line or each on its own. `docs` are those of `nodes`.
fn listed(node: &SyntaxNode, nodes: &[SyntaxNode], docs: &[Doc]) -> Doc {
    let Some(Parts {
        open,
        inside,
        close,
        ..
    }) = lists::split(node)
    else {
        return comments::verbatim(node);
    };
    let format = |argument: &SyntaxNode| {
        let position = nodes.iter().position(|node| node == argument);
        let doc = position.and_then(|position| docs.get(position));
        doc.map_or_else(|| super::node(argument), Doc::clone)
    };
    let content = lists::elements(comments::entries(inside.into_iter()), VALUES, &format);
    let mut most = lists::most(node, VALUES);
    let last = nodes.last().and_then(value);
    if last.is_some_and(|last| last.kind() == SyntaxKind::ClosureExpr) {
        // A function at the end is read on its own, so its length is not counted.
        most = most.saturating_add(docs.last().map_or(0, Doc::length));
    }
    lists::brackets(&open, content, &close, VALUES).group_within(most)
}

/// The value of an argument, which may have a name before it.
fn value(argument: &SyntaxNode) -> Option<SyntaxNode> {
    argument.last_child()
}

fn is_text(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::StringLit | SyntaxKind::TemplateExpr)
}

fn is_array(argument: &SyntaxNode) -> bool {
    value(argument).is_some_and(|value| value.kind() == SyntaxKind::ArrayExpr)
}

/// Whether the only element of an array has brackets of its own that can stand directly inside those
/// of the array.
pub(crate) fn joins_brackets(element: &SyntaxNode) -> bool {
    const KINDS: &[SyntaxKind] = &[
        SyntaxKind::RecordExpr,
        SyntaxKind::UpdateExpr,
        SyntaxKind::ArrayExpr,
        SyntaxKind::TupleExpr,
    ];
    KINDS.contains(&element.kind()) || is_plain_call(element)
}

/// `f(a)` in `f(a)?`.
fn without_questions(value: &SyntaxNode) -> SyntaxNode {
    let mut value = value.clone();
    while value.kind() == SyntaxKind::QuestionExpr
        && let Some(inner) = value.first_child()
    {
        value = inner;
    }
    value
}

/// Whether this is a call such as `f(a)`, `f(a)?`, or `a.f(b)`, whose brackets are the only ones,
/// and which is not a chain over several lines.
fn is_plain_call(value: &SyntaxNode) -> bool {
    let value = without_questions(value);
    let has_arguments = value
        .last_child()
        .is_some_and(|last| last.kind() == SyntaxKind::ArgList && last.first_child().is_some());
    let is_simple = value.first_child().is_some_and(|called| {
        let mut parts = called.descendants_with_tokens();
        parts.all(|part| match part {
            SyntaxElement::Node(node) => node.kind() != SyntaxKind::ArgList,
            SyntaxElement::Token(token) => {
                token.kind() != SyntaxKind::Dot || !comments::breaks_before(&token)
            }
        })
    });
    value.kind() == SyntaxKind::CallExpr && has_arguments && is_simple
}

/// Whether this is an array with a call as its only element.
fn has_only_call(value: &SyntaxNode) -> bool {
    let mut elements = value.children();
    let first = elements.next();
    value.kind() == SyntaxKind::ArrayExpr
        && elements.next().is_none()
        && first.is_some_and(|first| without_questions(&first).kind() == SyntaxKind::CallExpr)
}

/// Whether the value of an argument ends with brackets that can break on their own.
fn has_brackets(argument: &SyntaxNode) -> bool {
    const KINDS: &[SyntaxKind] = &[
        SyntaxKind::Block,
        SyntaxKind::MatchExpr,
        SyntaxKind::HandleExpr,
        SyntaxKind::IfExpr,
        SyntaxKind::RecordExpr,
        SyntaxKind::UpdateExpr,
        SyntaxKind::ArrayExpr,
        SyntaxKind::TupleExpr,
    ];
    value(argument).is_some_and(|value| {
        if value.text().contains_char('\n') && is_text(value.kind()) {
            return true;
        }
        let body = if value.kind() == SyntaxKind::ClosureExpr {
            value.last_child()
        } else {
            Some(value)
        };
        body.is_some_and(|body| KINDS.contains(&body.kind()))
    })
}
