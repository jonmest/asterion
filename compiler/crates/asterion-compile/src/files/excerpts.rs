//! Code that is not a whole file: lines that a person types to try something (CMD-04), and the
//! examples in documentation comments (CMD-05). Both are declarations, and then statements.
//!
//! The compiler reads them as a file, with `fn main` or `test` around the statements. What is added
//! has no line break, except at the end, and what is around an example becomes spaces. So all code
//! keeps its line, and messages show the text as the person wrote it.

use std::iter;
use std::ops::Range;

use asterion_span::{TextRange, TextSize};
use asterion_syntax::{Entry, SyntaxKind, SyntaxNode};

use crate::files::{Origin, Source};

/// Code that is not a whole file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excerpt {
    /// The text that messages show.
    pub(crate) source: Source,
    /// What the compiler reads.
    pub(crate) code: String,
    pub(crate) added: Added,
}

/// What the code has and the text does not, besides the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Added {
    at: TextSize,
    length: TextSize,
    /// The length of the text.
    end: TextSize,
}

impl Added {
    /// The place in the text of a place in the code. What was added is between two characters.
    pub(crate) fn in_text(self, range: TextRange) -> TextRange {
        let place = |offset: TextSize| {
            let moved = if offset <= self.at {
                offset
            } else {
                offset
                    .checked_sub(self.length)
                    .unwrap_or(self.at)
                    .max(self.at)
            };
            moved.min(self.end)
        };
        TextRange::new(place(range.start()), place(range.end()))
    }
}

/// The kinds of declarations. A `let` is a statement here.
const DECLARATIONS: [SyntaxKind; 9] = [
    SyntaxKind::Import,
    SyntaxKind::Fn,
    SyntaxKind::TypeDecl,
    SyntaxKind::Trait,
    SyntaxKind::Effect,
    SyntaxKind::Impl,
    SyntaxKind::Extern,
    SyntaxKind::Test,
    SyntaxKind::Const,
];

impl Excerpt {
    /// The program that consists of the lines in `source`, whose effects are found out instead of
    /// written. `None` if there is no statement, so that the text is a file as any other.
    #[must_use]
    pub fn program(source: Source) -> Option<Self> {
        let code = source.text.clone();
        let start = first_statement(&code)?;
        Some(Self::with(source, code, "fn main() -> Unit { ", start))
    }

    /// The example in the lines `lines` of a file, in a documentation comment. It is a test called
    /// `name` of the module, or only declarations, which are compiled and not run.
    #[must_use]
    pub fn example(module: &Source, lines: Range<usize>, name: &str) -> Self {
        let source = Source {
            origin: Origin::Example,
            ..module.clone()
        };
        let code = without_comment(&source.text, &lines);
        let start = first_statement(&code);
        let name = name.replace(['"', '\\', '$'], " ");
        match start {
            Some(start) => Self::with(source, code, &format!("test \"{name}\" {{ "), start),
            None => Self::with(source, code, "", 0),
        }
    }

    /// The code with `head` before its statements, which start at `start`.
    fn with(source: Source, mut code: String, head: &str, start: usize) -> Self {
        let size = |offset| TextSize::try_from(offset).unwrap_or_default();
        let added = Added {
            at: size(start),
            length: size(head.len()),
            end: size(source.text.len()),
        };
        if !head.is_empty() {
            code.insert_str(start, head);
            code.push_str("\n}\n");
        }
        Self {
            source,
            code,
            added,
        }
    }
}

/// Where the first statement starts, without the comments before it.
fn first_statement(code: &str) -> Option<usize> {
    let parsed = asterion_syntax::parse_as(Entry::Fragment, code);
    let is_statement = |node: &SyntaxNode| !DECLARATIONS.contains(&node.kind());
    let root = parsed.syntax();
    let statement = root.children().find(is_statement);
    let inside = statement
        .iter()
        .flat_map(asterion_syntax::descendant_tokens);
    // Text that is no code at all is a token of the file.
    let mut tokens =
        inside.chain(asterion_syntax::child_tokens(&root).filter(|_| statement.is_none()));
    let first = tokens.find(|token| !token.kind().is_trivia())?;
    Some(usize::from(first.text_range().start()))
}

/// The text up to the end of some of its lines, with a space for each byte before them and for the
/// `///` that they start with.
fn without_comment(text: &str, lines: &Range<usize>) -> String {
    let mut code = String::new();
    for (number, line) in text.split_inclusive('\n').enumerate().take(lines.end) {
        let content = line.trim_end_matches(['\r', '\n']);
        let kept = if lines.contains(&number) {
            let inside = content.trim_start();
            let inside = inside.strip_prefix("///").unwrap_or(inside);
            inside.strip_prefix(' ').unwrap_or(inside)
        } else {
            ""
        };
        code.extend(iter::repeat_n(' ', content.len() - kept.len()));
        code.push_str(kept);
        code.push_str(line.get(content.len()..).unwrap_or_default());
    }
    code
}

#[cfg(test)]
mod tests {
    use asterion_span::{TextRange, TextSize};

    use super::Excerpt;
    use crate::files::{Origin, Source};

    fn source(text: &str) -> Source {
        Source {
            path: "a.ast".to_owned(),
            module: "main".to_owned(),
            text: text.to_owned(),
            origin: Origin::Source,
        }
    }

    // [CMD-04]
    #[test]
    fn statements_become_main_and_keep_their_lines() {
        let text = "import std/list\n\n// First.\nlet a = 1\nprint_line(\"${a}\")\n";
        let excerpt = Excerpt::program(source(text)).unwrap();
        let expected = "import std/list\n\n// First.\nfn main() -> Unit { let a = 1\n\
                        print_line(\"${a}\")\n\n}\n";
        assert_eq!(excerpt.code, expected);
        let range = |start: usize, end: usize| {
            TextRange::new(
                TextSize::try_from(start).unwrap(),
                TextSize::try_from(end).unwrap(),
            )
        };
        let place = |word: &str| {
            let at = excerpt.code.rfind(word).unwrap();
            let found = excerpt.added.in_text(range(at, at + word.len()));
            text.get(usize::from(found.start())..usize::from(found.end()))
        };
        for word in ["std/list", "let a", "print_line"] {
            assert_eq!(place(word), Some(word));
        }
        assert_eq!(place("main"), Some(""));
        assert_eq!(Excerpt::program(source("fn main() -> Unit {}\n")), None);
    }

    // [CMD-05]
    #[test]
    fn an_example_becomes_a_test_at_the_same_place() {
        let text = "/// Ä sum.\n/// ```ml\n/// import cart\n/// assert(cart.sum() == 1)\n/// ```\n\
                    pub fn sum() -> i32 { 1 }\n";
        let excerpt = Excerpt::example(&source(text), 2..4, "example of `sum`");
        let expected = format!(
            "{}\n{}\n    import cart\n    test \"example of `sum`\" {{ assert(cart.sum() == 1)\n\n}}\n",
            " ".repeat(11),
            " ".repeat(9)
        );
        assert_eq!(excerpt.code, expected);
        let declared =
            Excerpt::example(&source("/// ```ml\n/// type A = | B\n/// ```\n"), 1..2, "");
        assert_eq!(declared.code.trim(), "type A = | B");
    }
}
