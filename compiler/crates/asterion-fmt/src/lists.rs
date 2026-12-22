//! Everything between brackets.

use std::rc::Rc;

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

use crate::comments::{self, Content, Entry};
use crate::doc::Doc;
use crate::rules;

/// How a list is written.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Style {
    /// The break after the opening bracket and before the closing one.
    edge: Edge,
    /// What separates elements on one line.
    flat: &'static str,
    /// What separates elements on several lines.
    broken: &'static str,
    /// What follows the last element on several lines.
    last: &'static str,
    /// Whether a line break after the opening bracket is kept.
    written: Written,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    Tight,
    Spaced,
}

/// What a line break after the opening bracket in the code means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    /// The list stays on several lines. Lists of data, such as records, arrays, and statements,
    /// often are on several lines on purpose.
    Kept,
    /// Nothing: the list is on one line if it fits. Otherwise a break that the formatter once
    /// needed for a longer line would stay forever, and would break every bracket around it too.
    Ignored,
}

/// `(a, b)`
const COMMAS: Style = Style {
    edge: Edge::Tight,
    flat: ",",
    broken: ",",
    last: ",",
    written: Written::Ignored,
};
/// `[a, b]`
const ITEMS: Style = Style {
    written: Written::Kept,
    ..COMMAS
};
/// `{ a, b }`
const FIELDS: Style = Style {
    edge: Edge::Spaced,
    ..ITEMS
};
/// `{ a; b }`
const STATEMENTS: Style = Style {
    edge: Edge::Spaced,
    flat: ";",
    broken: "",
    last: "",
    written: Written::Kept,
};
/// `{ a => b, c => d }`
const ARMS: Style = Style {
    flat: ",",
    ..STATEMENTS
};

/// The style of the list in a node, or `None` if it has no list.
pub(crate) fn style(kind: SyntaxKind) -> Option<Style> {
    const STYLES: &[(Style, &[SyntaxKind])] = &[
        (
            COMMAS,
            &[
                SyntaxKind::ParamList,
                SyntaxKind::GenericParams,
                SyntaxKind::TupleType,
                SyntaxKind::TypeArgs,
                SyntaxKind::DerivingClause,
                SyntaxKind::PatternList,
                SyntaxKind::TuplePat,
                SyntaxKind::TupleExpr,
                SyntaxKind::ArgList,
                SyntaxKind::ImportList,
                SyntaxKind::Row,
                SyntaxKind::ClosureParamList,
            ],
        ),
        (ITEMS, &[SyntaxKind::ArrayExpr, SyntaxKind::ListPat]),
        (
            FIELDS,
            &[
                SyntaxKind::FieldList,
                SyntaxKind::RecordPat,
                SyntaxKind::RecordExprFields,
            ],
        ),
        (STATEMENTS, &[SyntaxKind::Block, SyntaxKind::MemberList]),
        (ARMS, &[SyntaxKind::MatchArmList, SyntaxKind::ClauseList]),
    ];
    let found = STYLES.iter().find(|(_, kinds)| kinds.contains(&kind));
    found.map(|(style, _)| *style)
}

/// A node split at its brackets.
struct Parts {
    before: Vec<SyntaxElement>,
    open: SyntaxToken,
    inside: Vec<SyntaxElement>,
    close: SyntaxToken,
}

fn split(node: &SyntaxNode) -> Option<Parts> {
    const OPENING: &[SyntaxKind] = &[SyntaxKind::LParen, SyntaxKind::LBracket, SyntaxKind::LBrace];
    let mut children = node.children_with_tokens();
    let mut before = Vec::new();
    let open = loop {
        match children.next()? {
            SyntaxElement::Token(token) if OPENING.contains(&token.kind()) => break token,
            child @ (SyntaxElement::Token(_) | SyntaxElement::Node(_)) => before.push(child),
        }
    };
    let mut inside: Vec<_> = children.collect();
    let close = inside.pop()?.into_token()?;
    Some(Parts {
        before,
        open,
        inside,
        close,
    })
}

/// Formats a node that consists of a list. Breaks if the list does not fit on the line.
pub(crate) fn list(node: &SyntaxNode, style: Style) -> Doc {
    ungrouped(node, style).group()
}

