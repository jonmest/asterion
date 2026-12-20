//! Operators, method calls, and pipelines, which can continue over several lines.
//!
//! Chains are collected in loops, because they can be much longer than code is deep.

use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::comments::{self, Between};
use crate::doc::Doc;

/// Operators that group with each other.
const LEVELS: &[&[SyntaxKind]] = &[
    &[SyntaxKind::PipePipe],
    &[SyntaxKind::AmpAmp],
    &[
        SyntaxKind::EqEq,
        SyntaxKind::BangEq,
        SyntaxKind::Lt,
        SyntaxKind::LtEq,
        SyntaxKind::Gt,
        SyntaxKind::GtEq,
    ],
    &[SyntaxKind::DotDot, SyntaxKind::DotDotEq],
    &[SyntaxKind::Plus, SyntaxKind::Minus],
    &[SyntaxKind::Star, SyntaxKind::Slash, SyntaxKind::Percent],
];

/// Operators without spaces around them.
const RANGES: &[SyntaxKind] = &[SyntaxKind::DotDot, SyntaxKind::DotDotEq];

/// At the start of a line, `-` would begin a new statement (GRM-02). `||` stays at the end too.
const AT_LINE_END: &[SyntaxKind] = &[SyntaxKind::Minus, SyntaxKind::PipePipe];

/// From how many calls on, a chain may be split.
const MANY_CALLS: usize = 3;

/// Formats `node` if it is a chain.
pub(super) fn chain(node: &SyntaxNode) -> Option<Doc> {
    let first = node.first_child();
    let kind = node.kind();
    let is_pipeline = kind == SyntaxKind::PipeExpr
        || kind == SyntaxKind::QuestionExpr
            && first.is_some_and(|first| first.kind() == SyntaxKind::PipeExpr);
    let formatted = if is_pipeline {
        pipeline(node)
    } else if kind == SyntaxKind::BinaryExpr {
        operators(node)
    } else if is_postfix(kind) {
        calls(node)
    } else {
        return None;
    };
    Some(formatted.unwrap_or_else(|| comments::verbatim(node)))
}

/// Formats `a + b - c`. Returns `None` if there are comments inside.
fn operators(node: &SyntaxNode) -> Option<Doc> {
    let level = LEVELS
        .iter()
        .find(|level| operator(node, level).is_some())?;
    let mut rest = Vec::new();
    let mut current = node.clone();
    while let Some(operator) = operator(&current, level) {
        if comments::direct_comments(&current).next().is_some() {
            return None;
        }
        let right = super::node(&current.last_child()?);
        let sign = Doc::text(operator.text());
        rest.push(if RANGES.contains(&operator.kind()) {
            [sign, right].into()
        } else if AT_LINE_END.contains(&operator.kind()) {
            [" ".into(), sign, Doc::Line, right].into()
        } else {
            [Doc::Line, sign, " ".into(), right].into()
        });
        current = current.first_child()?;
    }
    rest.reverse();
    Some(Doc::from([super::node(&current), Doc::Concat(rest).indent()]).group())
}

/// The operator of `node` if it is one of `level`.
fn operator(node: &SyntaxNode, level: &[SyntaxKind]) -> Option<SyntaxToken> {
    if node.kind() != SyntaxKind::BinaryExpr {
        return None;
    }
    let mut tokens = asterion_syntax::child_tokens(node);
    tokens.find(|token| level.contains(&token.kind()))
}

/// Formats `x |> f() |> g()?`. Returns `None` if there are comments in unusual places.
fn pipeline(node: &SyntaxNode) -> Option<Doc> {
    let mut stages = Vec::new();
    let mut breaks = false;
    let mut current = node.clone();
    let mut questions = 0;
    loop {
        if current.kind() == SyntaxKind::QuestionExpr && first_is_pipeline(&current) {
            if comments::direct_comments(&current).next().is_some() {
                return None;
            }
            questions += 1;
        } else if current.kind() == SyntaxKind::PipeExpr {
            let arrow = token(&current, SyntaxKind::PipeGt)?;
            breaks |= comments::breaks_before(&arrow);
            let Between { trailing, leading } = comments::comments_before(&current, &arrow)?;
            let mut stage = leading;
            stage.extend([Doc::text("|> "), super::node(&current.last_child()?)]);
            stage.push(Doc::text("?".repeat(questions)));
            stages.push((trailing, Doc::Concat(stage)));
            questions = 0;
        } else {
            break;
        }
        current = current.first_child()?;
    }
    stages.reverse();
    let line = if breaks { Doc::HardLine } else { Doc::Line };
    let stages = stages
        .into_iter()
        .flat_map(|(trailing, stage)| [Doc::Concat(trailing), line.clone(), stage])
        .collect();
    Some(Doc::from([super::node(&current), Doc::Concat(stages).indent()]).group())
}

