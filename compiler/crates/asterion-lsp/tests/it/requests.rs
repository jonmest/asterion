//! The requests about names, hints, folding, symbols, and colors.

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

const MAIN: &str = "import shapes with Shape, area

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
            (main.clone(), at(0, 26)),
            (main.clone(), at(4, 13)),
            (main.clone(), at(5, 15)),
            (shapes.clone(), at(6, 7)),
        ]
    );
    assert_eq!(
        starts(memory::answer(&answers, 2)),
        [
            (main.clone(), at(0, 26)),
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

const FOLDING: &str = "import std/list
import std/map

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
fn workspace_symbols_find_public_names_in_every_file_by_part_of_the_name() {
    let answers = ask_symbols(&[
        workspace_symbol_request(1, "a"),
        workspace_symbol_request(2, "labe"),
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
            ("area".to_owned(), json!(12), shapes),
        ]
    );
    let one = memory::answer(&answers, 2)["result"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0]["name"], "label");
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
