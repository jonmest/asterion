//! The requests about names, hints, folding, symbols, and colors.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::memory::{self, Memory};

const SHAPES: &str = "/// A shape.
pub type Shape =
  | Square { side: f64 }
  | Circle(f64)

/// The area.
pub fn area(shape: Shape) -> f64 {
  match shape {
    Square { side } => side * side
    Circle(radius) => 3.14 * radius * radius
  }
}
";

const MAIN: &str = "import shapes (Shape, area)

fn main() -> Unit {
  let shape = Circle(2.0)
  let size = area(shape)
  let scaled = area(shape)
  let _ = (size, scaled)
}
";

fn package() -> Memory {
    Memory::new(&[("src/main.ast", MAIN), ("src/shapes.ast", SHAPES)])
}

/// The answers to requests about open documents of [`package`].
fn ask(requests: &[Value]) -> Vec<Value> {
    let mut messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", MAIN),
        memory::open("src/shapes.ast", SHAPES),
    ];
    messages.extend_from_slice(requests);
    memory::session(&mut package(), &messages).0
}

/// Whether a request for references includes the declaration.
#[derive(Clone, Copy)]
enum Declarations {
    Included,
    Excluded,
}

/// A request for references at a place.
fn references(id: i64, path: &str, line: u32, character: u32, declarations: Declarations) -> Value {
    let included = matches!(declarations, Declarations::Included);
    let params = json!({
        "textDocument": { "uri": memory::uri(path) },
        "position": { "line": line, "character": character },
        "context": { "includeDeclaration": included },
    });
    memory::request(id, "textDocument/references", &params)
}

/// The positions of the locations in an answer.
fn starts(answer: &Value) -> Vec<(String, Value)> {
    let locations = answer["result"].as_array().unwrap();
    let places = locations.iter().map(|location| {
        let uri = location["uri"].as_str().unwrap().to_owned();
        (uri, location["range"]["start"].clone())
    });
    places.collect()
}

// [PKG-24]
#[test]
fn references_find_every_use_across_files() {
    let answers = ask(&[
        references(1, "src/shapes.ast", 6, 7, Declarations::Included),
        references(2, "src/shapes.ast", 6, 7, Declarations::Excluded),
    ]);
    let main = memory::uri("src/main.ast");
    let shapes = memory::uri("src/shapes.ast");
    let at = |line, character| json!({ "line": line, "character": character });
    assert_eq!(
        starts(memory::answer(&answers, 1)),
        [
            (main.clone(), at(0, 22)),
            (main.clone(), at(4, 13)),
            (main.clone(), at(5, 15)),
            (shapes.clone(), at(6, 7)),
        ]
    );
    assert_eq!(
        starts(memory::answer(&answers, 2)),
        [
            (main.clone(), at(0, 22)),
            (main.clone(), at(4, 13)),
            (main, at(5, 15)),
        ]
    );
}

// [PKG-24]
#[test]
fn references_count_units_of_utf_16_on_a_line_with_other_characters() {
    let text = "fn main() -> Unit {\n  let a = \"é𝄞\"; let b = a\n  let c = a\n}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        references(1, "src/main.ast", 1, 25, Declarations::Included),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let at = |line, character| json!({ "line": line, "character": character });
    assert_eq!(
        starts(memory::answer(&answers, 1)),
        [
            (memory::uri("src/main.ast"), at(1, 6)),
            (memory::uri("src/main.ast"), at(1, 25)),
            (memory::uri("src/main.ast"), at(2, 10)),
        ]
    );
}

// [PKG-24]
#[test]
fn requests_on_a_file_that_does_not_parse_do_not_crash() {
    let broken = "fn broken( -> i32 {\n  let x = \n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/broken.ast", broken),
        references(1, "src/broken.ast", 0, 3, Declarations::Included),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/broken.ast", broken)]), &messages);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    assert!(answer["result"].is_array(), "{answer}");
}

// [PKG-24]
#[test]
fn document_highlight_marks_the_uses_in_one_file() {
    let answers = ask(&[memory::at(
        1,
        "textDocument/documentHighlight",
        "src/shapes.ast",
        7,
        12,
    )]);
    let ranges = memory::answer(&answers, 1)["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["range"]["start"].clone(),
                item["range"]["end"].clone(),
                item["kind"].clone(),
            )
        })
        .collect::<Vec<_>>();
    let at = |start: (u32, u32), end: (u32, u32)| {
        (
            json!({ "line": start.0, "character": start.1 }),
            json!({ "line": end.0, "character": end.1 }),
            json!(1),
        )
    };
    // `shape` is the parameter, used in the match on the next line.
    assert_eq!(ranges, [at((6, 12), (6, 17)), at((7, 8), (7, 13))]);
}

