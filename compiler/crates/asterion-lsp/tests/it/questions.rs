//! What the editor asks about a place or a document.

use serde_json::{Value, json};

use crate::memory::{self, Memory};

const SHAPES: &str = "/// A shape on a plane.
pub type Shape =
  | Square { side: f64 }
  | Circle(f64)

/// The area of a shape.
pub fn area(shape: Shape) -> f64 {
  match shape {
    Square { side } => side * side
    Circle(radius) => 3.14 * radius * radius
  }
}
";

const MAIN: &str = "import shapes (Shape, area)

fn main() -> Unit {
  let shapes: Array[Shape] = [Circle(2.0), Square { side: 1.0 }]
  let total = shapes.map(area)
  assert(total.len() == 2)
}
";

fn package() -> Memory {
    Memory::new(&[("src/main.ast", MAIN), ("src/shapes.ast", SHAPES)])
}

/// The answers to requests about `main.ast`, which is open.
fn ask(requests: &[Value]) -> Vec<Value> {
    let mut messages = vec![memory::initialize(&[]), memory::open("src/main.ast", MAIN)];
    messages.extend_from_slice(requests);
    memory::session(&mut package(), &messages).0
}

// [PKG-24], [TYP-15]
#[test]
fn hover_shows_the_type_and_the_declaration() {
    let answers = ask(&[
        memory::at(1, "textDocument/hover", "src/main.ast", 4, 7),
        memory::at(2, "textDocument/hover", "src/main.ast", 4, 26),
        memory::at(3, "textDocument/hover", "src/main.ast", 0, 26),
    ]);
    let hover = |id| memory::answer(&answers, id)["result"]["contents"]["value"].clone();
    assert_eq!(hover(1), "```asterion\ntotal: Array[f64]\n```");
    assert_eq!(
        hover(2),
        "```asterion\nfn(Shape) -> f64\n```\n\n---\n\n```asterion\npub fn area(shape: Shape) -> f64\n```\n\n---\n\nThe area of a shape."
    );
    assert_eq!(
        memory::answer(&answers, 2)["result"]["range"],
        json!({ "start": { "line": 4, "character": 25 }, "end": { "line": 4, "character": 29 } })
    );
    assert_eq!(
        hover(3),
        "```asterion\npub fn area(shape: Shape) -> f64\n```\n\n---\n\nThe area of a shape."
    );
}

// [PKG-24]
#[test]
fn definition_leads_to_the_declaration_in_another_file() {
    let answers = ask(&[
        memory::at(1, "textDocument/definition", "src/main.ast", 4, 26),
        memory::at(2, "textDocument/definition", "src/main.ast", 3, 30),
        memory::at(3, "textDocument/definition", "src/main.ast", 5, 16),
        memory::at(4, "textDocument/definition", "src/main.ast", 4, 15),
    ]);
    let place = |id| {
        let result = &memory::answer(&answers, id)["result"];
        (result["uri"].clone(), result["range"]["start"].clone())
    };
    let shapes = json!(memory::uri("src/shapes.ast"));
    assert_eq!(
        place(1),
        (shapes.clone(), json!({ "line": 6, "character": 7 }))
    );
    assert_eq!(place(2), (shapes, json!({ "line": 3, "character": 4 })));
    // `len` is in the standard library, in the file that the host wrote for it.
    let library = json!(format!("file://{}/core/array.ast", memory::LIBRARY_FOLDER));
    assert_eq!(place(3), (library, json!({ "line": 57, "character": 7 })));
    // A variable.
    assert_eq!(
        place(4),
        (
            json!(memory::uri("src/main.ast")),
            json!({ "line": 3, "character": 6 })
        )
    );
}

// [PKG-24]
#[test]
fn symbols_are_the_outline_of_the_file() {
    let shapes = json!({ "textDocument": { "uri": memory::uri("src/shapes.ast") } });
    let messages = [
        memory::initialize(&[]),
        memory::open("src/shapes.ast", SHAPES),
        memory::request(1, "textDocument/documentSymbol", &shapes),
    ];
    let (answers, _) = memory::session(&mut package(), &messages);
    let symbols = memory::answer(&answers, 1)["result"]
        .as_array()
        .unwrap()
        .clone();
    let names: Vec<_> = symbols
        .iter()
        .map(|symbol| (symbol["name"].clone(), symbol["kind"].clone()))
        .collect();
    assert_eq!(
        names,
        [(json!("Shape"), json!(23)), (json!("area"), json!(12))]
    );
    let variants = symbols[0]["children"].as_array().unwrap();
    assert_eq!(variants[1]["name"], "Circle");
    assert_eq!(
        symbols[1]["selectionRange"]["start"],
        json!({ "line": 6, "character": 7 })
    );
}

