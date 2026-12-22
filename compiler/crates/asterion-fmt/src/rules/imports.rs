//! The names that an import brings.

use asterion_syntax::SyntaxNode;

use crate::comments;
use crate::doc::Doc;
use crate::lists::{self, COMMAS};

/// The names after `with` in an import. If they do not fit on the line, each one gets a line.
pub(crate) fn imported_names(node: &SyntaxNode) -> Doc {
    let entries = comments::entries(node.children_with_tokens());
    match lists::elements(entries, COMMAS.without_last(), &super::node) {
        Some(names) => Doc::from([Doc::Line, names]).indent(),
        None => Doc::nothing(),
    }
}
