//! The short forms that `deriving (Remote)` writes next to an effect whose module declares the
//! function `api` (PRG-20): `at` for a caller, `route` for a service, `answered` for a test, and `exchange` and
//! `listen` for a page. Each is one call of a function of `std/net/remote` with `api()` and the handler of the
//! effect filled in, so that a program says "this effect is answered over there" or "this
//! server answers my effect" in one phrase.

use asterion_syntax::ast::{self, AstNode};

use crate::derive::remote::Writer;

/// The name of the function that says where a service answers the calls of an API, which
/// `asterion api describe` reads as well (PRG-25).
const API: &str = "api";

/// The short forms, which no operation can be called either.
const SHORT_FORMS: [&str; 5] = ["at", "route", "answered", "exchange", "listen"];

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
    /// the one of `std/net/remote` is an error at `Remote` of the written code.
    pub(crate) fn of(file: &ast::SourceFile) -> Self {
        let declares = file.items().any(|item| match item {
            ast::Item::Fn(function) => is_api(&function),
            ast::Item::TypeDecl(_)
            | ast::Item::BuiltInType(_)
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

/// A type parameter of the written code, or another name for it where the effect has its name.
fn parameter<'name>(effect: &str, name: &'name str, other: &'name str) -> &'name str {
    if effect == name { other } else { name }
}

impl Writer {
    /// Writes `at`, `route`, `answered`, `exchange`, and `listen`. `listen` is written for an API
    /// without a stream as well, so that each of them is there whenever `api` is.
    pub(crate) fn short_forms(&mut self) {
        self.at();
        self.route();
        self.answered();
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
             `address`, over HTTP, waiting at most `calling.waiting_time()` for each answer, \
             written by `deriving (Remote)`.\n{}fn at[{value}, {rest}](\n  address: String,\n  \
             body: fn() -> {value} does ({effect}, {rest}),\n) -> {value} does http.Http, \
             async.Async, Fail[remote.CallProblem], {rest} {{\n  {effect}.through(\n    fn(call) \
             calling.send_within(api(), address, calling.waiting_time(), call)?,\n    body,\n  )?\n}}\n\n",
            self.visibility
        ));
    }

    /// The parameter for the handler `code` of a service.
    fn code(&self, rest: &str) -> String {
        format!(
            "fn(fn() -> calling.Answer does {}) -> calling.Answer does (remote.Caller, {rest})",
            self.effect
        )
    }

    /// `Stock.route(code)`: the route of a server that answers the calls with the handler `code`.
    fn route(&mut self) {
        let effect = self.effect.clone();
        let rest = parameter(&effect, "E", "Rest");
        let failures = ["X", "Y", "Z"].map(|name| parameter(&effect, name, "Failure"));
        let bounds = failures.map(|name| format!("{name}: Display + async.CanRetry"));
        let fails = failures.map(|name| format!("Fail[{name}]"));
        // The code may use what the route has in any case, so that a list of routes whose type is
        // written takes it as well.
        let code = self.code(&format!(
            "http.Http, http.HttpStream, async.Async, Fail[http.Refusal], {}, {rest}",
            fails.join(", ")
        ));
        self.push(&format!(
            "/// The route of a server that answers the calls of `{effect}` with `code`, the handler of \
             the service, as `remote.route` does, written by `deriving (Remote)`.\n{}fn \
             route[{}, {rest}](\n  code: kept {code},\n  origins: Array[String] = [],\n  most_bytes: \
             usize = 1048576,\n) -> http.Route[(http.Http, http.HttpStream, async.Async, {rest})] \
             {{\n  remote.route(\n    api(),\n    fn(call) code(fn() {effect}.serve(call))?,\n    \
             origins: origins,\n    most_bytes: most_bytes,\n  )\n}}\n\n",
            self.visibility,
            bounds.join(", ")
        ));
    }

    /// `Stock.answered(code) { body }`: the calls of `body` go over HTTP to `code` in the same
    /// process, for a test.
    fn answered(&mut self) {
        let effect = self.effect.clone();
        let value = parameter(&effect, "T", "Value");
        let rest = parameter(&effect, "E", "Rest");
        let code = self.code(rest);
        self.push(&format!(
            "/// Runs `body` with the calls of `{effect}` in it answered by `code`, the handler of the \
             service, in this process, as `remote.answered` does, for a test of both sides, written \
             by `deriving (Remote)`.\n{}fn answered[{value}, {rest}](\n  code: {code},\n  body: \
             fn() -> {value} does (http.Http, {rest}),\n) -> {value} does async.Async, {rest} {{\n  \
             remote.answered(api(), fn(call) code(fn() {effect}.serve(call)), body)\n}}\n\n",
            self.visibility
        ));
    }

    /// `Notes.exchange(ask, message)`: `calling.exchange` for this API, for a page.
    fn exchange(&mut self) {
        let effect = self.effect.clone();
        let value = parameter(&effect, "T", "Value");
        let failure = parameter(&effect, "X", "Failure");
        let message = parameter(&effect, "Msg", "Message");
        self.push(&format!(
            "/// The request for the one call that `ask` makes, and the function that makes a \
             message of its response, as `calling.exchange` gives them, written by `deriving \
             (Remote)`.\n{}fn exchange[{value}, {failure}, {message}](\n  ask: kept fn() -> \
             {value} does ({effect}, Fail[{failure}]),\n  message: kept fn(Result[{value}, \
             remote.Problem[{failure}]]) -> {message},\n) -> (http.Request, \
             fn(Result[http.Response, http.HttpError]) -> {message}) {{\n  \
             calling.exchange(api(), {effect}.through, ask, message)\n}}\n\n",
            self.visibility
        ));
    }

    /// `Notes.listen(ask, message)`: `calling.listen` for this API, for a page.
    fn listen(&mut self) {
        let effect = self.effect.clone();
        let value = parameter(&effect, "T", "Value");
        let message = parameter(&effect, "Msg", "Message");
        self.push(&format!(
            "/// The request for the stream that `ask` asks for, and the function that makes a \
             message of each thing that a page hears on it, as `calling.listen` gives them, \
             written by `deriving (Remote)`.\n{}fn listen[{value}, {message}](\n  ask: kept fn() \
             -> remote.Feed[{value}] does {effect},\n  message: kept \
             fn(calling.Heard[{value}]) -> {message},\n) -> (http.Request, fn(calling.Event) -> \
             {message}) {{\n  calling.listen(api(), {effect}.through, ask, message)\n}}\n\n",
            self.visibility
        ));
    }
}
