//! Operators, method calls, and pipelines, which can continue over several lines.
//!
//! Chains are collected in loops, because they can be much longer than code is deep.

use std::mem;
use std::rc::Rc;

use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use super::arguments;
use crate::comments::{self, Between};
use crate::doc::{Doc, Hug, Whole};
use crate::lists::SHORT;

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

/// From how many calls on, a chain may be split, and is if it is not short.
const MANY_CALLS: usize = 3;

/// Formats `node` if it is a chain.
pub(super) fn chain(node: &SyntaxNode) -> Option<Doc> {
    let kind = node.kind();
    let formatted = if is_pipeline(node) {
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

/// Whether this is `x |> f`, which may have a `?` after it.
pub(super) fn is_pipeline(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::PipeExpr
        || node.kind() == SyntaxKind::QuestionExpr
            && node
                .first_child()
                .is_some_and(|first| first.kind() == SyntaxKind::PipeExpr)
}

/// Formats `a + b - c`. If there is only one operator, and a list or a record that takes several lines
/// after it, that begins on the line of the operator. Returns `None` if there are comments inside.
fn operators(node: &SyntaxNode) -> Option<Doc> {
    let level = LEVELS
        .iter()
        .find(|level| operator(node, level).is_some())?;
    let mut rest = Vec::new();
    let mut current = node.clone();
    let mut last = None;
    while let Some(operator) = operator(&current, level) {
        if comments::direct_comments(&current).next().is_some() {
            return None;
        }
        let right = current.last_child()?;
        let is_list = arguments::joins_brackets(&right);
        let right = Doc::Shared(Rc::new(super::node(&right)));
        last = (rest.is_empty() && is_list).then(|| (operator.text().to_owned(), right.clone()));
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
    let start = Doc::Shared(Rc::new(super::node(&current)));
    let lines = Doc::from([start.clone(), Doc::Concat(rest).indent()]).group();
    Some(match last {
        Some((sign, right)) if !start.forces_break() => Doc::Hug(Box::new(Hug {
            before: [start, Doc::text(format!(" {sign} "))].into(),
            last: right.clone(),
            otherwise: lines,
            whole: Some(Whole {
                content: [Doc::text(format!("{sign} ")), right].into(),
                levels: 1,
            }),
        })),
        _ => lines,
    })
}

/// The operator of `node` if it is one of `level`.
fn operator(node: &SyntaxNode, level: &[SyntaxKind]) -> Option<SyntaxToken> {
    if node.kind() != SyntaxKind::BinaryExpr {
        return None;
    }
    let mut tokens = asterion_syntax::child_tokens(node);
    tokens.find(|token| level.contains(&token.kind()))
}

/// Formats `x |> f |> g(_, a)?`. On several lines, each `|>` stands under the start of `x`, but a
/// single step may start on the line of `x` and end on another one. Returns `None` if there are comments in unusual places.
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
            stages.push((trailing, Doc::Shared(Rc::new(Doc::Concat(stage)))));
            questions = 0;
        } else {
            break;
        }
        current = current.first_child()?;
    }
    stages.reverse();
    let start = Doc::Shared(Rc::new(super::node(&current)));
    let line = if breaks { Doc::HardLine } else { Doc::Line };
    let only = match stages.as_slice() {
        [(_, stage)] if !breaks && !start.forces_break() => Some(stage.clone()),
        _ => None,
    };
    let stages = stages
        .into_iter()
        .flat_map(|(trailing, stage)| [Doc::Concat(trailing), line.clone(), stage])
        .collect();
    let lines = Doc::from([start.clone(), Doc::Concat(stages)]).group();
    // `orders() |> route.around(_, fn(request, next) {` can be the start of several lines.
    Some(match only {
        Some(last) => Doc::Hug(Box::new(Hug {
            before: [start, " ".into()].into(),
            last,
            otherwise: lines,
            whole: None,
        })),
        None => lines,
    })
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
    start: Start,
}

/// Where a link was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    SameLine,
    OwnLine,
    /// On a line of its own, with comments before it.
    AfterComments,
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
    // A `?` belongs to the call before it, whose brackets can break.
    let mut questions = String::new();
    let mut kind = LinkKind::Field;
    let mut current = node.clone();
    while is_postfix(current.kind()) {
        if current.kind() == SyntaxKind::QuestionExpr {
            if comments::direct_comments(&current).next().is_some() {
                return None;
            }
            questions.push('?');
            current = current.first_child()?;
            continue;
        }
        let question = Some(mem::take(&mut questions)).filter(|text| !text.is_empty());
        let question = question.map(Doc::text);
        if current.kind() == SyntaxKind::FieldExpr {
            suffixes.extend(question);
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
            let suffix = suffix(&current)?;
            suffixes.push(match question {
                Some(question) => [suffix, question].into(),
                None => suffix,
            });
        }
        current = current.first_child()?;
    }
    links.reverse();
    let mut head = vec![super::node(&current)];
    if !questions.is_empty() {
        head.push(Doc::text(questions));
    }
    head.extend(suffixes.into_iter().rev());
    // `List.of(1)` and `json.encode(a)` stay together.
    let is_function =
        |link: &Link| link.kind == LinkKind::Call && link.start != Start::AfterComments;
    let has_function = has_functions(&current) && links.first().is_some_and(is_function);
    if has_function {
        head.extend(links.remove(0).parts);
    }
    let calls_in_head = usize::from(has_function || kind == LinkKind::Call);
    Some(join_links(head, links, calls_in_head))
}

