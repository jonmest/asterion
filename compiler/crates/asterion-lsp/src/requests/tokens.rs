//! The kinds of words in a document, for `textDocument/semanticTokens/full`.

use std::collections::{BTreeMap, BTreeSet};

use asterion_compile::asterion_syntax::ast::{AstNode, SourceFile};
use asterion_compile::asterion_syntax::parse;
use asterion_compile::asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use asterion_compile::{Compilation, Outline, OutlineKind};
use asterion_span::{FileId, SourceFile as Source, TextSize};
use serde_json::{Value, json};

use crate::text::{self, Encoding};
use crate::workspace::Analyzed;

/// The token types of the legend, in the order of [`Class::index`].
pub(crate) const TYPES: [&str; 12] = [
    "keyword",
    "type",
    "effect",
    "function",
    "parameter",
    "variable",
    "variant",
    "field",
    "string",
    "number",
    "comment",
    "operator",
];

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Keyword,
    Type,
    Effect,
    Function,
    Parameter,
    Variable,
    Variant,
    Field,
    String,
    Number,
    Comment,
    Operator,
}

impl Class {
    fn index(self) -> u32 {
        match self {
            Self::Keyword => 0,
            Self::Type => 1,
            Self::Effect => 2,
            Self::Function => 3,
            Self::Parameter => 4,
            Self::Variable => 5,
            Self::Variant => 6,
            Self::Field => 7,
            Self::String => 8,
            Self::Number => 9,
            Self::Comment => 10,
            Self::Operator => 11,
        }
    }
}

/// What is known about the file while its tokens are classified.
struct State<'analysis> {
    compilation: &'analysis Compilation,
    file: FileId,
    declared: BTreeMap<TextSize, Class>,
    type_names: BTreeSet<String>,
}

/// The answer to `textDocument/semanticTokens/full`.
pub(crate) fn answer(analyzed: &Analyzed<'_>, encoding: Encoding) -> Value {
    let compilation = analyzed.compilation;
    let source = &compilation.files[analyzed.file];
    let parsed = parse(source.text());
    let Some(file) = SourceFile::cast(parsed.syntax()) else {
        return json!({ "data": [] });
    };
    let state = State {
        compilation,
        file: analyzed.file,
        declared: declarations(file.syntax()),
        type_names: type_names(compilation),
    };
    let mut found = Vec::new();
    for token in tokens(file.syntax()) {
        if let Some(class) = class_of(&token, &state) {
            push_split(&mut found, &token, class);
        }
    }
    found.sort_by_key(|(start, end, _)| (*start, *end));
    let data = encode(source, found, encoding);
    json!({ "data": data })
}

/// Every token inside a node, in source order.
fn tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    node.descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
}

/// What each identifier that declares a name in this file is.
fn declarations(root: &SyntaxNode) -> BTreeMap<TextSize, Class> {
    let mut found = BTreeMap::new();
    for token in tokens(root) {
        if !matches!(
            token.kind(),
            SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
        ) {
            continue;
        }
        if let Some(class) = declaration_class(&token) {
            found.insert(token.text_range().start(), class);
        }
    }
    found
}

/// The kind of an identifier that declares something, if it does.
fn declaration_class(token: &SyntaxToken) -> Option<Class> {
    let parent = token.parent()?;
    let kind = parent.kind();
    let lower = token.kind() == SyntaxKind::LowerIdent;
    let upper = token.kind() == SyntaxKind::UpperIdent;
    if kind == SyntaxKind::Fn && lower {
        Some(Class::Function)
    } else if kind == SyntaxKind::ValuesFrom && lower {
        // The word `from` (EXP-29).
        Some(Class::Keyword)
    } else if lower && is_parameter(token, kind) {
        Some(Class::Parameter)
    } else if matches!(kind, SyntaxKind::BindPat | SyntaxKind::RestPat) && lower {
        Some(Class::Variable)
    } else if matches!(kind, SyntaxKind::TypeDecl | SyntaxKind::Trait) && upper {
        Some(Class::Type)
    } else if kind == SyntaxKind::Effect && upper {
        Some(Class::Effect)
    } else if kind == SyntaxKind::Variant && upper {
        Some(Class::Variant)
    } else if matches!(
        kind,
        SyntaxKind::Field | SyntaxKind::RecordExprField | SyntaxKind::RecordPatField
    ) && lower
    {
        Some(Class::Field)
    } else if matches!(
        kind,
        SyntaxKind::GenericParam
            | SyntaxKind::AssocType
            | SyntaxKind::AssocBinding
            | SyntaxKind::BuiltInType
    ) && upper
    {
        Some(Class::Type)
    } else {
        None
    }
}

