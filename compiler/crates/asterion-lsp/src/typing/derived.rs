//! What can be written after `deriving`: the name of a trait, and in the parentheses after it what the
//! trait has to know, such as `tag: "type"`.

use asterion_compile::asterion_syntax::ast::{self, AstNode};
use asterion_compile::asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken, parse};
use asterion_span::{TextRange, TextSize};
use serde_json::{Value, json};

use crate::typing::completion;

/// Something that a trait can have to know.
pub(crate) struct Setting {
    label: &'static str,
    /// The whole of it, with the usual value.
    written: &'static str,
    doc: &'static str,
}

/// What a trait can have to know about the form of a value outside of the program.
const SETTINGS: [Setting; 3] = [
    Setting {
        label: "tag",
        written: "tag: \"type\"",
        doc: "The field outside of the program that has the name of the variant, as in `{\"type\": \
              \"Paid\", \"amount\": 5}`. A type with a variant that holds something needs one (TYP-102).",
    },
    Setting {
        label: "names",
        written: "names: \"camelCase\"",
        doc: "How the names of fields and variants are written outside of the program: `\"camelCase\"`, \
              `\"PascalCase\"`, `\"snake_case\"`, `\"kebab-case\"`, or `\"UPPER_CASE\"` (TYP-67).",
    },
    Setting {
        label: "unknown",
        written: "unknown: Ignored",
        doc: "Takes no notice of fields that the type does not have. Without it, each is a mistake when \
              a value is read (TYP-103).",
    },
];

/// The token before a place, or the one in which it is.
fn token_at(source: &str, offset: usize) -> Option<SyntaxToken> {
    let at = TextSize::try_from(offset).ok()?;
    parse(source).syntax().token_at_offset(at).left_biased()
}

/// Whether the name of a trait in the `deriving` of a type is written at `offset`, and not what stands
/// in the parentheses after one. Those of an effect are others.
pub(super) fn is_derived(source: &str, offset: usize) -> bool {
    let parent = token_at(source, offset).and_then(|token| token.parent());
    // A name that is there, or the place for the next one.
    let clause = parent.and_then(|parent| {
        if parent.kind() == SyntaxKind::TypeName {
            parent.parent()?.parent()
        } else {
            Some(parent)
        }
    });
    let clause = clause.and_then(ast::DerivingClause::cast);
    let around = clause.and_then(|clause| clause.syntax().parent());
    around.is_some_and(|around| around.kind() == SyntaxKind::TypeDecl)
}

/// What can be added in the parentheses in which `offset` is, if they are those of a trait after the
/// `deriving` of a type and a new part begins there.
pub(super) fn settings_at(source: &str, offset: usize) -> Vec<&'static Setting> {
    let ahead = source.get(..offset).unwrap_or_default();
    let ahead = ahead.trim_end_matches(completion::is_name).trim_end();
    // The `(` or the `,` after which it begins.
    let Some(token) = token_at(source, ahead.len()).filter(|_| ahead.ends_with(['(', ','])) else {
        return Vec::new();
    };
    // The trait with its parentheses, which is an error while something in them is not finished.
    let is_in_clause = |node: &SyntaxNode| {
        let parent = node.parent();
        parent.is_some_and(|parent| parent.kind() == SyntaxKind::DerivingClause)
    };
    let derived = token.parent_ancestors().find(is_in_clause);
    let Some(derived) = derived else {
        return Vec::new();
    };
    let mut around = derived.ancestors();
    if !around.any(|node| node.kind() == SyntaxKind::TypeDecl) {
        return Vec::new();
    }
    let written = derived.descendants().filter_map(ast::DerivedSetting::cast);
    let written: Vec<_> = written.filter_map(|setting| setting.label()).collect();
    let is_new = |setting: &&Setting| !written.iter().any(|label| label.text() == setting.label);
    SETTINGS.iter().filter(is_new).collect()
}

/// One of them as a candidate of the protocol.
pub(super) fn item(setting: &Setting) -> Value {
    // 10 is the kind of a property.
    json!({
        "label": setting.written,
        "kind": 10,
        "documentation": { "kind": "markdown", "value": setting.doc },
    })
}

/// What a word such as `tag` in `Codec(tag: "type")` means, with its place.
pub(crate) fn meaning_at(source: &str, offset: TextSize) -> Option<(TextRange, &'static str)> {
    let tokens = parse(source).syntax().token_at_offset(offset);
    let is_word = |token: &SyntaxToken| {
        matches!(
            token.kind(),
            SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
        )
    };
    let token = tokens.into_iter().find(is_word)?;
    let setting = ast::DerivedSetting::cast(token.parent()?)?;
    let label = setting.label()?;
    let known = SETTINGS.iter().find(|known| known.label == label.text())?;
    Some((token.text_range(), known.doc))
}
