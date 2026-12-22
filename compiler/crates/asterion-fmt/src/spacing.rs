//! Blank lines between the steps of long code, and between declarations.
//!
//! This works on code that is formatted already, because how many lines something takes is only known
//! then. Blank lines are not counted, so that the ones that are added change nothing for the next
//! time.

use std::mem;

use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

/// How many lines a block or a list may have before it is seen as long.
const FEW_LINES: usize = 10;

/// From how many lines on, a statement or an arm is seen as one that takes several lines. A value
/// that only goes on in a second line is not.
const TALL: usize = 3;

/// Adds blank lines to `text`, which was formatted and whose tree is `root`.
pub(crate) fn separate(root: &SyntaxNode, text: &str) -> String {
    let mut places = Vec::new();
    for list in root.descendants() {
        let Some(are_apart) = rule(list.kind()) else {
            continue;
        };
        let parts = parts(&list, text);
        let lines: usize = parts.iter().map(|part| part.lines + part.comments).sum();
        if lines <= FEW_LINES && list.kind() != SyntaxKind::SourceFile {
            continue;
        }
        let mut paragraph = 0;
        for (index, part) in parts.iter().enumerate().skip(1) {
            let adds = !part.after_blank
                && Place::between(&parts, paragraph, index).is_some_and(|place| are_apart(&place));
            if adds {
                places.extend(part.start);
            }
            if adds || part.after_blank {
                paragraph = index;
            }
        }
    }
    places.sort_unstable();
    with_line_breaks(text, &places)
}

fn with_line_breaks(text: &str, places: &[usize]) -> String {
    let mut result = String::with_capacity(text.len() + places.len());
    let mut last = 0;
    for place in places {
        result.push_str(text.get(last..*place).unwrap_or_default());
        result.push('\n');
        last = *place;
    }
    result.push_str(text.get(last..).unwrap_or_default());
    result
}

/// What decides about a blank line between two parts of a list.
type Rule = fn(&Place<'_>) -> bool;

fn rule(kind: SyntaxKind) -> Option<Rule> {
    const RULES: &[(Rule, &[SyntaxKind])] = &[
        (declarations_are_apart, &[SyntaxKind::SourceFile]),
        (statements_are_apart, &[SyntaxKind::Block]),
        (
            arms_are_apart,
            &[
                SyntaxKind::MatchArmList,
                SyntaxKind::ClauseList,
                SyntaxKind::MemberList,
                SyntaxKind::FieldList,
                SyntaxKind::TypeDecl,
            ],
        ),
    ];
    let found = RULES.iter().find(|(_, kinds)| kinds.contains(&kind));
    found.map(|(rule, _)| *rule)
}

/// A statement, an arm, a member, or a declaration, with the comments above it.
struct Part {
    kind: SyntaxKind,
    /// How many lines it takes without the comments.
    lines: usize,
    /// How many lines the comments above it take.
    comments: usize,
    /// Where its first line starts, unless something else is on that line.
    start: Option<usize>,
    after_blank: bool,
}

impl Part {
    fn is_tall(&self) -> bool {
        self.lines >= TALL
    }

    fn is_with(&self) -> bool {
        self.kind == SyntaxKind::WithStmt
    }

    /// Whether it only gives names to values or handlers, which others then use.
    fn is_let(&self) -> bool {
        self.is_with() || self.kind == SyntaxKind::LetStmt
    }
}

/// The place between two parts.
struct Place<'parts> {
    /// The parts before `last`, up to the blank line before them.
    earlier: &'parts [Part],
    last: &'parts Part,
    next: &'parts Part,
    after_next: Option<&'parts Part>,
}

impl<'parts> Place<'parts> {
    /// The place before the part at `index`, in a paragraph that starts at `paragraph`.
    fn between(parts: &'parts [Part], paragraph: usize, index: usize) -> Option<Self> {
        let (last, earlier) = parts.get(paragraph..index)?.split_last()?;
        Some(Self {
            earlier,
            last,
            next: parts.get(index)?,
            after_next: parts.get(index + 1),
        })
    }
}