/// Whether this is a type or an imported module, whose functions are called with its name.
fn has_functions(value: &SyntaxNode) -> bool {
    let Some(name) = value.first_token() else {
        return false;
    };
    if name.kind() == SyntaxKind::UpperIdent {
        return true;
    }
    let root = value.ancestors().last();
    let mut imports = root
        .iter()
        .flat_map(SyntaxNode::children)
        .take_while(|child| child.kind() == SyntaxKind::Import);
    value.kind() == SyntaxKind::NameExpr
        && imports.any(|import| {
            let words = asterion_syntax::child_tokens(&import);
            let last = words
                .filter(|word| word.kind() == SyntaxKind::LowerIdent)
                .last();
            last.is_some_and(|last| last.text() == name.text())
        })
}

/// Reads `.name`, which is followed by `suffixes`.
fn link(field: &SyntaxNode, kind: LinkKind, suffixes: Vec<Doc>) -> Option<Link> {
    let dot = token(field, SyntaxKind::Dot)?;
    let Between { trailing, leading } = comments::comments_before(field, &dot)?;
    let start = if !trailing.is_empty() || !leading.is_empty() {
        Start::AfterComments
    } else if kind == LinkKind::Call && comments::breaks_before(&dot) {
        Start::OwnLine
    } else {
        Start::SameLine
    };
    let mut parts = leading;
    parts.push(Doc::text(format!(".{}", field.last_token()?.text())));
    parts.extend(suffixes);
    Some(Link {
        trailing,
        parts,
        kind,
        start,
    })
}

/// `(a, b)`, `(a) { b }`, `{ b }`, or `[i]`.
fn suffix(node: &SyntaxNode) -> Option<Doc> {
    let kind = node.kind();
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

/// Puts each call on its own line if the chain was written that way, or if it has many calls and is
/// not short. Fields before the first call stay with the beginning.
fn join_links(mut head: Vec<Doc>, links: Vec<Link>, calls_in_head: usize) -> Doc {
    let is_call = |link: &&Link| link.kind == LinkKind::Call;
    let count = links.iter().filter(is_call).count();
    let breaks = links.iter().any(|link| link.start != Start::SameLine);
    if !breaks && count < MANY_CALLS {
        return if count > 0 && count + calls_in_head > 1 {
            few_calls(head, links)
        } else {
            head.extend(links.into_iter().flat_map(|link| link.parts));
            Doc::Concat(head)
        };
    }
    let line = if breaks { Doc::HardLine } else { Doc::SoftLine };
    on_lines(head, links, &line).group_within(SHORT)
}

/// Formats a chain of two or three calls. If it does not fit on the line, only the brackets of the last call
/// break, and if that is not enough, each call gets a line.
fn few_calls(head: Vec<Doc>, mut links: Vec<Link>) -> Doc {
    let share = |doc: Doc| Doc::Shared(Rc::new(doc));
    let head = vec![share(Doc::Concat(head))];
    for link in &mut links {
        let parts = mem::take(&mut link.parts);
        link.parts = parts.into_iter().map(share).collect();
    }
    let mut before = head.clone();
    before.extend(links.iter().flat_map(|link| link.parts.iter().cloned()));
    let last = before.pop().unwrap_or_else(Doc::nothing);
    if before.iter().any(Doc::forces_break) {
        before.push(last);
        return Doc::Concat(before);
    }
    Doc::Hug(Box::new(Hug {
        before: Doc::Concat(before),
        last,
        otherwise: on_lines(head, links, &Doc::SoftLine).group(),
        whole: None,
    }))
}

/// Puts `line` before each call.
fn on_lines(mut head: Vec<Doc>, links: Vec<Link>, line: &Doc) -> Doc {
    let mut rest = Vec::new();
    for link in links {
        rest.extend(link.trailing);
        if link.kind == LinkKind::Call || link.start != Start::SameLine {
            rest.push(line.clone());
        }
        rest.extend(link.parts);
    }
    head.push(Doc::Hanging(Box::new(Doc::Concat(rest))));
    Doc::Concat(head)
}