// [PKG-24]
#[test]
fn document_highlight_counts_units_of_utf_16_on_a_line_with_other_characters() {
    let text = "fn main() -> Unit {\n  let a = \"é𝄞\"; let b = a\n}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        memory::at(1, "textDocument/documentHighlight", "src/main.ast", 1, 25),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let result = memory::answer(&answers, 1)["result"]
        .as_array()
        .unwrap()
        .clone();
    let starts: Vec<_> = result
        .iter()
        .map(|item| item["range"]["start"].clone())
        .collect();
    assert_eq!(
        starts,
        [
            json!({ "line": 1, "character": 6 }),
            json!({ "line": 1, "character": 25 }),
        ]
    );
}

// [PKG-24]
#[test]
fn document_highlight_on_a_file_that_does_not_parse_does_not_crash() {
    let broken = "fn broken( -> i32 {\n  let x = \n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/broken.ast", broken),
        memory::at(1, "textDocument/documentHighlight", "src/broken.ast", 0, 3),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/broken.ast", broken)]), &messages);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    assert!(answer["result"].is_array(), "{answer}");
}

const INFERRED: &str = "pub effect Log {
  fn write(text: String) -> Unit
}

fn twice(x: i32) -> i32 {
  x * 2
}

fn note() -> i32 {
  let total = twice(1)
  let written: i32 = 2
  let text = \"é𝄞\"
  Log.write(text)
  total + written
}
";

/// A request for the inlay hints of a whole file.
fn inlay_request(id: i64, path: &str, lines: u32) -> Value {
    let params = json!({
        "textDocument": { "uri": memory::uri(path) },
        "range": {
            "start": { "line": 0, "character": 0 },
            "end": { "line": lines, "character": 0 },
        },
    });
    memory::request(id, "textDocument/inlayHint", &params)
}

// [PKG-24]
#[test]
fn inlay_hints_show_inferred_types_and_effects() {
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", INFERRED),
        inlay_request(1, "src/main.ast", 20),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", INFERRED)]), &messages);
    let hints = memory::answer(&answers, 1)["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hint| {
            (
                hint["position"].clone(),
                hint["label"].clone(),
                hint["kind"].clone(),
            )
        })
        .collect::<Vec<_>>();
    let position = |line, character| json!({ "line": line, "character": character });
    assert_eq!(
        hints,
        [
            (position(8, 16), json!("does Log"), json!(1)),
            (position(9, 11), json!(": i32"), json!(1)),
            (position(11, 10), json!(": String"), json!(1)),
        ]
    );
}

/// The lines of a program that have a hint which begins with `handles`, with that hint after them.
fn handled(text: &str) -> Vec<String> {
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        inlay_request(1, "src/main.ast", 100),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let hints = memory::answer(&answers, 1)["result"].as_array().unwrap();
    let lines: Vec<_> = text.lines().collect();
    let handled = hints.iter().filter_map(|hint| {
        let label = hint["label"].as_str().unwrap();
        let place = |name: &str| usize::try_from(hint["position"][name].as_u64().unwrap()).unwrap();
        let line = lines[place("line")];
        label.starts_with("handles").then(|| {
            assert_eq!(place("character"), line.len(), "{line}: {label}");
            assert_eq!(hint["paddingLeft"], true);
            format!("{} | {label}", line.trim())
        })
    });
    handled.collect()
}

// [PKG-24], [EXP-51]
#[test]
fn an_inlay_hint_shows_what_a_with_handles() {
    let library = "\
import std/async
import std/database/postgres
import std/net/kafka
import std/observe/log
import std/system/random
import std/web/oauth/pretend

fn main() {
  with log.to_standard_error
  with kafka.client(\"a:1\")?
  with postgres.database(
    \"b\",
    connections: 3,
  )?
  with log.fields([])
  with scope = async.scope
  let _ = scope
}

test \"a\" {
  with async.simulated
  with random.seeded(1)
  with pretend.oauth([])
  ()
}
";
    assert_eq!(
        handled(library),
        [
            "with log.to_standard_error | handles Log",
            "with kafka.client(\"a:1\")? | handles Kafka",
            ")? | handles Database",
            "with async.simulated | handles Async, Clock",
            "with random.seeded(1) | handles Random",
            "with pretend.oauth([]) | handles Http, OAuth",
        ]
    );
}

