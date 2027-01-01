//! The pairs of functions in `tests/abstractions/`, and the program that runs them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The subjects that take thousands of instructions for an element. They get a quarter of the elements.
pub(super) const LONG: [&str; 4] = ["formats", "streams", "tasks", "texts"];

/// What else the program does, which changes the code of all functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Nothing: a panic ends it.
    Plain,
    /// It answers requests, if it is told to. A panic ends only the request, so each call can be stopped by one.
    Server,
}

impl Kind {
    pub(super) const ALL: [Self; 2] = [Self::Plain, Self::Server];

    /// The word before a reason in `costs.txt`.
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Plain => "",
            Self::Server => "server ",
        }
    }
}

/// A pair of functions.
#[derive(Debug)]
pub(super) struct Pair {
    pub(super) subject: String,
    name: String,
    /// The function that makes what both get.
    input: String,
}

impl Pair {
    pub(super) fn title(&self) -> String {
        format!("{}/{}", self.subject, self.name)
    }
}

pub(super) fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/abstractions")
}

/// All pairs, by their subjects.
pub(super) fn pairs() -> Vec<Pair> {
    let files = fs::read_dir(folder()).unwrap();
    let mut files: Vec<PathBuf> = files.map(|entry| entry.unwrap().path()).collect();
    files.retain(|file| file.extension().is_some_and(|end| end == "ast"));
    files.sort();
    let pairs = files.iter().flat_map(|file| {
        let subject = file.file_stem().unwrap().to_str().unwrap();
        pairs_of(subject, &fs::read_to_string(file).unwrap())
    });
    pairs.collect()
}

/// The part of a line between two others.
pub(super) fn between<'line>(line: &'line str, before: &str, after: &str) -> Option<&'line str> {
    line.strip_prefix(before)?
        .split_once(after)
        .map(|(part, _)| part)
}

/// The pairs of a subject. Each `clean` has its `by_hand`, and both get what one function makes.
fn pairs_of(subject: &str, text: &str) -> Vec<Pair> {
    let mut inputs = BTreeMap::new();
    let mut taken = BTreeMap::new();
    for line in text.lines() {
        if let Some((name, result)) =
            between(line, "pub fn ", " {").and_then(|line| line.split_once("(count: usize) -> "))
        {
            inputs.insert(result, name);
        } else if let Some(line) = between(line, "pub fn ", ") -> ")
            && let Some((name, parameter)) = line.split_once('(')
        {
            let (_, ty) = parameter.split_once(": ").unwrap();
            taken.insert(name, ty);
        }
    }
    let clean = taken
        .iter()
        .filter_map(|(name, ty)| Some((name.strip_suffix("_clean")?, *ty)));
    let pairs: Vec<Pair> = clean
        .map(|(name, ty)| {
            let by_hand = format!("{name}_by_hand");
            assert_eq!(
                taken.get(by_hand.as_str()),
                Some(&ty),
                "{subject}: {by_hand}"
            );
            Pair {
                subject: subject.to_owned(),
                name: name.to_owned(),
                input: (*inputs[ty]).to_owned(),
            }
        })
        .collect();
    assert_eq!(
        pairs.len() * 2,
        taken.len(),
        "{subject} has a function without a pair"
    );
    pairs
}

/// The function of the program that runs a pair. A mark says where a count begins and ends.
fn function_of(pair: &Pair) -> String {
    let Pair {
        subject,
        name,
        input,
    } = pair;
    let is_long = LONG.contains(&subject.as_str());
    let elements = if is_long { "count / 4" } else { "count" };
    let show = "if shown == \"show\" { print_line(result.debug()) }";
    format!(
        "
fn {subject}_{name}(form: String, count: usize, shown: String) -> Unit does Console {{
  let input = {subject}.{input}({elements})
  if form == \"input\" {{ return }}
  mark(\"counted\")
  if form == \"clean\" {{
    let result = {subject}.{name}_clean(input)
    mark(\"-\")
    {show}
  }} else {{
    let result = {subject}.{name}_by_hand(input)
    mark(\"-\")
    {show}
  }}
  // Nobody lets go of the input while it is counted.
  if count == 0 {{ print_line({subject}.{name}_clean(input).debug()) }}
}}
"
    )
}

/// What a program with a server has besides the pairs. Nobody starts it while something is counted.
const IMPORTS: &str = "import std/async (Async)
import std/net/http (HttpServer, Route)
import std/observe/log
";
const SERVES: &str = "
fn serve() -> Unit does Console, HttpServer, Async {
  with log.ignored
  let served = http.serve(\"127.0.0.1:0\", http.routed([Route.get(\"/\", fn(_) http.text(\"hello\"))]))
  if let Err(problem) = served { print_line(\"${problem}\") }
}
";

/// The program that runs the form of the pair that it is told, and shows the result if it is told `show`.
pub(super) fn program_of(pairs: &[Pair], kind: Kind) -> String {
    let subjects: BTreeSet<&str> = pairs.iter().map(|pair| pair.subject.as_str()).collect();
    let imports = subjects
        .iter()
        .map(|subject| ["import ", subject, "\n"].concat());
    let imports: String = imports.collect();
    let functions: String = pairs.iter().map(function_of).collect();
    let arms = pairs.iter().map(|pair| {
        let Pair { subject, name, .. } = pair;
        format!("    \"{subject}/{name}\" => {subject}_{name}(form, count, shown)\n")
    });
    let arms: Vec<String> = arms.collect();
    let arms = arms.concat();
    let (more_imports, serves, asks) = match kind {
        Kind::Plain => ("", "", ""),
        Kind::Server => (
            IMPORTS,
            SERVES,
            "  if pair == \"serve\" { return serve() }\n",
        ),
    };
    format!(
        "import std/system/console
import std/system/env (Env)
{more_imports}{imports}
fn mark(text: String) -> Unit does Console {{ console.print_error(\"mark: ${{text}}\") }}
{serves}{functions}
fn main() {{
  let [pair, form, count, shown] = Env.arguments() else {{ return }}
{asks}  let count = usize.parse(count).expect(\"a number\")
  match pair {{
{arms}    _ => panic(\"there is no such pair\")
  }}
}}
"
    )
}