fn first_is_pipeline(node: &SyntaxNode) -> bool {
    let first = node.first_child().map(|child| child.kind());
    matches!(first, Some(SyntaxKind::PipeExpr | SyntaxKind::QuestionExpr))
}

fn token(node: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxToken> {
    let mut tokens = asterion_syntax::child_tokens(node);
    tokens.find(|token| token.kind() == kind)
}

fn is_postfix(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::FieldExpr
            | SyntaxKind::CallExpr
            | SyntaxKind::IndexExpr
            | SyntaxKind::QuestionExpr
    )
}

/// `.name` with everything up to the next `.`.
struct Link {
    /// Comments at the end of the line before.
    trailing: Vec<Doc>,
    parts: Vec<Doc>,
    kind: LinkKind,
    /// Whether it started a line.
    breaks_before: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkKind {
    Field,
    Call,
}

/// Formats `items.filter(f).map(g)`. Returns `None` if there are comments in unusual places.
fn calls(node: &SyntaxNode) -> Option<Doc> {
    let mut links = Vec::new();
    // What follows the name of the link that is being read, in reverse.
    let mut suffixes = Vec::new();
    let mut kind = LinkKind::Field;
    let mut current = node.clone();
    while is_postfix(current.kind()) {
        if current.kind() == SyntaxKind::FieldExpr {
            let parts = suffixes.drain(..).rev().collect();
            links.push(link(&current, kind, parts)?);
            kind = LinkKind::Field;
        } else {
            if comments::direct_comments(&current).next().is_some() {
                return None;
            }
            if current.kind() == SyntaxKind::CallExpr {
                kind = LinkKind::Call;
            }
            suffixes.push(suffix(&current)?);
        }
        current = current.first_child()?;
    }
    links.reverse();
    let mut head = vec![super::node(&current)];
    head.extend(suffixes.into_iter().rev());
    // `List.of(1)` stays together.
    let on_type = current
        .first_token()
        .is_some_and(|name| name.kind() == SyntaxKind::UpperIdent);
    let is_constructor = |link: &Link| link.kind == LinkKind::Call && !link.breaks_before;
    if on_type && links.first().is_some_and(is_constructor) {
        head.extend(links.remove(0).parts);
    }
    Some(join_links(head, links))
}

/// Reads `.name`, which is followed by `suffixes`.
fn link(field: &SyntaxNode, kind: LinkKind, suffixes: Vec<Doc>) -> Option<Link> {
    let dot = token(field, SyntaxKind::Dot)?;
    let Between { trailing, leading } = comments::comments_before(field, &dot)?;
    let breaks_before = (kind == LinkKind::Call && comments::breaks_before(&dot))
        || !trailing.is_empty()
        || !leading.is_empty();
    let mut parts = leading;
    parts.push(Doc::text(format!(".{}", field.last_token()?.text())));
    parts.extend(suffixes);
    Some(Link {
        trailing,
        parts,
        kind,
        breaks_before,
    })
}

/// `(a, b)`, `(a) { b }`, `{ b }`, `[i]`, or `?`.
fn suffix(node: &SyntaxNode) -> Option<Doc> {
    let kind = node.kind();
    if kind == SyntaxKind::QuestionExpr {
        return Some("?".into());
    }
    if kind == SyntaxKind::CallExpr {
        return Some(call(node));
    }
    let last = super::node(&node.last_child()?);
    Some(if kind == SyntaxKind::IndexExpr {
        ["[".into(), last, "]".into()].into()
    } else {
        last
    })
}

/// The arguments of a call, and the block after them (EXP-50), which keeps its own line breaks.
fn call(node: &SyntaxNode) -> Doc {
    let mut parts = Vec::new();
    for child in node.children().skip(1) {
        if child.kind() == SyntaxKind::BlockArg {
            parts.push(" ".into());
        }
        parts.push(super::node(&child));
    }
    Doc::Concat(parts)
}

/// Puts each call on its own line if the chain is long or was written that way. Fields before the
/// first call stay with the beginning.
fn join_links(mut head: Vec<Doc>, links: Vec<Link>) -> Doc {
    let count = links
        .iter()
        .filter(|link| link.kind == LinkKind::Call)
        .count();
    let breaks = links.iter().any(|link| link.breaks_before);
    if !breaks && count < MANY_CALLS {
        head.extend(links.into_iter().flat_map(|link| link.parts));
        return Doc::Concat(head);
    }
    let separator = if breaks { Doc::HardLine } else { Doc::SoftLine };
    let mut rest = Vec::new();
    for link in links {
        rest.extend(link.trailing);
        if link.kind == LinkKind::Call || link.breaks_before {
            rest.push(separator.clone());
        }
        rest.extend(link.parts);
    }
    head.push(Doc::Concat(rest).indent());
    Doc::Concat(head).group()
}
