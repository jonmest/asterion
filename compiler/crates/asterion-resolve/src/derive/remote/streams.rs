//! Operations that give many values over time, as `Stream[T]` of `std/remote` (PRG-24). The
//! derived code reads their answer with `remote.values` and gives it with `remote.reply_stream`.

use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};

use crate::derive::remote::rules::Parameter;
use crate::lowering::Lowering;

/// The name of the type of a stream.
const STREAM: &str = "Stream";

/// Why an operation with a stream cannot be called from another program.
pub(crate) enum StreamProblem {
    /// A parameter whose type has a stream.
    Parameter(ast::PathType),
    /// A stream inside another type of the result.
    Nested(ast::PathType),
    /// An operation that gives a stream and declares `Fail`.
    Fails(ast::Row),
}

/// What the answer to a call of an operation carries, which decides the functions of
/// `std/remote` that read and write it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// One value: `remote.value` and `remote.reply`.
    Value,
    /// One value or the failure that the operation declares: `remote.outcome` and
    /// `remote.reply_failing`.
    Outcome,
    /// Values over time: `remote.values` and `remote.reply_stream` (PRG-24).
    Values,
}

/// The answer of an operation that gives `result`: values over time for a `Stream`, and
/// `otherwise` for anything else.
pub(crate) fn answer(result: Option<&ast::Type>, otherwise: Answer) -> Answer {
    if result.is_some_and(is_stream) {
        Answer::Values
    } else {
        otherwise
    }
}

/// Whether `ty` is `Stream[T]`, or `remote.Stream[T]`, itself.
pub(crate) fn is_stream(ty: &ast::Type) -> bool {
    match ty {
        ast::Type::PathType(path) => is_stream_path(path),
        ast::Type::ModeType(_) | ast::Type::TupleType(_) | ast::Type::FnType(_) => false,
    }
}

fn is_stream_path(path: &ast::PathType) -> bool {
    let named = path
        .name()
        .and_then(|name| name.name())
        .is_some_and(|name| name.text() == STREAM);
    let arguments = path.arguments().into_iter().flat_map(|list| list.types());
    named && arguments.count() == 1
}

/// The first stream in `ty` or inside it, leaving out `ty` itself when `outside` is `Skip`.
fn stream_in(ty: &ast::Type, outside: Outside) -> Option<ast::PathType> {
    let paths = ty.syntax().descendants().filter_map(ast::PathType::cast);
    let mut paths = paths.filter(|path| match outside {
        Outside::Skip => path.syntax() != ty.syntax(),
        Outside::Keep => true,
    });
    paths.find(is_stream_path)
}

#[derive(Clone, Copy)]
enum Outside {
    Skip,
    Keep,
}

/// What is wrong with the streams of an operation, if anything.
pub(crate) fn problem(
    parameters: &[Parameter],
    result: Option<&ast::Type>,
    effects: Option<&ast::Row>,
) -> Option<StreamProblem> {
    for parameter in parameters {
        if let Some(stream) = stream_in(&parameter.ty, Outside::Keep) {
            return Some(StreamProblem::Parameter(stream));
        }
    }
    let result = result?;
    if let Some(stream) = stream_in(result, Outside::Skip) {
        return Some(StreamProblem::Nested(stream));
    }
    match effects {
        Some(row) if is_stream(result) && row.effects().next().is_some() => {
            Some(StreamProblem::Fails(row.clone()))
        }
        Some(_) | None => None,
    }
}

impl Lowering<'_> {
    /// Reports why an operation with a stream cannot be derived.
    pub(crate) fn report_stream_problem(&mut self, problem: &StreamProblem) {
        let (node, message) = match problem {
            StreamProblem::Parameter(stream) => (
                stream.syntax().clone(),
                "a `Stream` cannot be sent to the service, only given back by it; send the values \
                 one call at a time",
            ),
            StreamProblem::Nested(stream) => (
                stream.syntax().clone(),
                "a `Stream` is sent only as the whole result of an operation, not inside another \
                 type; give the stream as the result, or the values as an `Array`",
            ),
            StreamProblem::Fails(row) => (
                row.syntax().clone(),
                "an operation that gives a `Stream` cannot declare `Fail`; a problem before the \
                 first value reaches the caller as a `CallProblem`, and one after it ends the \
                 stream",
            ),
        };
        let node = self.node(node);
        self.error(SpecRule::PRG_24, node, message);
    }
}
