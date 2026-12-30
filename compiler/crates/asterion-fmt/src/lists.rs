//! Everything between brackets.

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
    /// How many characters several elements on one line may have, with their brackets.
    most: usize,
}

/// How long code with brackets may be to stay on one line, if there is something in them that can be
/// on lines of its own. Longer code is hard to take in at once.
pub(crate) const SHORT: usize = 70;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    Tight,
    Spaced,
}

/// What a line break after the opening bracket in the code means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    /// The list stays on several lines, unless it has only one element. Lists of data, such as
    /// records, arrays, and statements, often are on several lines on purpose.
    Kept,
    /// Nothing: the list is on one line if it fits. Otherwise a break that the formatter once
    /// needed for a longer line would stay forever, and would break every bracket around it too.
    Ignored,
}

/// `(a, b)`
pub(crate) const COMMAS: Style = Style {
    edge: Edge::Tight,
    flat: ",",
    broken: ",",
    last: ",",
    written: Written::Ignored,
    most: usize::MAX,
};
/// `(a, b)` with values
pub(crate) const VALUES: Style = Style {
    most: SHORT,
    ..COMMAS
};
/// `[a, b]`
const ITEMS: Style = Style {
    written: Written::Kept,
    ..VALUES
};
/// `[a, b]` in a pattern
const ITEM_PATTERNS: Style = Style {
    most: usize::MAX,
    ..ITEMS
};
/// `{ a, b }`
pub(crate) const FIELDS: Style = Style {
    edge: Edge::Spaced,
    ..ITEMS
};
/// `{ a, b }` in a pattern
const FIELD_PATTERNS: Style = Style {
    most: usize::MAX,
    ..FIELDS
};
/// `{ a; b }`
const STATEMENTS: Style = Style {
    edge: Edge::Spaced,
    flat: ";",
    broken: "",
    last: "",
    written: Written::Kept,
    most: SHORT,
};
/// `{ a => b, c => d }`
const ARMS: Style = Style {
    flat: ",",
    ..STATEMENTS
};

impl Style {
    /// Whether the elements are statements or arms, which are on lines of their own if there are
    /// several.
    fn is_lines(self) -> bool {
        self.last.is_empty()
    }

    /// The same without a comma after the last element.
    pub(crate) fn without_last(self) -> Self {
        Self { last: "", ..self }
    }
}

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
                SyntaxKind::ImportList,
                SyntaxKind::Row,
                SyntaxKind::ClosureParamList,
            ],
        ),
        (VALUES, &[SyntaxKind::TupleExpr, SyntaxKind::ArgList]),
        (ITEMS, &[SyntaxKind::ArrayExpr]),
        (ITEM_PATTERNS, &[SyntaxKind::ListPat]),
        (
            FIELDS,
            &[
                SyntaxKind::FieldList,
                SyntaxKind::RecordExprFields,
                SyntaxKind::UpdateExpr,
            ],
        ),
        (FIELD_PATTERNS, &[SyntaxKind::RecordPat]),
        (STATEMENTS, &[SyntaxKind::Block, SyntaxKind::MemberList]),
        (ARMS, &[SyntaxKind::MatchArmList, SyntaxKind::ClauseList]),
    ];
    let found = STYLES.iter().find(|(_, kinds)| kinds.contains(&kind));
    found.map(|(style, _)| *style)
}

/// A node split at its brackets.
pub(crate) struct Parts {
    before: Vec<SyntaxElement>,
    pub(crate) open: SyntaxToken,
    pub(crate) inside: Vec<SyntaxElement>,
    pub(crate) close: SyntaxToken,
}

