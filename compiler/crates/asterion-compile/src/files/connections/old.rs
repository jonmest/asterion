//! Whether the file that connects the two sides of an API is still what the effect says (PRG-27).

use std::fmt::{self, Display, Formatter};

use asterion_diag::{Hint, Location, Report};
use asterion_span::{Span, TextRange, TextSize};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{AstNode, SourceFile};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::files::File;
use crate::files::connections::declared::Declared;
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
        let source = format!("{}.ast", shown.strip_suffix("_remote.ast").unwrap_or(shown));
        let why = if from.is_none() {
            "does not exist any more"
        } else {
            "no longer has an effect with `let api: Api`"
        };
        let message = format!("`{shown}` is no longer needed, because `{source}` {why}");
        let report = Report::new(SpecRule::PRG_27, place(file), message);
        let message = "run `asterion api write`, which removes the file".to_owned();
        return Some(report.hint(Hint {
            message,
            edits: Vec::new(),
        }));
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
    let source = name_of(&from.shown);
    let message = match difference(&calls(written), &calls(&parsed)) {
        Some(difference) => {
            let why = Told {
                difference,
                source,
                declared: Declared::read(&from.module, from.syntax())?.ok()?,
            };
            format!("`{shown}` is out of date: {why}")
        }
        None => format!(
            "`{shown}` is out of date or was changed by hand: it is not what `asterion api write` \
             writes for `{source}`"
        ),
    };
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
    /// The result is another kind of thing. The file expects what `sent` says.
    Result {
        operation: String,
        sent: String,
    },
}

/// A difference in words.
struct Told<'file> {
    difference: Difference,
    /// The name of the file with the effect.
    source: &'file str,
    declared: Declared,
}

/// What is different first. `None` if the calls are the same, and something else is not.
fn difference(before: &[Call], now: &[Call]) -> Option<Difference> {
    for call in now {
        let operation = call.operation.clone();
        let Some(old) = before.iter().find(|old| old.operation == operation) else {
            return Some(Difference::New(operation));
        };
        let missing = |from: &Call, other: &Call| {
            let mut arguments = other.arguments.iter();
            arguments
                .find(|name| !from.arguments.contains(name))
                .cloned()
        };
        match (missing(old, call), missing(call, old)) {
            (Some(now), Some(sent)) => {
                return Some(Difference::Renamed {
                    operation,
                    now,
                    sent,
                });
            }
            (Some(parameter), None) => {
                return Some(Difference::Added {
                    operation,
                    parameter,
                });
            }
            (None, Some(parameter)) => {
                return Some(Difference::Removed {
                    operation,
                    parameter,
                });
            }
            (None, None) => {}
        }
        if old.sent != call.sent {
            let sent = old.sent.clone();
            return Some(Difference::Result { operation, sent });
        }
    }
    let gone = before.iter().find(|old| {
        let mut now = now.iter();
        !now.any(|call| call.operation == old.operation)
    });
    gone.map(|old| Difference::Gone(old.operation.clone()))
}

impl Display for Told<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let source = self.source;
        match &self.difference {
            Difference::New(operation) => write!(f, "it has no `{operation}` yet"),
            Difference::Gone(operation) => write!(
                f,
                "it still has `{operation}`, which `{source}` no longer has"
            ),
            Difference::Renamed {
                operation,
                now,
                sent,
            } => write!(
                f,
                "`{operation}` now has the parameter `{now}`, but the file still sends `{sent}`"
            ),
            Difference::Added {
                operation,
                parameter,
            } => write!(
                f,
                "`{operation}` now has the parameter `{parameter}`, but the file does not send it yet"
            ),
            Difference::Removed {
                operation,
                parameter,
            } => write!(
                f,
                "`{operation}` no longer has the parameter `{parameter}`, but the file still sends it"
            ),
            Difference::Result { operation, sent } => {
                let mut operations = self.declared.operations.iter();
                let now = operations.find(|other| other.name == *operation);
                let now = now.map_or("another type", |now| &now.result);
                let before = match sent.as_str() {
                    "send_result" => "a `Result`",
                    "send_feed" => "a `Feed`",
                    _ => "a value that is no `Result` or `Feed`",
                };
                write!(
                    f,
                    "`{operation}` now returns `{now}`, but the file still expects {before}"
                )
            }
        }
    }
}
