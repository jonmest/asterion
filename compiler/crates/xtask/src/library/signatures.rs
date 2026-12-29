//! What the signature of a public function shows.

use asterion_spec::library;
use asterion_syntax::ast::{AstNode, Fn, Param, ParamList, Type};

use crate::library::Finding;
use crate::library::modules::Module;

/// The words of the library for how long something takes, and those of functions that are about a
/// length of time themselves.
const LENGTHS: [&str; 17] = [
    "within",
    "wait",
    "retry_for",
    "lives",
    "idle",
    "longest",
    "first",
    "each",
    "time",
    "again",
    "duration",
    "other",
    "to",
    "leeway",
    "keeps",
    "quiet",
    "ends_within",
];

/// The functions that made a record with settings before parameters had default values.
const MAKERS: [&str; 2] = ["options", "connect_with"];

pub(super) fn findings(module: &Module) -> Vec<Finding> {
    let mut found = Vec::new();
    for name in module.types() {
        if name.ends_with("Options") || name.ends_with("Config") {
            found.push(format!("{}.{name}: {SETTING}", module.path));
        }
    }
    for function in module.functions() {
        let Some(name) = function.name() else {
            continue;
        };
        let place = format!("{}.{name}", module.path);
        let about = Signature::of(function);
        let what = of_name(name.text(), &about).into_iter();
        let what = what.map(str::to_owned).chain(of_parameters(module, &about));
        found.extend(what.map(|what| format!("{place}: {what}")));
    }
    found
}

const SETTING: &str = "a setting is a parameter with a default value";

/// A signature as text.
struct Signature {
    /// Each parameter with its type.
    parameters: Vec<(String, String)>,
    result: String,
    effects: String,
}

impl Signature {
    fn of(function: &Fn) -> Self {
        let parameters = function.params();
        let parameters = parameters.iter().flat_map(ParamList::params);
        let text = |ty: Option<Type>| ty.map_or(String::new(), |ty| ty.syntax().text().to_string());
        let parameters = parameters.filter_map(|parameter: Param| {
            Some((
                parameter.name()?.text().to_owned(),
                text(parameter.annotation()),
            ))
        });
        let effects = function.effects();
        Self {
            parameters: parameters.collect(),
            result: text(function.return_type()),
            effects: effects.map_or(String::new(), |row| row.syntax().text().to_string()),
        }
    }
}

/// What the name of a function promises, and its signature does not do.
fn of_name(name: &str, about: &Signature) -> Vec<&'static str> {
    let gives_option = about.result.starts_with("Option[");
    let gives_stream = about.result.starts_with("Stream[");
    let can_fail = about.effects.contains("Fail[");
    let runs_block = about
        .parameters
        .iter()
        .any(|(name, ty)| matches!(name.as_str(), "body" | "each" | "visit") && ty.contains("fn("));
    let checks = [
        (MAKERS.contains(&name), SETTING),
        (
            name.starts_with("try_") && !gives_option,
            "a `try_` gives an `Option`",
        ),
        (
            name.starts_with("parse") && !can_fail && !gives_stream,
            "a `parse` says why it fails",
        ),
        (
            gives_stream && can_fail,
            "the first element of a `Stream` tells what went wrong",
        ),
        (
            gives_stream && !leaves_room(&about.result),
            "a `Stream` leaves room for more effects, with `E` at the end of its row",
        ),
        (
            name.starts_with("with_") && runs_block,
            "what runs a block has no `with_` in its name",
        ),
    ];
    let broken = checks.into_iter().filter(|(is_broken, _)| *is_broken);
    broken.map(|(_, what)| what).collect()
}

/// Whether the effects of a `Stream` end with a type parameter for more of them, so that it fits beside one of
/// another kind.
fn leaves_room(stream: &str) -> bool {
    let inside = stream.trim_end_matches([']', ')', ',', ' ', '\n']);
    let (_, last) = inside.rsplit_once([',', '(']).unwrap_or(("", "E"));
    last.trim() == "E"
}

/// Whether a module has the functions of a type that every module knows, and is not imported.
fn is_of_type(path: &str) -> bool {
    library::FUNCTIONS_OF
        .iter()
        .any(|known| known.module == path)
}

fn of_parameters(module: &Module, about: &Signature) -> Vec<String> {
    let mut found = Vec::new();
    for (name, ty) in &about.parameters {
        let ty = ty.trim_start_matches("Option[");
        let is_length = ty.trim_end_matches(']') == "Duration";
        if is_length && !LENGTHS.contains(&name.as_str()) {
            found.push(format!("`{name}` is a new word for a length of time"));
        }
        // A type of the module has its name.
        let ty = ty.split('[').next().unwrap_or_default();
        let is_own = module.types().any(|own| ty == own) || is_of_type(module.name());
        if name == module.last_word() && !is_own && module.is_for_all() {
            found.push("a parameter hides the module".to_owned());
        }
    }
    found
}
