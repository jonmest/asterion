//! Fields by their names, as `.title`, in the editor (EXP-67).

use serde_json::{Value, json};

use super::values::labels;
use crate::memory::{self, Memory};

const ORDERS: &str = "import std/core/record (FieldOf)

pub type Pool = {
  /// How many at once.
  size: u32,
  name: String,
}

pub type Order = { title: String, pool: Pool }

pub type Draft[T] = { value: T }

pub fn field[T, V](draft: Draft[T], field: FieldOf[T, V]) -> V { field.get(draft.value) }

pub fn larger(pool: Pool) -> Pool { { ..pool, size: pool.size + 1 } }
";

const BEFORE: &str = "import orders (Draft, Order, Pool)

fn main() -> Unit does Console {
  let pool = Pool { size: 1, name: \"a\" }
  let draft = Draft { value: Order { title: \"Tea\", pool } }
";

/// The line after [`BEFORE`].
const LINE: u32 = 5;

/// `main.ast` with `line` in `main`.
fn main_with(line: &str) -> String {
    format!("{BEFORE}{line}\n}}\n")
}

/// The answers to `requests` about `main.ast` with `line` in it.
fn ask(line: &str, requests: &[Value]) -> Vec<Value> {
    let main = main_with(line);
    let mut messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", &main),
        memory::open("src/orders.ast", ORDERS),
    ];
    messages.extend_from_slice(requests);
    let mut package = Memory::new(&[("src/main.ast", &main), ("src/orders.ast", ORDERS)]);
    memory::session(&mut package, &messages).0
}

/// A question about the place of `|` in `line`, which the text does not have.
fn ask_at(line: &str, method: &str) -> Value {
    let at = u32::try_from(line.find('|').unwrap()).unwrap();
    let request = memory::at(1, method, "src/main.ast", LINE, at);
    memory::answer(&ask(&line.replace('|', ""), &[request]), 1).clone()
}

fn completed(line: &str) -> Vec<String> {
    labels(&ask_at(line, "textDocument/completion"))
}

// [EXP-67], [PKG-24]
#[test]
fn a_dot_where_a_field_is_needed_offers_the_fields_of_the_record() {
    assert_eq!(completed("  let _ = draft.field(.|)"), ["title", "pool"]);
    assert_eq!(completed("  let _ = draft.field(.ti|)"), ["title", "pool"]);
    assert_eq!(completed("  let _ = draft.field(.|"), ["title", "pool"]);
    // A path offers only fields, and not what can be called on a pool.
    assert_eq!(
        completed("  let _ = draft.field(.pool.|)"),
        ["size", "name"]
    );
    assert_eq!(
        completed("  let _ = draft.field(.pool.si|)"),
        ["size", "name"]
    );
}

// [EXP-67], [PKG-24]
#[test]
fn a_dot_after_nothing_offers_nothing_where_no_record_is_known() {
    let names = completed("  let _ = .|");
    assert!(names.is_empty(), "{names:?}");
}

// [EXP-67], [PKG-24]
#[test]
fn a_field_by_its_name_shows_its_type_and_leads_to_its_declaration() {
    let line = "  let _ = draft.field(.pool.si|ze)";
    let hover = ask_at(line, "textDocument/hover");
    let hover = hover["result"]["contents"]["value"].as_str().unwrap();
    assert!(hover.starts_with("```asterion\nu32\n```"), "{hover}");
    assert!(hover.contains("size: u32"), "{hover}");
    assert!(hover.contains("How many at once."), "{hover}");
    let found = ask_at(line, "textDocument/definition");
    assert_eq!(found["result"]["uri"], json!(memory::uri("src/orders.ast")));
    assert_eq!(
        found["result"]["range"]["start"],
        json!({ "line": 4, "character": 2 })
    );
}

/// The places in an answer, as the name of a file, a line, and a character.
fn places(edits: &serde_json::Map<String, Value>) -> Vec<(String, u64, u64)> {
    let mut found = Vec::new();
    for (uri, edits) in edits {
        for edit in edits.as_array().unwrap() {
            let start = &edit["range"]["start"];
            let file = uri.rsplit('/').next().unwrap().to_owned();
            let (line, character) = (&start["line"], &start["character"]);
            found.push((file, line.as_u64().unwrap(), character.as_u64().unwrap()));
        }
    }
    found.sort();
    found
}

// [EXP-67], [PKG-24]
#[test]
fn renaming_a_field_changes_its_name_after_a_dot() {
    let line = "  let _ = draft.field(.pool.size)";
    let rename = |file: &str, line: u32, character: u32| {
        let params = json!({
            "textDocument": { "uri": memory::uri(file) },
            "position": { "line": line, "character": character },
            "newName": "most",
        });
        memory::request(1, "textDocument/rename", &params)
    };
    let expected = [
        ("main.ast".to_owned(), 3, 20),
        ("main.ast".to_owned(), 5, 28),
        ("orders.ast".to_owned(), 4, 2),
        ("orders.ast".to_owned(), 14, 46),
        ("orders.ast".to_owned(), 14, 57),
    ];
    for request in [
        rename("src/main.ast", LINE, 29),
        rename("src/orders.ast", 4, 3),
    ] {
        let answer = memory::answer(&ask(line, &[request]), 1).clone();
        assert!(answer["error"].is_null(), "{answer}");
        assert_eq!(
            places(answer["result"]["changes"].as_object().unwrap()),
            expected
        );
    }
}

// [EXP-67], [PKG-24]
#[test]
fn all_uses_of_a_field_have_its_name_after_a_dot() {
    let request = memory::request(
        1,
        "textDocument/references",
        &json!({
            "textDocument": { "uri": memory::uri("src/orders.ast") },
            "position": { "line": 8, "character": 21 },
            "context": { "includeDeclaration": false },
        }),
    );
    let answer = memory::answer(&ask("  let _ = draft.field(.title)", &[request]), 1).clone();
    let places = answer["result"].as_array().unwrap().iter();
    let places: Vec<_> = places
        .map(|place| place["range"]["start"].clone())
        .collect();
    assert_eq!(
        places,
        [
            json!({ "line": 4, "character": 37 }),
            json!({ "line": 5, "character": 23 }),
        ]
    );
}

/// The text of `main.ast` after the only quick fix for `part` in `line`.
fn fixed(line: &str, part: &str) -> String {
    let start = line.find(part).unwrap();
    let place = |character: usize| json!({ "line": LINE, "character": character });
    let params = json!({
        "textDocument": { "uri": memory::uri("src/main.ast") },
        "range": { "start": place(start), "end": place(start + part.len()) },
        "context": { "diagnostics": [] },
    });
    let request = memory::request(1, "textDocument/codeAction", &params);
    let answer = memory::answer(&ask(line, &[request]), 1).clone();
    let actions = answer["result"].as_array().unwrap();
    assert_eq!(actions.len(), 1, "{actions:#?}");
    let edits = &actions[0]["edit"]["changes"][memory::uri("src/main.ast")];
    let character = |end: &str| {
        let character = edits[0]["range"][end]["character"].as_u64().unwrap();
        usize::try_from(character).unwrap()
    };
    let mut line = line.to_owned();
    let new_text = edits[0]["newText"].as_str().unwrap();
    line.replace_range(character("start")..character("end"), new_text);
    line
}

// [EXP-67], [PKG-24]
#[test]
fn a_text_a_wrong_name_and_a_function_get_a_fix() {
    assert_eq!(
        fixed("  let _ = draft.field(\"pool.size\")", "\"pool.size\""),
        "  let _ = draft.field(.pool.size)"
    );
    assert_eq!(
        fixed("  let _ = draft.field(.titles)", ".titles"),
        "  let _ = draft.field(.title)"
    );
    assert_eq!(
        fixed("  let _ = [draft.value].map(.title)", ".title"),
        "  let _ = [draft.value].map(fn(value) value.title)"
    );
}
