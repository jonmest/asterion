//! Changing a record.

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

use crate::comments;
use crate::doc::Doc;
use crate::lists::{self, FIELDS, Parts, SHORT};

/// Whether this is `{ order with total: 5 }`, and not `{ ..order, total: 5 }`.
pub(super) fn has_with(node: &SyntaxNode) -> bool {
    let mut tokens = asterion_syntax::child_tokens(node);
    tokens.any(|token| token.kind() == SyntaxKind::WithKw)
}

/// Formats `{ order with total: 5 }`. If the fields do not fit on the line, they follow the record
/// that they change:
/// ```text
/// { order with
///   total: 5,
///   paid: true,
/// }
/// ```
pub(super) fn update(node: &SyntaxNode) -> Doc {
    let Some(Parts {
        open, mut inside, ..
    }) = lists::split(node)
    else {
        return comments::verbatim(node);
    };
    let with = |child: &SyntaxElement| child.kind() == SyntaxKind::WithKw;
    let Some(with) = inside.iter().position(with) else {
        return comments::verbatim(node);
    };
    let mut fields = inside.split_off(with).into_iter();
    if inside.iter().any(|child| child.kind().is_comment()) {
        return comments::verbatim(node);
    }
    let with = fields.next().and_then(SyntaxElement::into_token);
    let entries = comments::entries(fields);
    let has_several = entries.len() > 1;
    let starts_line =
        comments::breaks_after(&open) || with.is_some_and(|with| comments::breaks_after(&with));
    let line = if has_several && starts_line {
        Doc::HardLine
    } else {
        Doc::Line
    };
    let base = super::join(node.kind(), inside);
    let fields = lists::elements(entries, FIELDS, &super::node).unwrap_or_else(Doc::nothing);
    let update = Doc::from([
        "{ ".into(),
        base,
        " with".into(),
        Doc::from([line, fields]).indent(),
        Doc::Line,
        "}".into(),
    ]);
    update.group_within(if has_several { SHORT } else { usize::MAX })
}
