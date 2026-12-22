//! The short forms that `deriving (Remote)` writes next to an effect whose module declares the
//! function `api` (PRG-20): `at` for a caller, `receive` for a service, and `exchange` and `listen`
//! for a page. Each is one call of a function of `std/remote` with `api()` and the handler of the
//! effect filled in, so that a program says "this effect is answered over there" or "this request
//! asks for my effect" in one phrase.

use asterion_syntax::ast::{self, AstNode};

use crate::derive::remote::Writer;
use crate::derive::remote::rules::Operation;
use crate::derive::remote::streams::Answer;

/// The name of the function that says where a service answers the calls of an API, which
/// `asterion api describe` reads as well (PRG-25).
const API: &str = "api";

/// The short forms, which no operation can be called either.
const SHORT_FORMS: [&str; 4] = ["at", "receive", "exchange", "listen"];

/// Whether `name` is one of the short forms.
pub(crate) fn is_short_form(name: &str) -> bool {
    SHORT_FORMS.contains(&name)
}

/// Whether the module of an effect declares the function `fn api() -> Api`, without which
/// `deriving (Remote)` writes only the long form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApiFunction {
    Declared,
    Missing,
}

impl ApiFunction {
    /// Whether `file` declares `fn api() -> Api`. Only the text is read here: an `Api` that is not
    /// the one of `std/remote` is an error at `Remote` of the written code.
    pub(crate) fn of(file: &ast::SourceFile) -> Self {
        let declares = file.items().any(|item| match item {
            ast::Item::Fn(function) => is_api(&function),
            ast::Item::TypeDecl(_)
            | ast::Item::Trait(_)
            | ast::Item::Impl(_)
            | ast::Item::Effect(_)
            | ast::Item::Const(_)
            | ast::Item::Test(_)
            | ast::Item::Extern(_) => false,
        });
        if declares {
            Self::Declared
        } else {
            Self::Missing
        }
    }
}

/// Whether `function` is `api`, without parameters, and gives `Api` or `remote.Api`.
fn is_api(function: &ast::Fn) -> bool {
    let named = function.name().is_some_and(|name| name.text() == API);
    let no_parameters = function
        .params()
        .is_some_and(|list| list.params().next().is_none() && list.self_param().is_none());
    let gives_api = function.return_type().is_some_and(|ty| {
        let text = ty.syntax().text().to_string();
        text == "Api" || text == "remote.Api"
    });
    named && no_parameters && gives_api && function.generics().is_none()
}

/// Whether the API has an operation that gives a `Stream`, which decides how `receive` answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Streams {
    Some,
    None,
}

/// A type parameter of the written code, or another name for it where the effect has its name.
fn parameter<'name>(effect: &str, name: &'name str, other: &'name str) -> &'name str {
    if effect == name { other } else { name }
}

impl Writer {
    /// Writes `at`, `receive`, `exchange`, and `listen`. `listen` is written for an API without a
    /// stream as well, so that each of them is there whenever `api` is.
    pub(crate) fn short_forms(&mut self, operations: &[&Operation]) {
        let gives_stream = |operation: &&Operation| operation.answer == Answer::Values;
        let streams = if operations.iter().any(gives_stream) {
            Streams::Some
        } else {
            Streams::None
        };
        self.at();
        self.receive(streams);
        self.exchange();
        self.listen();
    }

    /// `Stock.at(address) { body }`: the calls of `body` go to the service at `address`.
    fn at(&mut self) {
        let effect = self.effect.clone();
        let value = parameter(&effect, "T", "Value");
        let rest = parameter(&effect, "E", "Rest");
        self.push(&format!(
            "/// Runs `body` with each operation of `{effect}` answered by the service at \
             `address`, over HTTP, waiting at most `remote.waiting_time()` for each answer, \
             written by `deriving (Remote)`.\n{}fn at[{value}, {rest}](\n  address: String,\n  \
             body: fn() -> {value} does ({effect}, {rest}),\n) -> {value} does http.Http, \
             async.Async, Fail[remote.CallProblem], {rest} {{\n  {effect}.through(\n    fn(call) \
             remote.send_within(api(), address, remote.waiting_time(), call),\n    body,\n  )\n}}\n\n",
            self.visibility
        ));
    }

    /// `Stock.receive(request, code)`: answers a request for `Stock` with the handler `code`.
    fn receive(&mut self, streams: Streams) {
        let effect = self.effect.clone();
        let rest = parameter(&effect, "E", "Rest");
        let (answer, effects) = match streams {
            Streams::Some => (
                "answer_in_parts",
                format!("http.Http, http.HttpParts, async.Async, {rest}"),
            ),
            Streams::None => ("answer", rest.to_owned()),
        };
        self.push(&format!(
            "/// Answers `request` if it is a call of `{effect}`, with the operation performed under \
             `code`, the handler of the service; `None` for another request, written by \
             `deriving (Remote)`.\n{}fn receive[{rest}](\n  request: http.Request,\n  code: \
             fn(fn() -> remote.Answer does {effect}) -> remote.Answer does (remote.Caller, \
             {rest}),\n) -> Option[http.Response] does {effects} {{\n  remote.{answer}(api(), \
             request, fn(call) code(fn() {effect}.serve(call)))\n}}\n\n",
            self.visibility
        ));
    }

    /// `Notes.exchange(body, message)`: `remote.exchange` for this API, for a page.
    fn exchange(&mut self) {
        let effect = self.effect.clone();
        let value = parameter(&effect, "T", "Value");
        let failure = parameter(&effect, "X", "Failure");
        let message = parameter(&effect, "Msg", "Message");
        self.push(&format!(
            "/// The request for the one call that `body` makes, and the function that makes a \
             message of its response, as `remote.exchange` gives them, written by `deriving \
             (Remote)`.\n{}fn exchange[{value}, {failure}, {message}](\n  body: kept fn() -> \
             {value} does ({effect}, Fail[{failure}]),\n  message: kept fn(Result[{value}, \
             remote.Problem[{failure}]]) -> {message},\n) -> (http.Request, \
             fn(Result[http.Response, http.HttpError]) -> {message}) {{\n  \
             remote.exchange(api(), {effect}.through, body, message)\n}}\n\n",
            self.visibility
        ));
    }

    /// `Notes.listen(body, message)`: `remote.listen` for this API, for a page.
    fn listen(&mut self) {
        let effect = self.effect.clone();
        let value = parameter(&effect, "T", "Value");
        let message = parameter(&effect, "Msg", "Message");
        self.push(&format!(
            "/// The request for the stream that `body` asks for, and the function that makes a \
             message of each thing that a page hears on it, as `remote.listen` gives them, \
             written by `deriving (Remote)`.\n{}fn listen[{value}, {message}](\n  body: kept fn() \
             -> remote.Stream[{value}] does {effect},\n  message: kept \
             fn(remote.Heard[{value}]) -> {message},\n) -> (http.Request, fn(remote.Event) -> \
             {message}) {{\n  remote.listen(api(), {effect}.through, body, message)\n}}\n\n",
            self.visibility
        ));
    }
}
