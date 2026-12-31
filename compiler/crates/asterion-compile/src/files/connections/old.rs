//! Whether the file that connects the two sides of an API is still what the effect says (PRG-27).

use std::fmt::{self, Display, Formatter};

use asterion_diag::{Hint, Location, Report};
use asterion_span::{Span, TextRange, TextSize};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{AstNode, SourceFile};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::files::File;
use crate::files::connections::made::{self, MADE};

/// Whether `asterion api write` made a file. Another one belongs to whoever wrote it.
pub(crate) fn is_made(syntax: &SourceFile) -> bool {
    let first = asterion_syntax::descendant_tokens(syntax.syntax()).next();
    first.is_some_and(|token| token.text().starts_with(MADE.trim_end()))
}

/// The error if `file` is not what is made from `from`, the file with the effect.
pub(crate) fn report(file: &File, from: Option<&File>) -> Option<Report> {
    let shown = name_of(&file.shown);
    let place = |file: &File| {
        let end = asterion_syntax::descendant_tokens(file.syntax().syntax()).next();
        let end = end.map_or(TextSize::from(0), |token| token.text_range().end());
        Location::Text(Span {
            file: file.id,
            range: TextRange::new(TextSize::from(0), end),
        })
    };
    let made = from.and_then(|from| Some((from, made::made(&from.module, from.syntax())?)));
    let Some((from, made)) = made else {
        let message = format!(
            "`{shown}` was made for an effect with `let api: Api`, which is not there any more"
        );
        let report = Report::new(SpecRule::PRG_27, place(file), message);
        return Some(report.hint(write_it()));
    };
    let connection = match made {
        Ok(connection) => connection,
        // The first thing to repair is in the other file.
        Err(problems) => {
            let problem = problems.first()?;
            return Some(problem.report(made::span(from.id, problem.range)));
        }
    };
    let parsed = asterion_syntax::parse(&connection.text).syntax();
    let written = file.syntax().syntax();
    if tokens(&parsed) == tokens(written) {
        return None;
    }
    let why = difference(&calls(written), &calls(&parsed));
    let message = format!(
        "`{shown}` does not fit `{}` any more: {why}",
        name_of(&from.shown)
    );
    Some(Report::new(SpecRule::PRG_27, place(file), message).hint(write_it()))
}

fn write_it() -> Hint {
    Hint {
        message: "run `asterion api write`".to_owned(),
        edits: Vec::new(),
    }
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The code and its comments without the way in which they are laid out: a comma before a closing
/// bracket belongs to that.
fn tokens(syntax: &SyntaxNode) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for token in asterion_syntax::descendant_tokens(syntax) {
        if token.kind() == SyntaxKind::Whitespace {
            continue;
        }
        let closes = matches!(
            token.kind(),
            SyntaxKind::RParen | SyntaxKind::RBracket | SyntaxKind::RBrace
        );
        if closes && found.last().is_some_and(|last| last == ",") {
            found.pop();
        }
        found.push(token.text().trim_end().to_owned());
    }
    found
}

/// A call as the file sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Call {
    operation: String,
    arguments: Vec<String>,
    /// The function that sends it, such as `send_result`.
    sent: String,
}

/// The calls that a file sends, read from `service.call("take").argument("item", item).send()`.
fn calls(syntax: &SyntaxNode) -> Vec<Call> {
    let tokens = asterion_syntax::descendant_tokens(syntax);
    let tokens = tokens.filter(|token| {
        matches!(
            token.kind(),
            SyntaxKind::LowerIdent | SyntaxKind::StringText | SyntaxKind::Dot
        )
    });
    let tokens: Vec<_> = tokens.map(|token| token.text().to_owned()).collect();
    let mut calls: Vec<Call> = Vec::new();
    for three in tokens.windows(3) {
        let [dot, function, text] = three else {
            continue;
        };
        if dot != "." {
            continue;
        }
        match function.as_str() {
            "call" => calls.push(Call {
                operation: text.clone(),
                arguments: Vec::new(),
                sent: String::new(),
            }),
            // The arguments of an answer come after all calls that were sent.
            "argument" => {
                if let Some(call) = calls.last_mut().filter(|call| call.sent.is_empty()) {
                    call.arguments.push(text.clone());
                }
            }
            "send" | "send_result" | "send_feed" => {
                if let Some(call) = calls.last_mut() {
                    call.sent.clone_from(function);
                }
            }
            _ => {}
        }
    }
    calls
}

/// What is different first.
enum Difference {
    New(String),
    Gone(String),
    /// A parameter is called `now` in the effect, and `sent` in the file.
    Renamed {
        operation: String,
        now: String,
        sent: String,
    },
    Added {
        operation: String,
        parameter: String,
    },
    Removed {
        operation: String,
        parameter: String,
    },
    /// The result is another kind of thing.
    Result(String),
    /// The calls are the same, and something else is not.
    Other,
}

fn difference(before: &[Call], now: &[Call]) -> Difference {
    for call in now {
        let operation = call.operation.clone();
        let Some(old) = before.iter().find(|old| old.operation == operation) else {
            return Difference::New(operation);
        };
        let missing = |from: &Call, other: &Call| {
            let mut arguments = other.arguments.iter();
            arguments
                .find(|name| !from.arguments.contains(name))
                .cloned()
        };
        match (missing(old, call), missing(call, old)) {
            (Some(now), Some(sent)) => {
                return Difference::Renamed {
                    operation,
                    now,
                    sent,
                };
            }
            (Some(parameter), None) => {
                return Difference::Added {
                    operation,
                    parameter,
                };
            }
            (None, Some(parameter)) => {
                return Difference::Removed {
                    operation,
                    parameter,
                };
            }
            (None, None) => {}
        }
        if old.sent != call.sent {
            return Difference::Result(operation);
        }
    }
    let gone = before.iter().find(|old| {
        let mut now = now.iter();
        !now.any(|call| call.operation == old.operation)
    });
    gone.map_or(Difference::Other, |old| {
        Difference::Gone(old.operation.clone())
    })
}

impl Display for Difference {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::New(operation) => write!(f, "`{operation}` is new, and nothing sends it"),
            Self::Gone(operation) => write!(f, "it still has `{operation}`"),
            Self::Renamed {
                operation,
                now,
                sent,
            } => write!(
                f,
                "`{operation}` has the parameter `{now}`, and the file sends `{sent}`"
            ),
            Self::Added {
                operation,
                parameter,
            } => write!(
                f,
                "`{operation}` has the parameter `{parameter}`, and the file does not send it"
            ),
            Self::Removed {
                operation,
                parameter,
            } => write!(
                f,
                "the file sends `{parameter}`, and `{operation}` has no such parameter"
            ),
            Self::Result(operation) => {
                write!(f, "`{operation}` gives another kind of result")
            }
            Self::Other => f.write_str("it is not what `asterion api write` makes of it now"),
        }
    }
}
