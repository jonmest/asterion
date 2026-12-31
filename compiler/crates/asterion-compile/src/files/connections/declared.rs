//! What an effect and its `api` say, as the code of their file has it.

use asterion_span::TextRange;
use asterion_syntax::ast::{self, AstNode, SourceFile};
use asterion_syntax::{SyntaxNode, SyntaxToken};

use crate::files;
use crate::files::connections::problem::{Kind, Problem, Unsent, Why};

/// The names of the modules that the made file uses.
const USED: [&str; 3] = ["async", "http", "remote"];

/// An effect that another program can answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Declared {
    pub(crate) effect: String,
    pub(crate) operations: Vec<Operation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Operation {
    pub(crate) name: String,
    pub(crate) parameters: Vec<String>,
    pub(crate) answer: Answer,
    /// The type of its result, as it is written.
    pub(crate) result: String,
}

/// What an operation gives besides that a call can fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Value,
    /// A `Result`: what the service says is one of two things.
    Result,
    /// A `Feed`: many values over time.
    Feed,
}

/// The value of `let api: Api = remote.api(..)`, as far as it can be read without running it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Api {
    pub(crate) path: String,
    pub(crate) version: String,
    pub(crate) reads: Vec<Read>,
}

/// A name in `reads`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Read {
    pub(crate) operation: String,
    range: TextRange,
}

impl Declared {
    /// Reads the file of the module `module`. `None` if there is no `let api: Api` in it.
    pub(crate) fn read(module: &str, file: &SourceFile) -> Option<Result<Self, Vec<Problem>>> {
        let api = api_of(file)?;
        let mut reader = Reader::default();
        let declared = reader.file(module, file, &api);
        Some(match declared {
            Some(declared) if reader.problems.is_empty() => Ok(declared),
            Some(_) | None => Err(reader.problems),
        })
    }
}

/// The `let api: Api` of a file.
pub(crate) fn api_of(file: &SourceFile) -> Option<ast::Const> {
    file.items().find_map(|item| {
        let ast::Item::Const(value) = item else {
            return None;
        };
        let is_named = value.name().is_some_and(|name| name.text() == "api");
        let is_api = named(value.annotation().as_ref()).is_some_and(|name| name.text() == "Api");
        (is_named && is_api).then_some(value)
    })
}

impl Api {
    /// Reads `remote.api("/api/notes", version: "1", reads: ["list"])`.
    pub(crate) fn read(value: &ast::Const) -> Option<Self> {
        let Some(ast::Expr::CallExpr(call)) = value.value() else {
            return None;
        };
        let function = call.function()?.syntax().text().to_string();
        if function != "remote.api" {
            return None;
        }
        let (mut api, mut has_path, mut has_version) = (Self::default(), false, false);
        for argument in call.arguments()?.arguments() {
            let name = argument.name();
            match name.as_ref().map_or("path", SyntaxToken::text) {
                "path" => {
                    api.path = text(&argument.value()?)?;
                    has_path = true;
                }
                "version" => {
                    api.version = text(&argument.value()?)?;
                    has_version = true;
                }
                "reads" => api.reads = reads(&argument.value()?)?,
                _ => {}
            }
        }
        (has_path && has_version).then_some(api)
    }

    pub(crate) fn only_reads(&self, operation: &str) -> bool {
        self.reads.iter().any(|read| read.operation == operation)
    }
}

fn reads(value: &ast::Expr) -> Option<Vec<Read>> {
    let ast::Expr::ArrayExpr(names) = value else {
        return None;
    };
    let names = names.elements().map(|name| {
        Some(Read {
            operation: text(&name)?,
            range: name.syntax().text_range(),
        })
    });
    names.collect()
}

fn text(value: &ast::Expr) -> Option<String> {
    let ast::Expr::StringLit(text) = value else {
        return None;
    };
    asterion_resolve::plain_text(text)
}

/// The last name of a type such as `remote.Feed[Change]`.
fn named(ty: Option<&ast::Type>) -> Option<SyntaxToken> {
    match ty {
        Some(ast::Type::PathType(path)) => path.name()?.name(),
        Some(ast::Type::ModeType(_) | ast::Type::TupleType(_) | ast::Type::FnType(_)) | None => {
            None
        }
    }
}

/// The code of a node on one line.
fn code(node: &impl AstNode) -> String {
    files::one_line(&node.syntax().text().to_string())
}

/// Collects what is wrong.
#[derive(Default)]
struct Reader {
    problems: Vec<Problem>,
}

impl Reader {
    fn problem(&mut self, node: &impl AstNode, kind: Kind) {
        let range = node.syntax().text_range();
        self.problems.push(Problem { range, kind });
    }

    fn file(&mut self, module: &str, file: &SourceFile, value: &ast::Const) -> Option<Declared> {
        let effects = file.items().filter_map(|item| {
            let ast::Item::Effect(effect) = item else {
                return None;
            };
            effect.alias().is_none().then_some(effect)
        });
        let effects: Vec<_> = effects.collect();
        let names = effects.iter().filter_map(ast::Effect::name);
        let names: Vec<_> = names.map(|name| name.text().to_owned()).collect();
        let last = module.rsplit('/').next().unwrap_or(module);
        let effect = match (&effects[..], &names[..]) {
            ([effect], [name]) => (effect, name.clone()),
            ([], _) => {
                self.problem(value, Kind::NoEffect);
                return None;
            }
            _ => {
                self.problem(value, Kind::Effects(names));
                return None;
            }
        };
        let (effect, name) = effect;
        if ["lib", "main"].contains(&last) {
            let (file, own) = (format!("{last}.ast"), file_name(&name));
            let effect = name.clone();
            self.problem(value, Kind::Imported { effect, file, own });
        } else if USED.contains(&last) {
            self.problem(value, Kind::Name(last.to_owned()));
        }
        if let Some(generics) = effect.generics() {
            self.problem(&generics, generic(&name, &generics));
        }
        let operations = effect.members().into_iter();
        let operations = operations.flat_map(|members| members.functions());
        let operations = operations.filter_map(|operation| self.operation(&operation));
        let declared = Declared {
            effect: name,
            operations: operations.collect(),
        };
        self.api(value, &declared);
        Some(declared)
    }