// [PKG-24], [ARC-24]
#[test]
fn formatting_replaces_the_whole_text_or_refuses() {
    let document = |path| json!({ "textDocument": { "uri": memory::uri(path) }, "options": { "tabSize": 2, "insertSpaces": true } });
    let messages = [
        memory::initialize(&[]),
        memory::open("src/a.ast", "fn   f() -> i32 {\n1}\n"),
        memory::open("src/b.ast", "fn f( -> i32 { 1 }\n"),
        memory::open("src/c.ast", "fn f() -> i32 { 1 }\n"),
        memory::request(1, "textDocument/formatting", &document("src/a.ast")),
        memory::request(2, "textDocument/formatting", &document("src/b.ast")),
        memory::request(3, "textDocument/formatting", &document("src/c.ast")),
    ];
    let (answers, _) = memory::session(&mut Memory::new(&[]), &messages);
    let edits = &memory::answer(&answers, 1)["result"];
    assert_eq!(edits[0]["newText"], "fn f() -> i32 {\n  1\n}\n");
    assert_eq!(
        edits[0]["range"]["end"],
        json!({ "line": 2, "character": 0 })
    );
    assert_eq!(memory::answer(&answers, 2)["result"], Value::Null);
    assert_eq!(memory::answer(&answers, 3)["result"], json!([]));
}

const REMOTE: &str =
    "import std/encoding (Codec); pub type Note = { title: String } deriving (Eq, Debug, Codec)

pub effect Notes {
  fn add(note: Note) -> i32
} deriving (Remote)

fn sent() -> i32 does Notes {
  Notes.through(fn(call) Notes.serve(call), fn() Notes.add(Note { title: \"a\" })).unwrap_or(0)
}
";

// [PKG-24], [PRG-20]
#[test]
fn what_deriving_remote_writes_is_found_at_remote() {
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", REMOTE),
        memory::at(1, "textDocument/hover", "src/main.ast", 4, 14),
        memory::at(2, "textDocument/hover", "src/main.ast", 7, 14),
        memory::at(3, "textDocument/definition", "src/main.ast", 7, 14),
        memory::request(
            4,
            "textDocument/documentSymbol",
            &json!({ "textDocument": { "uri": memory::uri("src/main.ast") } }),
        ),
    ];
    let mut package = Memory::new(&[("src/main.ast", REMOTE)]);
    let (answers, _) = memory::session(&mut package, &messages);
    // `Remote` itself shows nothing, and is no declaration of its own.
    assert_eq!(memory::answer(&answers, 1)["result"], Value::Null);
    let hover = memory::answer(&answers, 2)["result"]["contents"]["value"].clone();
    let hover = hover.as_str().unwrap();
    assert!(hover.contains("pub fn through[T, E]("), "{hover}");
    let definition = &memory::answer(&answers, 3)["result"]["range"]["start"];
    assert_eq!(definition, &json!({ "line": 4, "character": 12 }));
    let symbols = memory::answer(&answers, 4)["result"]
        .as_array()
        .unwrap()
        .clone();
    let names: Vec<_> = symbols
        .iter()
        .map(|symbol| symbol["name"].clone())
        .collect();
    assert_eq!(names, [json!("Note"), json!("Notes"), json!("sent")]);
}

const OPTIONS: &str = "import std/core/list

fn first(items: list.List[i32]) -> Option[i32] {
  list.first(items)
}
";

// [PKG-24]
#[test]
fn definition_leads_into_the_files_of_the_standard_library() {
    let library = |name: &str| json!(format!("file://{}/{name}", memory::LIBRARY_FOLDER));
    let in_library = format!("{}/core/list.ast", memory::LIBRARY_FOLDER);
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", OPTIONS),
        memory::at(1, "textDocument/definition", "src/main.ast", 2, 38),
        memory::at(2, "textDocument/definition", "src/main.ast", 0, 12),
        memory::at(3, "textDocument/definition", "src/main.ast", 3, 8),
        memory::at(4, "textDocument/hover", "src/main.ast", 3, 8),
        // Whatever the editor has for a file of the library, its problems are not shown.
        memory::notification(
            "textDocument/didOpen",
            &json!({ "textDocument": { "uri": format!("file://{in_library}"), "languageId": "asterion", "version": 1, "text": "fn broken(" } }),
        ),
        memory::request(
            5,
            "textDocument/hover",
            &json!({ "textDocument": { "uri": format!("file://{in_library}") }, "position": { "line": 0, "character": 3 } }),
        ),
    ];
    let mut package = Memory::new(&[("src/main.ast", OPTIONS)]);
    let (answers, _) = memory::session(&mut package, &messages);
    let place = |id| {
        let result = &memory::answer(&answers, id)["result"];
        (result["uri"].clone(), result["range"]["start"].clone())
    };
    // `Option` is declared in a part of the prelude.
    assert_eq!(
        place(1),
        (
            library("core/option.ast"),
            json!({ "line": 13, "character": 14 })
        )
    );
    // A module leads to the start of its file.
    assert_eq!(
        place(2),
        (
            library("core/list.ast"),
            json!({ "line": 0, "character": 0 })
        )
    );
    let (uri, _) = place(3);
    assert_eq!(uri, library("core/list.ast"));
    let hover = memory::answer(&answers, 4)["result"]["contents"]["value"].clone();
    assert!(
        hover.as_str().unwrap().contains("pub fn first[T]"),
        "{hover}"
    );
    let hover = memory::answer(&answers, 5)["result"].to_string();
    assert!(hover.contains("fn broken("), "{hover}");
    let published = memory::published(&answers);
    assert!(
        published.iter().all(|(uri, _)| !uri.contains("/stdlib/")),
        "{published:?}"
    );
}