/// Like [`list`], but breaks together with the surrounding group.
pub(crate) fn ungrouped(node: &SyntaxNode, style: Style) -> Doc {
    let Some(Parts {
        before,
        open,
        inside,
        close,
    }) = split(node)
    else {
        if node.kind() == SyntaxKind::ImportList {
            return names(node);
        }
        if node.kind() == SyntaxKind::Row {
            return effects(node);
        }
        return rules::spaced(node);
    };
    let has_comment = before.iter().any(|child| child.kind().is_comment());
    if has_comment {
        return comments::verbatim(node);
    }
    let prefix = if before.is_empty() {
        Doc::nothing()
    } else {
        [rules::join(node.kind(), before), " ".into()].into()
    };
    if let Some(variable) = row_variable(node.kind(), &inside) {
        return row(&open, &inside, &variable);
    }
    let entries = comments::entries(inside.into_iter());
    let content = elements(entries, style, &rules::node);
    [prefix, brackets(&open, content, &close, style)].into()
}

/// The names after `with` in an import. If they do not fit on the line, each one gets a line.
fn names(node: &SyntaxNode) -> Doc {
    let style = Style { last: "", ..COMMAS };
    let entries = comments::entries(node.children_with_tokens());
    match elements(entries, style, &rules::node) {
        Some(content) => Doc::from([Doc::Line, content]).indent(),
        None => Doc::nothing(),
    }
}

fn brackets(open: &SyntaxToken, content: Option<Doc>, close: &SyntaxToken, style: Style) -> Doc {
    let Some(content) = content else {
        return [Doc::text(open.text()), Doc::text(close.text())].into();
    };
    let edge = || match style.edge {
        _ if style.written == Written::Kept && comments::breaks_after(open) => Doc::HardLine,
        Edge::Tight => Doc::SoftLine,
        Edge::Spaced => Doc::Line,
    };
    [
        Doc::text(open.text()),
        Doc::from([edge(), content]).indent(),
        edge(),
        Doc::text(close.text()),
    ]
    .into()
}

/// Formats the elements between brackets, or returns `None` if there are none.
fn elements(entries: Vec<Entry>, style: Style, format: &dyn Fn(&SyntaxNode) -> Doc) -> Option<Doc> {
    let count = entries
        .iter()
        .filter(|entry| matches!(entry.content, Content::Element(_)))
        .count();
    let mut parts = Vec::new();
    let mut position = 0;
    for entry in entries {
        if !parts.is_empty() {
            if entry.blank_before {
                parts.push(Doc::Blank);
            }
            parts.push(Doc::Line);
        }
        match entry.content {
            // A comment fills its line.
            Content::Comment(text) => {
                parts.extend([Doc::text(text), Doc::LineSuffix(String::new())]);
            }
            Content::Element(node) => {
                position += 1;
                parts.push(format(&node));
                parts.push(if position == count {
                    after_last(&node, count, style)
                } else {
                    Doc::IfBroken {
                        broken: style.broken,
                        flat: style.flat,
                    }
                });
            }
        }
        parts.extend(entry.trailing);
    }
    (!parts.is_empty()).then_some(Doc::Concat(parts))
}

/// What follows the last element.
fn after_last(node: &SyntaxNode, count: usize, style: Style) -> Doc {
    let parent = node.parent().map(|parent| parent.kind());
    let is_group = count == 1 && parent == Some(SyntaxKind::TupleType);
    if is_group || matches!(node.kind(), SyntaxKind::RestPat | SyntaxKind::RestExpr) {
        return Doc::nothing();
    }
    Doc::IfBroken {
        broken: style.last,
        flat: "",
    }
}

/// Formats `Http, Log` after `does`. Effects that do not fit on the line go on the next one,
/// together with as many of the following ones as fit. A line never breaks inside an effect while
/// the next one still fits.
fn effects(row: &SyntaxNode) -> Doc {
    if comments::direct_comments(row).next().is_some() {
        return comments::verbatim(row);
    }
    let mut parts = Vec::new();
    for effect in row.children() {
        let effect = rules::node(&effect);
        if parts.is_empty() {
            parts.push(effect);
        } else {
            let next = Doc::from([Doc::Line, effect]).indent().group();
            parts.extend([",".into(), next]);
        }
    }
    Doc::Concat(parts)
}

/// The variable in `{Http | E}`.
fn row_variable(kind: SyntaxKind, inside: &[SyntaxElement]) -> Option<SyntaxToken> {
    let mut tokens = inside.iter().filter_map(SyntaxElement::as_token);
    let variable = tokens.find(|token| token.kind() == SyntaxKind::UpperIdent)?;
    (kind == SyntaxKind::Row).then(|| variable.clone())
}

