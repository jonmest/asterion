//! The examples in documentation comments (CMD-05): the blocks of code that are marked `ml`.

use std::ops::Range;

use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

/// How a block of Asterion code starts in Markdown.
const START: &str = "```ml";
/// How a block ends.
const END: &str = "```";

/// An example in a comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    /// What it is an example of, such as ``example of `total` ``, with a number if there are several.
    pub name: String,
    /// The lines of its code in the file, counted from zero.
    pub lines: Range<usize>,
}

/// The examples in the comments of a file, in the order of the code.
#[must_use]
pub fn find(text: &str) -> Vec<Example> {
    let parsed = asterion_syntax::parse(text);
    let mut found: Vec<Example> = Vec::new();
    for node in parsed.syntax().descendants() {
        let comments = asterion_syntax::child_tokens(&node);
        let comments: Vec<_> = comments
            .filter(|token| token.kind() == SyntaxKind::DocComment)
            .collect();
        for lines in blocks(text, &comments) {
            let of = subject(&node);
            let count = found.iter().filter(|example| example.name.ends_with(&of));
            let name = match count.count() {
                0 => format!("example of {of}"),
                before => format!("example {} of {of}", before + 1),
            };
            found.push(Example { name, lines });
        }
    }
    found
}

/// What a comment is about. A comment at the top of a file is a part of the file itself.
fn subject(node: &SyntaxNode) -> String {
    let name = |node: &SyntaxNode| {
        let is_name = |kind| [SyntaxKind::LowerIdent, SyntaxKind::UpperIdent].contains(&kind);
        let mut tokens = asterion_syntax::child_tokens(node);
        let token = tokens.find(|token| is_name(token.kind()))?;
        Some(token.text().to_owned())
    };
    if node.kind() == SyntaxKind::SourceFile {
        return "the module".to_owned();
    }
    // What is inside of another declaration has its name before it.
    let around = node.ancestors().skip(1).find_map(|node| name(&node));
    let names = [around, name(node)];
    let names: Vec<_> = names.into_iter().flatten().collect();
    format!("`{}`", names.join("."))
}

/// The lines of code between the marks in some comments, each of which is one line.
fn blocks(text: &str, comments: &[SyntaxToken]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = None;
    for comment in comments {
        let at = usize::from(comment.text_range().start());
        let line = text.get(..at).unwrap_or_default().matches('\n').count();
        let content = comment.text().trim_start_matches('/').trim();
        match start {
            None if content == START => start = Some(line + 1),
            Some(first) if content == END => {
                found.push(first..line);
                start = None;
            }
            None | Some(_) => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::find;

    // [CMD-05]
    #[test]
    fn examples_are_named_after_what_they_are_about() {
        let text = "/// Prices.\n/// ```ml\n/// let a = 1\n/// ```\n\n\
                    /// ```ml\n/// a\n/// b\n/// ```\n/// ```text\n/// no\n/// ```\n/// ```ml\n/// c\n/// ```\n\
                    pub fn total() -> i32 { 1 }\n\n\
                    effect Shop {\n  /// ```ml\n  /// d\n  /// ```\n  fn buy() -> Unit\n}\n";
        let found = find(text).into_iter();
        let found: Vec<_> = found.map(|example| (example.name, example.lines)).collect();
        let expected = [
            ("example of the module", 2..3),
            ("example of `total`", 6..8),
            ("example 2 of `total`", 13..14),
            ("example of `Shop.buy`", 19..20),
        ];
        let expected = expected.map(|(name, lines)| (name.to_owned(), lines));
        assert_eq!(found, expected);
    }
}