// [PKG-24], [EXP-51]
#[test]
fn what_a_with_handles_comes_from_the_types() {
    let own = "\
effect Ask { fn ask() -> i32 }
effect Keep[T] { fn keep(value: T) -> Unit }

fn asking[T, E](body: fn() -> T does (Ask, E)) -> T does E {
  handle body() { Ask.ask() => resume(1) }
}

fn keeping[T, V, E](first: V, body: fn(V) -> T does (Keep[V], E)) -> T does E {
  handle body(first) { Keep.keep(_) => resume(()) }
}

/// It needs the effect that it gives to its block.
fn asking_twice[T, E](body: fn() -> T does (Ask, E)) -> T does Ask, E {
  let _ = Ask.ask()
  with asking
  body()
}

fn caught[X: Display, Y: Display, E](
  body: fn() -> Unit does (Fail[X], Fail[Y], E),
) -> Unit does E {
  let _ = attempt { let _ = attempt { body()? }; () }
}

type Handler = { run: fn(fn() -> Unit does (Ask, Console)) -> Unit does Console }

fn f(handler: Handler) -> Unit does Console, Ask {
  with asking_twice
  with asking
  with value = keeping(\"a\")
  with caught
  if value == \"b\" { Fail.raise(1) }
  let quiet = fn(body: fn() -> Unit does Console) -> Unit does Console { body() }
  with quiet
  let run = handler.run
  with run
  print_line(\"${Ask.ask()}\")
}
";
    assert_eq!(
        handled(own),
        [
            "with asking | handles Ask",
            "with asking | handles Ask",
            "with value = keeping(\"a\") | handles Keep[String]",
            "with caught | handles Fail[i32]",
            "with run | handles Ask",
        ]
    );
}

// [PKG-24], [EXP-10], [EXP-11]
#[test]
fn a_gap_has_a_type_and_no_hint() {
    let text = "fn add(a: i32, b: i32) -> i32 { a + b }\n\nfn main() -> Unit {\n  \
                let next = add(_, 1 + 1)\n  let three = 1 |> next |> add(_, 1 + 0)\n  \
                let _ = three\n}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        inlay_request(1, "src/main.ast", 7),
        memory::at(2, "textDocument/hover", "src/main.ast", 3, 17),
        memory::at(3, "textDocument/definition", "src/main.ast", 4, 20),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let hints = memory::answer(&answers, 1)["result"].as_array().unwrap();
    let labels: Vec<_> = hints.iter().map(|hint| hint["label"].clone()).collect();
    assert_eq!(labels, [": fn(i32) -> i32", ": i32"]);
    let hover = &memory::answer(&answers, 2)["result"]["contents"]["value"];
    assert_eq!(hover, "```asterion\n_: i32\n```");
    let definition = &memory::answer(&answers, 3)["result"];
    assert!(
        definition.to_string().contains("\"line\":3"),
        "{definition}"
    );
}

// [PKG-24], [PRG-78]
#[test]
fn an_inlay_hint_shows_the_effects_that_main_leaves_out() {
    let text = "fn main() { print_line(\"hi\") }\n\nfn quiet() -> Unit {}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        inlay_request(1, "src/main.ast", 3),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let hints = &memory::answer(&answers, 1)["result"];
    assert_eq!(hints.as_array().unwrap().len(), 1, "{hints}");
    assert_eq!(hints[0]["label"], "does Console");
    assert_eq!(hints[0]["position"], json!({ "line": 0, "character": 9 }));
}

// [PKG-24]
#[test]
fn inlay_hints_count_units_of_utf_16_on_a_line_with_other_characters() {
    let text = "fn main() -> Unit {\n  let a: String = \"é𝄞\"; let b = 1\n}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        inlay_request(1, "src/main.ast", 3),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let hints = memory::answer(&answers, 1)["result"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0]["position"], json!({ "line": 1, "character": 30 }));
    assert_eq!(hints[0]["label"], ": i32");
}

// [PKG-24]
#[test]
fn inlay_hints_on_a_file_that_does_not_parse_do_not_crash() {
    let broken = "fn broken( -> i32 {\n  let x = \n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/broken.ast", broken),
        inlay_request(1, "src/broken.ast", 2),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/broken.ast", broken)]), &messages);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    assert!(answer["result"].is_array(), "{answer}");
}

const FOLDING: &str = "import std/core/list
import std/core/queue

/// A type that has
/// two lines of documentation.
pub type Shape =
  | Square { side: f64 }
  | Circle(f64)

// First line of a comment.
// Second line of a comment.
pub effect Log {
  fn write(text: String) -> Unit
}

pub fn area(shape: Shape) -> f64 does Log {
  let square = match shape {
    Square { side } => side * side
    Circle(radius) => 3.14 * radius * radius
  }
  match square {
    _ => square
  }
}
";

/// A request about a whole document.
fn document_request(id: i64, method: &str, path: &str) -> Value {
    let params = json!({ "textDocument": { "uri": memory::uri(path) } });
    memory::request(id, method, &params)
}

// [PKG-24]
#[test]
fn folding_ranges_cover_blocks_matches_declarations_comments_and_imports() {
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", FOLDING),
        document_request(1, "textDocument/foldingRange", "src/main.ast"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", FOLDING)]), &messages);
    let ranges = memory::answer(&answers, 1)["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|range| {
            (
                range["startLine"].as_u64().unwrap(),
                range["endLine"].as_u64().unwrap(),
                range["kind"].as_str().map(str::to_owned),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        ranges,
        [
            (0, 1, Some("imports".to_owned())),
            (3, 4, Some("comment".to_owned())),
            (5, 7, None),
            (9, 10, Some("comment".to_owned())),
            (11, 13, None),
            (15, 23, None),
            (16, 19, None),
            (20, 22, None),
        ]
    );
}

// [PKG-24]
#[test]
fn folding_ranges_work_on_a_line_with_non_ascii_characters() {
    let text = "fn main() -> Unit {\n  // é𝄞 first line\n  // é𝄞 second line\n}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        document_request(1, "textDocument/foldingRange", "src/main.ast"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let ranges = memory::answer(&answers, 1)["result"]
        .as_array()
        .unwrap()
        .clone();
    let starts: Vec<_> = ranges
        .iter()
        .map(|range| (range["startLine"].clone(), range["endLine"].clone()))
        .collect();
    assert_eq!(starts, [(json!(0), json!(3)), (json!(1), json!(2)),]);
}

// [PKG-24]
#[test]
fn folding_ranges_on_a_file_that_does_not_parse_do_not_crash() {
    let broken = "fn broken( -> i32 {\n  let x = \n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/broken.ast", broken),
        document_request(1, "textDocument/foldingRange", "src/broken.ast"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/broken.ast", broken)]), &messages);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    assert!(answer["result"].is_array(), "{answer}");
}

const SYMBOLS_MAIN: &str = "pub fn label() -> String { \"é𝄞\" }\n\nfn hidden() -> i32 { 1 }\n";

const SYMBOLS_SHAPES: &str = "/// A shape.
pub type Shape =
  | Square { side: f64 }

pub fn area(shape: Shape) -> f64 { 0.0 }

pub(pkg) fn local() -> i32 { 1 }
";

/// A request for workspace symbols that contain `query`.
fn workspace_symbol_request(id: i64, query: &str) -> Value {
    memory::request(id, "workspace/symbol", &json!({ "query": query }))
}

/// The answers to workspace symbol requests about a package with two open files.
fn ask_symbols(requests: &[Value]) -> Vec<Value> {
    let mut messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", SYMBOLS_MAIN),
        memory::open("src/shapes.ast", SYMBOLS_SHAPES),
    ];
    messages.extend_from_slice(requests);
    let mut package = Memory::new(&[
        ("src/main.ast", SYMBOLS_MAIN),
        ("src/shapes.ast", SYMBOLS_SHAPES),
    ]);
    memory::session(&mut package, &messages).0
}

// [PKG-24]
#[test]
fn workspace_symbols_find_names_in_every_file_by_part_of_the_name() {
    let answers = ask_symbols(&[
        workspace_symbol_request(1, "a"),
        workspace_symbol_request(2, "labe"),
        workspace_symbol_request(3, "hid"),
    ]);
    let symbols = memory::answer(&answers, 1)["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|symbol| {
            (
                symbol["name"].as_str().unwrap().to_owned(),
                symbol["kind"].clone(),
                symbol["location"]["uri"].as_str().unwrap().to_owned(),
            )
        })
        .collect::<Vec<_>>();
    let main = memory::uri("src/main.ast");
    let shapes = memory::uri("src/shapes.ast");
    assert_eq!(
        symbols,
        [
            ("label".to_owned(), json!(12), main),
            ("Shape".to_owned(), json!(23), shapes.clone()),
            ("area".to_owned(), json!(12), shapes.clone()),
            // It comes after those that more code can use.
            ("local".to_owned(), json!(12), shapes),
        ]
    );
    let one = memory::answer(&answers, 2)["result"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0]["name"], "label");
    let private = &memory::answer(&answers, 3)["result"][0];
    assert_eq!(private["name"], "hidden");
    assert_eq!(private["containerName"], "main");
}