/// Whether an identifier declares a parameter of a function or closure.
fn is_parameter(token: &SyntaxToken, kind: SyntaxKind) -> bool {
    // `tag` in `Codec(tag: "type")` is as one in a call (TYP-39).
    if matches!(kind, SyntaxKind::Param | SyntaxKind::DerivedSetting) {
        return true;
    }
    kind == SyntaxKind::BindPat
        && token
            .parent()
            .and_then(|parent| parent.parent())
            .is_some_and(|above| above.kind() == SyntaxKind::ClosureParam)
}

/// The names of types in the project, to tell a type from an effect in a path.
fn type_names(compilation: &Compilation) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for (file, _) in compilation.files.iter() {
        for outline in compilation.index.outline(file) {
            collect_outline(outline, &mut names);
        }
    }
    names
}

/// Adds the names of types and traits in an outline.
fn collect_outline(outline: &Outline, names: &mut BTreeSet<String>) {
    if matches!(outline.kind, OutlineKind::Type | OutlineKind::Trait) {
        names.insert(outline.name.clone());
    }
    for child in &outline.children {
        collect_outline(child, names);
    }
}

/// The kind of a token, or `None` if it is not shown.
fn class_of(token: &SyntaxToken, state: &State<'_>) -> Option<Class> {
    let kind = token.kind();
    if kind.is_comment() {
        return Some(Class::Comment);
    }
    if matches!(
        kind,
        SyntaxKind::Quote | SyntaxKind::RawQuote | SyntaxKind::StringText | SyntaxKind::Char
    ) {
        return Some(Class::String);
    }
    if matches!(kind, SyntaxKind::Integer | SyntaxKind::Float) {
        return Some(Class::Number);
    }
    if is_keyword(kind) {
        return Some(Class::Keyword);
    }
    if is_operator(kind) {
        return Some(Class::Operator);
    }
    if !matches!(kind, SyntaxKind::LowerIdent | SyntaxKind::UpperIdent) {
        return None;
    }
    if let Some(class) = state.declared.get(&token.text_range().start()) {
        return Some(*class);
    }
    if let Some(class) = syntactic(token) {
        return Some(class);
    }
    if let Some(class) = path_base(token, state) {
        return Some(class);
    }
    if let Some(class) = spot_class(token, state) {
        return Some(class);
    }
    fallback(token)
}

/// An identifier whose meaning its syntax alone shows.
fn syntactic(token: &SyntaxToken) -> Option<Class> {
    let parent = token.parent()?;
    if parent.kind() != SyntaxKind::TypeName {
        return None;
    }
    let above = parent.parent()?;
    if above.kind() == SyntaxKind::EffectRef {
        return Some(Class::Effect);
    }
    if matches!(above.kind(), SyntaxKind::VariantPat | SyntaxKind::RecordPat) {
        return None;
    }
    Some(Class::Type)
}

/// The first name of a path in a value, which is a type or an effect.
fn path_base(token: &SyntaxToken, state: &State<'_>) -> Option<Class> {
    if token.kind() != SyntaxKind::UpperIdent {
        return None;
    }
    let parent = token.parent()?;
    if parent.kind() != SyntaxKind::NameExpr {
        return None;
    }
    let above = parent.parent()?;
    if above.kind() != SyntaxKind::FieldExpr {
        return None;
    }
    let text = token.text();
    if state.type_names.contains(text) {
        Some(Class::Type)
    } else {
        Some(Class::Effect)
    }
}

/// The kind of the declaration that the analysis says the token refers to.
fn spot_class(token: &SyntaxToken, state: &State<'_>) -> Option<Class> {
    let offset = token.text_range().start();
    let spot = state.compilation.index.at(state.file, offset)?;
    if let Some(referred) = &spot.referred {
        if let Some(place) = referred.place
            && place.file == state.file
            && let Some(class) = state.declared.get(&place.range.start())
        {
            return Some(*class);
        }
        if let Some(class) = header_class(&referred.header) {
            return Some(class);
        }
    }
    spot.name.as_ref().map(|_| Class::Variable)
}

/// The kind of a declaration from the header that the analysis keeps for it.
fn header_class(header: &str) -> Option<Class> {
    let mut text = header.trim_start();
    if let Some(rest) = text.strip_prefix("pub") {
        if rest.starts_with('(') {
            text = rest
                .split_once(')')
                .map_or(rest, |(_, after)| after)
                .trim_start();
        } else if rest.starts_with(char::is_whitespace) {
            text = rest.trim_start();
        }
    }
    if text.starts_with("fn ") || text.starts_with("fn(") {
        Some(Class::Function)
    } else if text.starts_with("effect ") {
        Some(Class::Effect)
    } else if text.starts_with("type ") || text.starts_with("opaque ") || text.starts_with("trait ")
    {
        Some(Class::Type)
    } else if text.starts_with("let ") {
        Some(Class::Variable)
    } else if text.starts_with("import ") || text.starts_with("impl ") {
        None
    } else if text.starts_with(|character: char| character.is_ascii_uppercase()) {
        Some(Class::Variant)
    } else if text.contains(':') {
        Some(Class::Field)
    } else {
        None
    }
}

