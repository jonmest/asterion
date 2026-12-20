//! Which lines of a document can be folded: blocks, matches, declarations, comments, and imports.

use asterion_compile::asterion_syntax::ast::{AstNode, SourceFile};
use asterion_compile::asterion_syntax::parse;
use asterion_compile::asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use asterion_span::{TextRange, TextSize};
use serde_json::{Value, json};

use crate::text::{self, Encoding};

/// A part of the text that can be folded.
struct Fold {
    range: TextRange,
    kind: Option<&'static str>,
}

/// Lines of a group of line comments that belong together.
struct CommentGroup {
    start: TextSize,
    end: TextSize,
    start_line: u32,
    end_line: u32,
}

/// A fold as line numbers.
struct LineFold {
    start: u32,
    end: u32,
    kind: Option<&'static str>,
}

/// Lines of a group of imports that belong together.
struct ImportGroup {
    start: TextSize,
    end: TextSize,
    start_line: u32,
    end_line: u32,
}

/// The answer to `textDocument/foldingRange`.
pub(crate) fn answer(source: &str, encoding: Encoding) -> Value {
    let parsed = parse(source);
    let Some(file) = SourceFile::cast(parsed.syntax()) else {
        return json!([]);
    };
    let mut folds = Vec::new();
    add_nodes(&file, &mut folds);
    add_comments(&file, source, encoding, &mut folds);
    add_imports(&file, source, encoding, &mut folds);
    ranges(source, encoding, folds)
}

/// Adds a fold for each block, match, type declaration, and effect declaration.
fn add_nodes(file: &SourceFile, folds: &mut Vec<Fold>) {
    for node in file.syntax().descendants() {
        if matches!(
            node.kind(),
            SyntaxKind::Block | SyntaxKind::MatchExpr | SyntaxKind::TypeDecl | SyntaxKind::Effect
        ) && let Some(range) = trimmed(&node)
        {
            folds.push(Fold { range, kind: None });
        }
    }
}

/// Adds a fold for each comment of several lines.
fn add_comments(file: &SourceFile, source: &str, encoding: Encoding, folds: &mut Vec<Fold>) {
    let mut group: Option<CommentGroup> = None;
    for token in tokens(file.syntax()) {
        let kind = token.kind();
        if matches!(kind, SyntaxKind::LineComment | SyntaxKind::DocComment) {
            add_comment_line(&token, source, encoding, &mut group, folds);
        } else if matches!(kind, SyntaxKind::BlockComment) {
            push_comment_group(group.take(), folds);
            if token.text().contains('\n') {
                folds.push(Fold {
                    range: token.text_range(),
                    kind: Some("comment"),
                });
            }
        } else if !kind.is_trivia() {
            push_comment_group(group.take(), folds);
        }
    }
    push_comment_group(group, folds);
}

/// Adds one line of a line comment to the current group, or starts a new group.
fn add_comment_line(
    token: &SyntaxToken,
    source: &str,
    encoding: Encoding,
    group: &mut Option<CommentGroup>,
    folds: &mut Vec<Fold>,
) {
    let range = token.text_range();
    let start_line = line(source, range.start(), encoding);
    let end_line = line(source, range.end(), encoding);
    if let Some(current) = group
        && start_line == current.end_line + 1
    {
        current.end = range.end();
        current.end_line = end_line;
        return;
    }
    push_comment_group(group.take(), folds);
    *group = Some(CommentGroup {
        start: range.start(),
        end: range.end(),
        start_line,
        end_line,
    });
}

/// Adds the group of comments if it covers several lines.
fn push_comment_group(group: Option<CommentGroup>, folds: &mut Vec<Fold>) {
    if let Some(group) = group
        && group.end_line > group.start_line
    {
        folds.push(Fold {
            range: TextRange::new(group.start, group.end),
            kind: Some("comment"),
        });
    }
}

/// Adds a fold for each group of adjacent imports.
fn add_imports(file: &SourceFile, source: &str, encoding: Encoding, folds: &mut Vec<Fold>) {
    let mut group: Option<ImportGroup> = None;
    for import in file.imports() {
        let Some(range) = trimmed(import.syntax()) else {
            continue;
        };
        let start_line = line(source, range.start(), encoding);
        let end_line = line(source, range.end(), encoding);
        if let Some(current) = &mut group
            && start_line <= current.end_line + 1
        {
            current.end = range.end();
            current.end_line = end_line;
            continue;
        }
        push_import_group(group.take(), folds);
        group = Some(ImportGroup {
            start: range.start(),
            end: range.end(),
            start_line,
            end_line,
        });
    }
    push_import_group(group, folds);
}

/// Adds the group of imports if it covers several lines.
fn push_import_group(group: Option<ImportGroup>, folds: &mut Vec<Fold>) {
    if let Some(group) = group
        && group.end_line > group.start_line
    {
        folds.push(Fold {
            range: TextRange::new(group.start, group.end),
            kind: Some("imports"),
        });
    }
}

/// Every token inside a node, in source order.
fn tokens(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    node.descendants_with_tokens()
        .filter_map(SyntaxElement::into_token)
}

/// The range of a node without comments and spaces around it.
fn trimmed(node: &SyntaxNode) -> Option<TextRange> {
    let mut tokens = tokens(node).filter(|token| !token.kind().is_trivia());
    let first = tokens.next()?;
    let end = tokens
        .last()
        .map_or(first.text_range().end(), |token| token.text_range().end());
    Some(TextRange::new(first.text_range().start(), end))
}

/// The line of an offset, counted from zero.
fn line(source: &str, offset: TextSize, encoding: Encoding) -> u32 {
    text::position(source, offset, encoding).line
}

/// The folds as the protocol writes them, sorted by where they start.
fn ranges(source: &str, encoding: Encoding, folds: Vec<Fold>) -> Value {
    let mut found: Vec<LineFold> = folds
        .into_iter()
        .filter_map(|fold| {
            let start = line(source, fold.range.start(), encoding);
            let end = line(source, fold.range.end(), encoding);
            (end > start).then_some(LineFold {
                start,
                end,
                kind: fold.kind,
            })
        })
        .collect();
    found.sort_by_key(|fold| (fold.start, fold.end));
    found.dedup_by(|left, right| left.start == right.start && left.end == right.end);
    Value::Array(
        found
            .into_iter()
            .map(|fold| {
                let mut range = json!({ "startLine": fold.start, "endLine": fold.end });
                if let Some(kind) = fold.kind
                    && let Some(fields) = range.as_object_mut()
                {
                    fields.insert("kind".to_owned(), json!(kind));
                }
                range
            })
            .collect(),
    )
}