// [PKG-24]
#[test]
fn workspace_symbols_count_units_of_utf_16_on_a_line_with_other_characters() {
    let answers = ask_symbols(&[workspace_symbol_request(1, "label")]);
    let range = &memory::answer(&answers, 1)["result"][0]["location"]["range"];
    assert_eq!(range["start"], json!({ "line": 0, "character": 0 }));
    let line = "pub fn label() -> String { \"é𝄞\" }";
    let end = line.encode_utf16().count();
    assert_eq!(range["end"], json!({ "line": 0, "character": end }));
}

// [PKG-24]
#[test]
fn workspace_symbols_on_a_file_that_does_not_parse_do_not_crash() {
    let broken = "pub fn broken( -> i32 {\n  let x = \n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/broken.ast", broken),
        workspace_symbol_request(1, "broken"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/broken.ast", broken)]), &messages);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    assert!(answer["result"].is_array(), "{answer}");
}

const SEMANTIC: &str = "/// A shape with é𝄞.
pub type Shape =
  | Square { side: f64 }
  | Circle(f64)

pub effect Log {
  fn write(text: String) -> Unit
}

pub type Box = { width: f64 }

pub fn area(shape: Shape) -> f64 does Log {
  let box = Box { width: 2.5 }
  let text = \"hello\"
  Log.write(text)
  let total = match shape {
    Square { side: width } => width * width
    Circle(radius) => 3.14 * radius * radius
  }
  box.width + total + 1
}
";