/// A name whose kind no other rule found.
fn fallback(token: &SyntaxToken) -> Option<Class> {
    if token.kind() == SyntaxKind::UpperIdent {
        return Some(Class::Variant);
    }
    let parent = token.parent()?;
    if parent.kind() == SyntaxKind::FieldExpr {
        return Some(Class::Field);
    }
    Some(Class::Variable)
}

/// Whether a token kind is a keyword.
fn is_keyword(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::SelfTypeKw
            | SyntaxKind::BreakKw
            | SyntaxKind::ContinueKw
            | SyntaxKind::DeferKw
            | SyntaxKind::DerivingKw
            | SyntaxKind::DoesKw
            | SyntaxKind::EffectKw
            | SyntaxKind::ElseKw
            | SyntaxKind::ExternKw
            | SyntaxKind::FalseKw
            | SyntaxKind::FnKw
            | SyntaxKind::ForKw
            | SyntaxKind::HandleKw
            | SyntaxKind::IfKw
            | SyntaxKind::ImplKw
            | SyntaxKind::ImportKw
            | SyntaxKind::InKw
            | SyntaxKind::KeptKw
            | SyntaxKind::LetKw
            | SyntaxKind::LocalKw
            | SyntaxKind::MatchKw
            | SyntaxKind::MutKw
            | SyntaxKind::OnceKw
            | SyntaxKind::OpaqueKw
            | SyntaxKind::PubKw
            | SyntaxKind::ResumeKw
            | SyntaxKind::ReturnKw
            | SyntaxKind::SelfKw
            | SyntaxKind::StopKw
            | SyntaxKind::TestKw
            | SyntaxKind::TraitKw
            | SyntaxKind::TrueKw
            | SyntaxKind::TypeKw
            | SyntaxKind::UniqueKw
            | SyntaxKind::WhileKw
            | SyntaxKind::WithKw
    )
}

/// Whether a token kind is an operator.
fn is_operator(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::AmpAmp
            | SyntaxKind::Arrow
            | SyntaxKind::At
            | SyntaxKind::Bang
            | SyntaxKind::BangEq
            | SyntaxKind::DotDot
            | SyntaxKind::DotDotEq
            | SyntaxKind::Eq
            | SyntaxKind::EqEq
            | SyntaxKind::FatArrow
            | SyntaxKind::Gt
            | SyntaxKind::GtEq
            | SyntaxKind::Lt
            | SyntaxKind::LtEq
            | SyntaxKind::Minus
            | SyntaxKind::MinusEq
            | SyntaxKind::Percent
            | SyntaxKind::PercentEq
            | SyntaxKind::Pipe
            | SyntaxKind::PipeGt
            | SyntaxKind::PipePipe
            | SyntaxKind::Plus
            | SyntaxKind::PlusEq
            | SyntaxKind::Question
            | SyntaxKind::Slash
            | SyntaxKind::SlashEq
            | SyntaxKind::Star
            | SyntaxKind::StarEq
    )
}

/// Adds the tokens of a token, splitting one that covers several lines.
fn push_split(found: &mut Vec<(TextSize, TextSize, Class)>, token: &SyntaxToken, class: Class) {
    let range = token.text_range();
    if !token.text().contains('\n') {
        found.push((range.start(), range.end(), class));
        return;
    }
    let mut offset = usize::from(range.start());
    for line in token.text().split('\n') {
        let content = line.strip_suffix('\r').unwrap_or(line);
        if !content.is_empty() {
            let start = byte(offset);
            let end = byte(offset.saturating_add(content.len()));
            found.push((start, end, class));
        }
        offset = offset.saturating_add(line.len()).saturating_add(1);
    }
}

/// A byte offset as a text size.
fn byte(offset: usize) -> TextSize {
    TextSize::try_from(offset).unwrap_or(TextSize::from(u32::MAX))
}

/// The tokens as rows of numbers in the protocol's order.
fn encode(
    source: &Source,
    found: Vec<(TextSize, TextSize, Class)>,
    encoding: Encoding,
) -> Vec<u32> {
    let mut data = Vec::new();
    let mut previous_line = 0;
    let mut previous_character = 0;
    for (start, end, class) in found {
        let first = text::position(source, start, encoding);
        let last = text::position(source, end, encoding);
        if first.line != last.line {
            continue;
        }
        let length = last.character.saturating_sub(first.character);
        if length == 0 {
            continue;
        }
        let delta_line = first.line.saturating_sub(previous_line);
        let delta_character = if delta_line == 0 {
            first.character.saturating_sub(previous_character)
        } else {
            first.character
        };
        data.extend([delta_line, delta_character, length, class.index(), 0]);
        previous_line = first.line;
        previous_character = first.character;
    }
    data
}