impl Place<'_> {
    /// Whether a long `let` is before a single line, and something else begins after that.
    fn next_uses_last(&self) -> bool {
        let begins =
            |part: &Part| part.is_let() || part.is_tall() || part.comments > 0 || part.after_blank;
        self.last.kind == SyntaxKind::LetStmt
            && !self.next.is_let()
            && !self.next.is_tall()
            && self.after_next.is_some_and(begins)
    }
}

fn parts(list: &SyntaxNode, text: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    // Where the comments before the next part start, and how many lines they take.
    let mut above = (None, 0);
    for child in list.children_with_tokens() {
        let start = start_of_line(text, child.text_range().start().into());
        let all_lines = lines(&child, text);
        match child {
            SyntaxElement::Token(token) if token.kind().is_comment() && start.is_some() => {
                above = (above.0.or(start), above.1 + all_lines);
            }
            SyntaxElement::Node(node) if is_part(&node) => {
                let docs = asterion_syntax::child_tokens(&node);
                let docs = docs.filter(|token| token.kind() == SyntaxKind::DocComment);
                let docs: usize = docs.map(|token| lines(&token.into(), text)).sum();
                let (comment, comments) = mem::take(&mut above);
                let start = comment.or(start);
                let before = start.and_then(|start| text.get(..start));
                parts.push(Part {
                    kind: node.kind(),
                    lines: all_lines.saturating_sub(docs),
                    comments: comments + docs,
                    start,
                    after_blank: before.is_some_and(|before| before.ends_with("\n\n")),
                });
            }
            SyntaxElement::Token(_) | SyntaxElement::Node(_) => {}
        }
    }
    parts
}

/// Whether a child of a list is one of its elements. Of a type, only its variants are.
fn is_part(child: &SyntaxNode) -> bool {
    let in_type = child
        .parent()
        .is_some_and(|parent| parent.kind() == SyntaxKind::TypeDecl);
    !in_type || child.kind() == SyntaxKind::Variant
}

/// The number of lines with code or comments.
fn lines(element: &SyntaxElement, text: &str) -> usize {
    let range = element.text_range();
    let code = text.get(usize::from(range.start())..usize::from(range.end()));
    let lines = code.unwrap_or_default().lines();
    lines.filter(|line| !line.trim().is_empty()).count()
}

/// Where the line starts on which `place` is the first thing.
fn start_of_line(text: &str, place: usize) -> Option<usize> {
    let before = text.get(..place)?.trim_end_matches(' ');
    let is_first = before.is_empty() || before.ends_with('\n');
    is_first.then_some(before.len())
}

/// Between two arms, clauses, members, fields, or variants, if one of them takes several lines, or
/// the second one has a comment.
fn arms_are_apart(place: &Place<'_>) -> bool {
    place.last.is_tall() || place.next.is_tall() || place.next.comments > 0
}

/// Between two statements:
/// - after one that takes several lines, unless it is a `let` and only a single line is after it,
///   which then uses it;
/// - before one with a comment;
/// - before the first `let` or `with` after something else;
/// - before one that takes several lines, unless only a single line is before it, which then prepares
///   it;
/// - around several `with` lines.
fn statements_are_apart(place: &Place<'_>) -> bool {
    let Place {
        earlier,
        last,
        next,
        after_next,
    } = place;
    if next.comments > 0 || next.is_let() && !last.is_let() {
        return true;
    }
    if last.is_tall() {
        return !place.next_uses_last();
    }
    let Some(before_last) = earlier.last() else {
        return false;
    };
    let ends_group = before_last.is_with() && last.is_with() && !next.is_with();
    let starts_group = !last.is_with() && next.is_with() && after_next.is_some_and(Part::is_with);
    next.is_tall() || ends_group || starts_group
}

/// Between two declarations, except for two that have one line and no comment, such as short types.
/// Those may be a group. Functions never are.
fn declarations_are_apart(place: &Place<'_>) -> bool {
    let Place { last, next, .. } = place;
    let stands_alone = |part: &Part| part.kind == SyntaxKind::Fn || part.lines > 1;
    let are_imports = last.kind == SyntaxKind::Import && next.kind == SyntaxKind::Import;
    !are_imports && (stands_alone(last) || stands_alone(next) || next.comments > 0)
}