pub(crate) fn split(node: &SyntaxNode) -> Option<Parts> {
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

/// Formats a node that consists of a list. Breaks if the list does not fit on the line, or if it has
/// several elements and is not short.
pub(crate) fn list(node: &SyntaxNode, style: Style) -> Doc {
    ungrouped(node, style).group_within(most(node, style))
}

/// Formats a node whose list has to be on one line together with what is around it: `before`
/// characters come before the node.
pub(crate) fn list_after(node: &SyntaxNode, style: Style, before: usize) -> Doc {
    ungrouped(node, style).group_within(most(node, style).saturating_sub(before))
}

/// How long the list may be to stay on one line.
pub(crate) fn most(node: &SyntaxNode, style: Style) -> usize {
    if style.is_lines() || has_several(node) {
        style.most
    } else {
        usize::MAX
    }
}

/// Whether a list has several elements. The record in `{ ..order, total: 5 }` is not one of them.
fn has_several(node: &SyntaxNode) -> bool {
    let first = usize::from(node.kind() == SyntaxKind::UpdateExpr);
    node.children().nth(first + 1).is_some()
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
        let format = if node.kind() == SyntaxKind::ImportList {
            rules::imported_names
        } else if node.kind() == SyntaxKind::Row {
            rules::effects
        } else {
            rules::spaced
        };
        return format(node);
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
    if let Some(variable) = rules::row_variable(node.kind(), &inside) {
        return rules::row(&open, &inside, &variable);
    }
    let mut entries = comments::entries(inside.into_iter());
    if node.kind() == SyntaxKind::ImportList {
        rules::sort_names(node, &mut entries);
    }
    if node.kind() == SyntaxKind::ClosureParamList
        && let Some(line) = parameters_on_line(&entries)
    {
        return line;
    }
    if let Some(only) = only_element(node.kind(), &entries) {
        let (open, close) = (Doc::text(open.text()), Doc::text(close.text()));
        return [prefix, open, rules::node(only), close].into();
    }
    let content = elements(entries, style, &rules::node);
    let content = content.map(|content| {
        // Two statements or arms on one line are easy to miss.
        let breaks = style.is_lines() && has_several(node);
        if breaks {
            [content, Doc::BreakParent].into()
        } else {
            content
        }
    });
    [prefix, brackets(&open, content, &close, style)].into()
}

/// The parameters of a closure on one line if they are short, so that the closure begins on the line
/// of the call that it is given to.
fn parameters_on_line(parameters: &[Entry]) -> Option<Doc> {
    let mut parts = vec!["(".into()];
    for parameter in parameters {
        let Content::Element(node) = &parameter.content else {
            return None;
        };
        if parts.len() > 1 {
            parts.push(", ".into());
        }
        parts.push(rules::node(node));
        parts.extend(parameter.trailing.iter().cloned());
    }
    parts.push(")".into());
    let line = Doc::Concat(parts);
    (!line.forces_break() && line.length() <= SHORT).then_some(line)
}

/// The element between brackets that have only one and stay with it: a type, as in `Array[String]`,
/// a pattern, as in `Some(order)`, or a name to import, which a line of its own would hide, or an
/// element of an array with brackets of its own.
fn only_element(kind: SyntaxKind, entries: &[Entry]) -> Option<&SyntaxNode> {
    const ALWAYS: &[SyntaxKind] = &[
        SyntaxKind::TypeArgs,
        SyntaxKind::TupleType,
        SyntaxKind::Row,
        SyntaxKind::GenericParams,
        SyntaxKind::DerivingClause,
        SyntaxKind::PatternList,
        SyntaxKind::ImportList,
    ];
    let [entry] = entries else {
        return None;
    };
    let Content::Element(only) = &entry.content else {
        return None;
    };
    let stays =
        ALWAYS.contains(&kind) || kind == SyntaxKind::ArrayExpr && rules::joins_brackets(only);
    (stays && entry.trailing.is_empty()).then_some(only)
}

/// Puts `content` between brackets.
pub(crate) fn brackets(
    open: &SyntaxToken,
    content: Option<Doc>,
    close: &SyntaxToken,
    style: Style,
) -> Doc {
    let (before, after) = (Doc::text(open.text()), Doc::text(close.text()));
    let Some(content) = content else {
        return [before, after].into();
    };
    let has_several = open.parent().is_some_and(|list| has_several(&list));
    let is_kept = style.written == Written::Kept && (has_several || style.is_lines());
    let edge = || match style.edge {
        _ if is_kept && comments::breaks_after(open) => Doc::HardLine,
        Edge::Tight => Doc::SoftLine,
        Edge::Spaced => Doc::Line,
    };
    let inside = Doc::from([edge(), content]).indent();
    [before, inside, edge(), after].into()
}

/// Formats the elements between brackets, or returns `None` if there are none.
pub(crate) fn elements(
    entries: Vec<Entry>,
    style: Style,
    format: &dyn Fn(&SyntaxNode) -> Doc,
) -> Option<Doc> {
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