const SEMANTIC_TYPES: [&str; 12] = [
    "keyword",
    "type",
    "effect",
    "function",
    "parameter",
    "variable",
    "variant",
    "field",
    "string",
    "number",
    "comment",
    "operator",
];

/// The semantic tokens of an answer, each with its line, start, length, and kind.
fn semantic_tokens(answer: &Value) -> Vec<(u32, u32, u32, String)> {
    let data = answer["result"]["data"].as_array().unwrap();
    let mut line = 0_u32;
    let mut character = 0_u32;
    let mut found = Vec::new();
    for chunk in data.chunks(5) {
        let number = |at: usize| u32::try_from(chunk[at].as_u64().unwrap()).unwrap();
        let delta_line = number(0);
        let delta_character = number(1);
        if delta_line > 0 {
            line += delta_line;
            character = delta_character;
        } else {
            character += delta_character;
        }
        let kind = usize::try_from(number(3)).unwrap();
        found.push((line, character, number(2), SEMANTIC_TYPES[kind].to_owned()));
    }
    found
}

/// A request for the semantic tokens of a whole file.
fn semantic_request(id: i64, path: &str) -> Value {
    document_request(id, "textDocument/semanticTokens/full", path)
}

// [PKG-24]
#[test]
fn semantic_tokens_name_every_kind_of_word() {
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", SEMANTIC),
        semantic_request(1, "src/main.ast"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", SEMANTIC)]), &messages);
    let tokens = semantic_tokens(memory::answer(&answers, 1));
    let kinds: BTreeSet<_> = tokens.iter().map(|(_, _, _, kind)| kind.as_str()).collect();
    for expected in SEMANTIC_TYPES {
        assert!(kinds.contains(expected), "missing {expected}: {tokens:?}");
    }
    let at = |line: u32, character: u32| {
        tokens
            .iter()
            .find(|(found_line, found_character, _, _)| {
                *found_line == line && *found_character == character
            })
            .map(|(_, _, _, kind)| kind.as_str())
    };
    assert_eq!(at(1, 0), Some("keyword"));
    assert_eq!(at(1, 9), Some("type"));
    assert_eq!(at(2, 4), Some("variant"));
    assert_eq!(at(2, 13), Some("field"));
    assert_eq!(at(5, 11), Some("effect"));
    assert_eq!(at(11, 7), Some("function"));
    assert_eq!(at(11, 12), Some("parameter"));
    assert_eq!(at(12, 6), Some("variable"));
    assert_eq!(at(17, 11), Some("variable"));
}

// [PKG-24], [TYP-67], [TYP-101]
#[test]
fn semantic_tokens_know_what_stands_after_deriving() {
    let text = "import std/encoding (Codec)\ntrait Kept = Eq + Debug\ntype A = { b: i32 }\n  \
                deriving (Kept, Codec(names: \"camelCase\"))\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        semantic_request(1, "src/main.ast"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let tokens = semantic_tokens(memory::answer(&answers, 1));
    let at = |line: u32, character: u32| {
        let mut tokens = tokens.iter();
        let found = tokens.find(|(on, from, _, _)| (*on, *from) == (line, character));
        found.map(|(_, _, _, kind)| kind.as_str())
    };
    assert_eq!(at(1, 6), Some("type"));
    assert_eq!(at(1, 13), Some("type"));
    assert_eq!(at(3, 12), Some("type"));
    assert_eq!(at(3, 18), Some("type"));
    assert_eq!(at(3, 24), Some("parameter"));
}

// [PKG-24], [GRM-06]
#[test]
fn a_word_is_a_keyword_only_where_it_has_its_meaning() {
    let text = "type A = { type: i32 }\nfn f(local: local A) -> i32 { local.type }\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        semantic_request(1, "src/main.ast"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let tokens = semantic_tokens(memory::answer(&answers, 1));
    let kind = |line: u32, character: u32| {
        let mut tokens = tokens.iter();
        let found = tokens.find(|token| (token.0, token.1) == (line, character));
        found.map(|(_, _, _, kind)| kind.as_str())
    };
    assert_eq!(kind(0, 0), Some("keyword"));
    assert_eq!(kind(0, 11), Some("field"));
    assert_eq!(kind(1, 5), Some("parameter"));
    assert_eq!(kind(1, 12), Some("keyword"));
    assert_eq!(kind(1, 30), Some("parameter"));
}

// [PKG-24]
#[test]
fn semantic_tokens_count_units_of_utf_16_on_a_line_with_other_characters() {
    let text = "// é𝄞\nfn main() -> Unit {\n  let text = \"é𝄞\"; let other = text\n}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        semantic_request(1, "src/main.ast"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let tokens = semantic_tokens(memory::answer(&answers, 1));
    let line = text.lines().nth(2).unwrap();
    let other = line.find("other").unwrap();
    let other_column = u32::try_from(line.get(..other).unwrap().encode_utf16().count()).unwrap();
    assert!(
        tokens
            .iter()
            .any(|(found_line, found_character, length, kind)| {
                *found_line == 0 && *found_character == 0 && *length == 6 && kind == "comment"
            }),
        "{tokens:?}"
    );
    assert!(
        tokens.iter().any(|(found_line, found_character, _, kind)| {
            *found_line == 2 && *found_character == other_column && kind == "variable"
        }),
        "{tokens:?}"
    );
}

// [PKG-24]
#[test]
fn semantic_tokens_on_a_file_that_does_not_parse_do_not_crash() {
    let broken = "fn broken( -> i32 {\n  let x = \n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/broken.ast", broken),
        semantic_request(1, "src/broken.ast"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/broken.ast", broken)]), &messages);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    assert!(answer["result"]["data"].is_array(), "{answer}");
}

// [PKG-24]
#[test]
fn semantic_tokens_mark_closure_parameters_as_parameters() {
    let text = "fn main() -> Unit {\n  let f = fn(number: i32) -> i32 { number }\n}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        semantic_request(1, "src/main.ast"),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[("src/main.ast", text)]), &messages);
    let tokens = semantic_tokens(memory::answer(&answers, 1));
    let parameters = tokens
        .iter()
        .filter(|(_, _, _, kind)| kind == "parameter")
        .count();
    assert_eq!(parameters, 2, "{tokens:?}");
}