    fn api(&mut self, value: &ast::Const, declared: &Declared) {
        let Some(api) = Api::read(value) else {
            self.problem(value, Kind::OtherForm);
            return;
        };
        let names = declared.operations.iter();
        let names: Vec<_> = names.map(|operation| operation.name.clone()).collect();
        for read in api.reads {
            if !names.contains(&read.operation) {
                self.problems.push(Problem {
                    range: read.range,
                    kind: Kind::UnknownRead {
                        name: read.operation,
                        effect: declared.effect.clone(),
                        operations: names.clone(),
                    },
                });
            }
        }
    }

    fn operation(&mut self, operation: &ast::Fn) -> Option<Operation> {
        let name = operation.name()?.text().to_owned();
        if let Some(generics) = operation.generics() {
            self.problem(&generics, generic(&name, &generics));
        }
        let parameters = operation.params().into_iter();
        let parameters = parameters.flat_map(|parameters| parameters.params());
        let parameters = parameters.filter_map(|parameter| self.parameter(&parameter));
        let parameters = parameters.collect();
        let result = operation.return_type();
        let given = result.as_ref().map_or_else(|| "Unit".to_owned(), code);
        self.effects(operation, &name, &given);
        let answer = match named(result.as_ref()).as_ref().map(SyntaxToken::text) {
            Some("Result") => Answer::Result,
            Some("Feed") => Answer::Feed,
            Some(_) | None => Answer::Value,
        };
        let is_inside = answer != Answer::Feed && result.as_ref().is_some_and(has_feed);
        if let Some(result) = result.filter(|_| is_inside) {
            let name = name.clone();
            let why = Why::FeedInside {
                result: code(&result),
                feed: feed_in(result.syntax()).unwrap_or_default(),
            };
            self.problem(&result, Kind::Operation { name, why });
        }
        Some(Operation {
            name,
            parameters,
            answer,
            result: given,
        })
    }

    fn parameter(&mut self, parameter: &ast::Param) -> Option<String> {
        let name = parameter.name()?.text().to_owned();
        let ty = parameter.annotation()?;
        let why = match &ty {
            ast::Type::ModeType(ty) => {
                let mode = asterion_syntax::descendant_tokens(ty.syntax()).next();
                Some(Unsent::Mode(
                    mode.map_or_else(String::new, |mode| mode.text().to_owned()),
                ))
            }
            ast::Type::FnType(_) => Some(Unsent::Function),
            _ if has_feed(&ty) => Some(Unsent::Feed),
            ast::Type::PathType(_) | ast::Type::TupleType(_) => None,
        };
        if let Some(why) = why {
            let name = name.clone();
            self.problem(parameter, Kind::Parameter { name, why });
        }
        Some(name)
    }

    /// Looks for `Fail[CallProblem]` after `does`, and for nothing else.
    fn effects(&mut self, operation: &ast::Fn, name: &str, given: &str) {
        let row = operation.effects();
        let effects = row.iter().flat_map(ast::Row::effects);
        let mut can_fail = false;
        let mut is_told = false;
        for effect in effects {
            let is_fail = effect.name().and_then(|name| name.name());
            let is_fail = is_fail.is_some_and(|name| name.text() == "Fail");
            let failure = effect.arguments().and_then(|types| types.types().next());
            if is_fail && named(failure.as_ref()).is_some_and(|name| name.text() == "CallProblem") {
                can_fail = true;
                continue;
            }
            is_told = true;
            let why = match failure.filter(|_| is_fail) {
                Some(failure) => Why::OtherFailure {
                    failure: code(&failure),
                    result: given.to_owned(),
                },
                None => Why::OtherEffect(code(&effect)),
            };
            let name = name.to_owned();
            self.problem(&effect, Kind::Operation { name, why });
        }
        if !can_fail && !is_told {
            let name = name.to_owned();
            let why = Why::CannotFail {
                result: given.to_owned(),
            };
            self.problem(operation, Kind::Operation { name, why });
        }
    }
}

/// That `name` has the type parameters `generics`.
fn generic(name: &str, generics: &ast::GenericParams) -> Kind {
    let names = generics.params().filter_map(|parameter| parameter.name());
    Kind::Generic {
        name: name.to_owned(),
        parameters: names.map(|name| name.text().to_owned()).collect(),
    }
}

/// The first `Feed` inside of a type, as it is written.
fn feed_in(ty: &SyntaxNode) -> Option<String> {
    let mut types = ty.descendants().filter_map(ast::Type::cast);
    let feed = types.find(|ty| named(Some(ty)).is_some_and(|name| name.text() == "Feed"))?;
    Some(code(&feed))
}

/// The name of an effect as that of a file: `OrderBook` as `order_book`.
fn file_name(effect: &str) -> String {
    let mut name = String::new();
    for character in effect.chars() {
        if character.is_uppercase() && !name.is_empty() {
            name.push('_');
        }
        name.extend(character.to_lowercase());
    }
    name
}

/// Whether a `Feed` is in a type.
fn has_feed(ty: &ast::Type) -> bool {
    let mut tokens = asterion_syntax::descendant_tokens(ty.syntax());
    tokens.any(|token| token.text() == "Feed")
}