/// Formats `{Http, Log | E}`.
fn row(open: &SyntaxToken, inside: &[SyntaxElement], variable: &SyntaxToken) -> Doc {
    if inside.iter().any(|child| child.kind().is_comment()) {
        return variable
            .parent()
            .map_or_else(Doc::nothing, |row| comments::verbatim(&row));
    }
    let mut parts = vec![Doc::SoftLine];
    let effects = inside.iter().filter_map(SyntaxElement::as_node);
    for (index, effect) in effects.enumerate() {
        if index > 0 {
            parts.extend([",".into(), Doc::Line]);
        }
        parts.push(rules::node(effect));
    }
    if parts.len() > 1 {
        parts.push(Doc::Line);
    }
    parts.push(Doc::text(format!("| {}", variable.text())));
    [
        Doc::text(open.text()),
        Doc::Concat(parts).indent(),
        Doc::SoftLine,
        "}".into(),
    ]
    .into()
}

/// Formats `{ order with total: 5 }`.
pub(crate) fn update(node: &SyntaxNode) -> Doc {
    let Some(Parts {
        open,
        mut inside,
        close,
        ..
    }) = split(node)
    else {
        return comments::verbatim(node);
    };
    let Some(with) = inside
        .iter()
        .position(|child| child.kind() == SyntaxKind::WithKw)
    else {
        return comments::verbatim(node);
    };
    let fields = inside.split_off(with);
    if inside.iter().any(|child| child.kind().is_comment()) {
        return comments::verbatim(node);
    }
    let base = rules::join(node.kind(), inside);
    let entries = comments::entries(fields.into_iter().skip(1));
    let fields = elements(entries, FIELDS, &rules::node).unwrap_or_else(Doc::nothing);
    let content = [
        base,
        " with".into(),
        Doc::from([Doc::Line, fields]).indent(),
    ];
    brackets(&open, Some(content.into()), &close, FIELDS).group()
}

/// Formats arguments. If the last one has its own brackets, the others fit on the line before it, and
/// there is no blank line between them, only that one breaks:
/// ```text
/// Async.scope(|s| {
///   ...
/// })
/// ```
pub(crate) fn arguments(node: &SyntaxNode) -> Doc {
    let arguments: Vec<_> = node.children().collect();
    let has_comments = comments::direct_comments(node).next().is_some();
    let has_blank = comments::entries(node.children_with_tokens())
        .iter()
        .any(|entry| entry.blank_before);
    let Some((last, others)) = arguments
        .split_last()
        .filter(|_| !has_comments && !has_blank)
    else {
        return list(node, COMMAS);
    };
    if !has_brackets(last)
        || others
            .iter()
            .any(|other| has_brackets(other) && !is_array(other))
    {
        return list(node, COMMAS);
    }
    // Both ways to write the arguments share them, so that nested calls are not formatted twice.
    let shared: Vec<_> = arguments
        .iter()
        .map(|argument| (argument, Rc::new(rules::node(argument))))
        .collect();
    let format = |argument: &SyntaxNode| {
        let found = shared.iter().find(|(node, _)| *node == argument);
        found.map_or_else(
            || rules::node(argument),
            |(_, doc)| Doc::Shared(Rc::clone(doc)),
        )
    };
    let mut before = vec!["(".into()];
    for other in others {
        before.extend([format(other), ", ".into()]);
    }
    if before.iter().any(Doc::forces_break) {
        return list(node, COMMAS);
    }
    Doc::Hug {
        before: Box::new(Doc::Concat(before)),
        last: Box::new([format(last), ")".into()].into()),
        otherwise: Box::new(listed(node, &format)),
    }
}

/// Formats the arguments all on one line or each on its own, with `format` for each.
fn listed(node: &SyntaxNode, format: &dyn Fn(&SyntaxNode) -> Doc) -> Doc {
    let Some(Parts {
        open,
        inside,
        close,
        ..
    }) = split(node)
    else {
        return list(node, COMMAS);
    };
    let content = elements(comments::entries(inside.into_iter()), COMMAS, format);
    brackets(&open, content, &close, COMMAS).group()
}

fn is_text(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::StringLit | SyntaxKind::TemplateExpr)
}

fn is_array(argument: &SyntaxNode) -> bool {
    argument
        .last_child()
        .is_some_and(|value| value.kind() == SyntaxKind::ArrayExpr)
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
    ];
    argument.last_child().is_some_and(|value| {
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
