//! The effects after `does`.

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};

use crate::comments;
use crate::doc::Doc;

/// Formats `Http, Log` after `does`. Effects that do not fit on the line go on the next one,
/// together with as many of the following ones as fit. A line never breaks inside an effect while
/// the next one still fits.
pub(crate) fn effects(row: &SyntaxNode) -> Doc {
    if comments::direct_comments(row).next().is_some() {
        return comments::verbatim(row);
    }
    fill(row.children()).indent()
}

/// Puts as many of `items` on each line as fit, with commas between them.
pub(super) fn fill(items: impl Iterator<Item = SyntaxNode>) -> Doc {
    let mut parts = Vec::new();
    for item in items {
        let item = super::node(&item);
        if parts.is_empty() {
            parts.push(item);
        } else {
            parts.extend([",".into(), Doc::from([Doc::Line, item]).group()]);
        }
    }
    Doc::Concat(parts)
}

/// The variable in `{Http | E}`.
pub(crate) fn row_variable(kind: SyntaxKind, inside: &[SyntaxElement]) -> Option<SyntaxToken> {
    let mut tokens = inside.iter().filter_map(SyntaxElement::as_token);
    let variable = tokens.find(|token| token.kind() == SyntaxKind::UpperIdent)?;
    (kind == SyntaxKind::Row).then(|| variable.clone())
}

/// Formats `{Http, Log | E}`.
pub(crate) fn row(open: &SyntaxToken, inside: &[SyntaxElement], variable: &SyntaxToken) -> Doc {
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
        parts.push(super::node(effect));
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
