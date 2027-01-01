//! Rename and prepareRename, across the files of a package.

use serde_json::{Value, json};

use crate::memory::{self, Memory};

const SHAPES: &str = "pub type Shape =\n  | Square { side: f64 }\n  | Circle(f64)\n\npub effect Log {\n  fn write(text: String) -> Unit\n}\n\npub fn area(shape: Shape) -> f64 {\n  match shape {\n    Square { side } => side * side\n    Circle(radius) => 3.14 * radius * radius\n  }\n}\n";

const MAIN: &str = "import shapes (Shape, area)\n\nfn main() -> Unit {\n  let side = 2.0\n  let shape: Shape = Square { side }\n  let total = area(shape)\n  // total stays in comments\n  let msg = \"value ${total}\"\n  let _ = match shape {\n    Square { side } => side + 1.0\n    Circle(radius) => radius + 1.0\n  }\n  let _ = msg\n}\n";

fn package() -> Memory {
    Memory::new(&[("src/main.ast", MAIN), ("src/shapes.ast", SHAPES)])
}

fn rename_request(id: i64, path: &str, line: u32, character: u32, name: &str) -> Value {
    let params = json!({
        "textDocument": { "uri": memory::uri(path) },
        "position": { "line": line, "character": character },
        "newName": name,
    });
    memory::request(id, "textDocument/rename", &params)
}

fn prepare_request(id: i64, path: &str, line: u32, character: u32) -> Value {
    memory::at(id, "textDocument/prepareRename", path, line, character)
}

fn asked(requests: &[Value]) -> Vec<Value> {
    let mut messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", MAIN),
        memory::open("src/shapes.ast", SHAPES),
    ];
    messages.extend_from_slice(requests);
    memory::session(&mut package(), &messages).0
}

fn changed(files: &[(&str, &str)], answer: &Value) -> Vec<(String, String)> {
    let changes = answer["result"]["changes"].as_object().unwrap();
    let mut found = Vec::new();
    for (uri, edits) in changes {
        let path = uri.strip_prefix("file:///work/shop/").unwrap();
        let original = files
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, text)| *text)
            .unwrap();
        let mut text = original.to_owned();
        let mut ranges: Vec<_> = edits
            .as_array()
            .unwrap()
            .iter()
            .map(|edit| {
                let start =
                    usize::try_from(edit["range"]["start"]["character"].as_u64().unwrap()).unwrap();
                let end =
                    usize::try_from(edit["range"]["end"]["character"].as_u64().unwrap()).unwrap();
                let line =
                    usize::try_from(edit["range"]["start"]["line"].as_u64().unwrap()).unwrap();
                let line_start = text
                    .match_indices('\n')
                    .take(line)
                    .last()
                    .map_or(0, |(at, _)| at + 1);
                (
                    line_start + start,
                    line_start + end,
                    edit["newText"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        ranges.sort_by_key(|range| range.0);
        for (start, end, new_text) in ranges.into_iter().rev() {
            text.replace_range(start..end, &new_text);
        }
        found.push((path.to_owned(), text));
    }
    found
}

fn compiles_clean(files: &[(&str, &str)], changed_files: &[(String, String)]) {
    let updated: Vec<(String, String)> = files
        .iter()
        .map(|(path, text)| {
            let new = changed_files
                .iter()
                .find(|(changed, _)| changed == path)
                .map_or_else(|| (*text).to_owned(), |(_, text)| text.clone());
            ((*path).to_owned(), new)
        })
        .collect();
    let refs: Vec<(&str, &str)> = updated
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let mut host = Memory::new(&refs);
    let mut messages = vec![memory::initialize(&[])];
    for (path, text) in &refs {
        messages.push(memory::open(path, text));
    }
    let (messages, _) = memory::session(&mut host, &messages);
    let published = memory::published(&messages);
    for (uri, diagnostics) in published {
        assert!(diagnostics.is_empty(), "{uri}: {diagnostics:#?}");
    }
}

// [PKG-24]
#[test]
fn renaming_a_function_changes_it_everywhere_and_compiles() {
    let answers = asked(&[rename_request(1, "src/shapes.ast", 8, 7, "measure")]);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    let files = [("src/main.ast", MAIN), ("src/shapes.ast", SHAPES)];
    let changed_files = changed(&files, answer);
    let shapes = &changed_files
        .iter()
        .find(|(path, _)| path == "src/shapes.ast")
        .unwrap()
        .1;
    let main = &changed_files
        .iter()
        .find(|(path, _)| path == "src/main.ast")
        .unwrap()
        .1;
    assert!(shapes.contains("pub fn measure("), "{shapes}");
    assert!(
        shapes.contains("  measure(shape)") || shapes.contains("fn measure"),
        "{shapes}"
    );
    assert!(main.contains("import shapes (Shape, measure)"), "{main}");
    assert!(main.contains("let total = measure(shape)"), "{main}");
    assert!(main.contains("// total stays in comments"), "{main}");
    compiles_clean(&files, &changed_files);
}

// [PKG-24]
#[test]
fn renaming_a_field_changes_declarations_and_records() {
    let answers = asked(&[rename_request(1, "src/shapes.ast", 1, 13, "width")]);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    let files = [("src/main.ast", MAIN), ("src/shapes.ast", SHAPES)];
    let changed_files = changed(&files, answer);
    assert!(
        changed_files.iter().any(|(path, _)| path == "src/main.ast"),
        "{answer} {changed_files:#?}"
    );
    let shapes = &changed_files
        .iter()
        .find(|(path, _)| path == "src/shapes.ast")
        .unwrap()
        .1;
    let main = &changed_files
        .iter()
        .find(|(path, _)| path == "src/main.ast")
        .unwrap()
        .1;
    assert!(shapes.contains("| Square { width: f64 }"), "{shapes}");
    assert!(
        shapes.contains("Square { width: side } => side * side"),
        "{shapes}"
    );
    assert!(main.contains("Square { width: side }"), "{main}");
    assert!(main.contains("Square { width: side } =>"), "{main}");
    compiles_clean(&files, &changed_files);
}

// [PKG-24]
#[test]
fn renaming_a_local_in_a_shorthand_field_keeps_the_field() {
    let answers = asked(&[rename_request(1, "src/main.ast", 3, 6, "amount")]);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    let files = [("src/main.ast", MAIN), ("src/shapes.ast", SHAPES)];
    let changed_files = changed(&files, answer);
    let main = &changed_files
        .iter()
        .find(|(path, _)| path == "src/main.ast")
        .unwrap()
        .1;
    assert!(main.contains("let amount = 2.0"), "{main}");
    assert!(main.contains("Square { side: amount }"), "{main}");
    compiles_clean(&files, &changed_files);
}

// [PKG-24]
#[test]
fn renaming_a_local_changes_names_in_interpolations_not_comments() {
    let answers = asked(&[rename_request(1, "src/main.ast", 5, 6, "sum")]);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    let files = [("src/main.ast", MAIN), ("src/shapes.ast", SHAPES)];
    let changed_files = changed(&files, answer);
    let main = &changed_files
        .iter()
        .find(|(path, _)| path == "src/main.ast")
        .unwrap()
        .1;
    assert!(main.contains("let sum = area(shape)"), "{main}");
    assert!(main.contains("// total stays in comments"), "{main}");
    assert!(main.contains("\"value ${sum}\""), "{main}");
    compiles_clean(&files, &changed_files);
}

// [PKG-24]
#[test]
fn prepare_rename_gives_the_range_and_text() {
    let answers = asked(&[prepare_request(1, "src/shapes.ast", 8, 7)]);
    let answer = memory::answer(&answers, 1);
    assert_eq!(answer["result"]["placeholder"], "area");
    assert_eq!(
        answer["result"]["range"]["start"],
        json!({ "line": 8, "character": 7 })
    );
    assert_eq!(
        answer["result"]["range"]["end"],
        json!({ "line": 8, "character": 11 })
    );
}

// [PKG-24]
#[test]
fn rename_refuses_a_bad_or_existing_name() {
    let answers = asked(&[
        rename_request(1, "src/main.ast", 3, 6, "Bad"),
        rename_request(2, "src/main.ast", 3, 6, "shape"),
    ]);
    let one = memory::answer(&answers, 1);
    assert!(
        one["error"]["message"]
            .as_str()
            .unwrap()
            .contains("not a valid name"),
        "{one}"
    );
    let two = memory::answer(&answers, 2);
    assert!(
        two["error"]["message"]
            .as_str()
            .unwrap()
            .contains("already exists"),
        "{two}"
    );
}

const GEOMETRY: &str = "pub fn origin() -> i32 { 0 }\n";

const ALIAS_MAIN: &str = "import geometry as geo\n\nfn main() -> Unit { let _ = geo.origin() }\n";

// [PKG-24]
#[test]
fn renaming_a_variant_changes_patterns_and_values() {
    let answers = asked(&[rename_request(1, "src/shapes.ast", 1, 4, "Box")]);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    let files = [("src/main.ast", MAIN), ("src/shapes.ast", SHAPES)];
    let changed_files = changed(&files, answer);
    let shapes = &changed_files
        .iter()
        .find(|(path, _)| path == "src/shapes.ast")
        .unwrap()
        .1;
    let main = &changed_files
        .iter()
        .find(|(path, _)| path == "src/main.ast")
        .unwrap()
        .1;
    assert!(shapes.contains("| Box { side: f64 }"), "{shapes}");
    assert!(shapes.contains("Box { side } =>"), "{shapes}");
    assert!(main.contains("Box { side }"), "{main}");
    compiles_clean(&files, &changed_files);
}

// [PKG-24], [EXP-65]
#[test]
fn renaming_changes_the_names_in_default_values() {
    let limits = "pub type Kind = | Main | Other
pub let usual: i32 = 5 * 4
pub fn tag(text: Array[String], _values: Array[Never]) -> String { text.join(\"\") }
";
    let main = "import limits (Kind, tag)
fn all(most: i32 = limits.usual, kind: Kind = Main, name: String = tag\"a\") -> String {
  \"${most} ${kind == Main} ${name}\"
}
fn main() { print_line(all()) }
";
    let limits = limits.replace("| Other", "| Other deriving (Eq)");
    let files = [
        ("asterion.toml", "[package]\nname = \"shop\"\n"),
        ("src/main.ast", main),
        ("src/limits.ast", &limits),
    ];
    let cases = [
        ((1, 9), "normal", "most: i32 = limits.normal"),
        ((0, 18), "Chief", "kind: Kind = Chief"),
        ((2, 7), "plain", "name: String = plain\"a\""),
    ];
    for ((line, character), name, expected) in cases {
        let messages = [
            memory::initialize(&[]),
            memory::open("src/main.ast", main),
            memory::open("src/limits.ast", &limits),
            rename_request(1, "src/limits.ast", line, character, name),
        ];
        let answers = memory::session(&mut Memory::new(&files), &messages).0;
        let answer = memory::answer(&answers, 1);
        assert!(answer["error"].is_null(), "{answer}");
        let changed_files = changed(&files, answer);
        let mut changes = changed_files.iter();
        assert!(
            changes.any(|(_, text)| text.contains(expected)),
            "{changed_files:?}"
        );
        compiles_clean(&files[1..], &changed_files);
    }
}

// [PKG-24]
#[test]
fn renaming_an_import_alias_changes_uses() {
    let files = [("src/main.ast", ALIAS_MAIN), ("src/geometry.ast", GEOMETRY)];
    let messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", ALIAS_MAIN),
        memory::open("src/geometry.ast", GEOMETRY),
        rename_request(1, "src/main.ast", 0, 19, "g"),
    ];
    let mut host = Memory::new(&files);
    let (answers, _) = memory::session(&mut host, &messages);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    let changed_files = changed(&files, answer);
    let main = &changed_files
        .iter()
        .find(|(path, _)| path == "src/main.ast")
        .unwrap()
        .1;
    assert_eq!(
        main,
        "import geometry as g\n\nfn main() -> Unit { let _ = g.origin() }\n"
    );
    compiles_clean(&files, &changed_files);
}

// [PKG-24]
#[test]
fn renaming_a_type_parameter_changes_declarations_and_uses() {
    let text = "pub fn first[T](items: Array[T]) -> Option[T] { items.first() }\n";
    let files = [("src/main.ast", text)];
    let messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        rename_request(1, "src/main.ast", 0, 13, "U"),
    ];
    let mut host = Memory::new(&files);
    let (answers, _) = memory::session(&mut host, &messages);
    let answer = memory::answer(&answers, 1);
    assert!(answer["error"].is_null(), "{answer}");
    let changed_files = changed(&files, answer);
    let main = &changed_files[0].1;
    assert_eq!(
        main,
        "pub fn first[U](items: Array[U]) -> Option[U] { items.first() }\n"
    );
    compiles_clean(&files, &changed_files);
}

const TRAITS: &str = "pub trait Named {
  fn name(self) -> String
}

pub type Item = { title: String }

impl Named for Item {
  fn name(self) -> String { self.title }
}

pub fn label(item: Item) -> String { item.name() }
";

// [PKG-24]
#[test]
fn renaming_a_trait_and_its_member() {
    let files = [("src/main.ast", TRAITS)];
    let messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", TRAITS),
        rename_request(1, "src/main.ast", 0, 11, "Titled"),
        rename_request(2, "src/main.ast", 1, 5, "title"),
    ];
    let mut host = Memory::new(&files);
    let (answers, _) = memory::session(&mut host, &messages);
    let one = memory::answer(&answers, 1);
    assert!(one["error"].is_null(), "{one}");
    let changed_one = changed(&files, one);
    let text = &changed_one[0].1;
    assert!(text.contains("pub trait Titled"), "{text}");
    assert!(text.contains("impl Titled for Item"), "{text}");
    let two = memory::answer(&answers, 2);
    assert!(two["error"].is_null(), "{two}");
    let changed_two = changed(&files, two);
    let text = &changed_two[0].1;
    assert_eq!(text.matches("fn title(").count(), 2, "{text}");
    assert!(text.contains("item.title()"), "{text}");
    compiles_clean(&files, &changed_two);
}

// [PKG-24]
#[test]
fn renaming_an_effect_and_an_operation() {
    let text = "pub effect Log {\n  fn write(text: String) -> Unit\n}\n\npub fn note() -> Unit does Log {\n  Log.write(\"x\")\n}\n";
    let files = [("src/main.ast", text)];
    let messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        rename_request(1, "src/main.ast", 0, 11, "Audit"),
        rename_request(2, "src/main.ast", 1, 5, "emit"),
    ];
    let mut host = Memory::new(&files);
    let (answers, _) = memory::session(&mut host, &messages);
    let one = memory::answer(&answers, 1);
    assert!(one["error"].is_null(), "{one}");
    let changed_one = changed(&files, one);
    let text = &changed_one[0].1;
    assert!(text.contains("pub effect Audit"), "{text}");
    assert!(text.contains("does Audit"), "{text}");
    assert!(text.contains("Audit.write"), "{text}");
    let two = memory::answer(&answers, 2);
    assert!(two["error"].is_null(), "{two}");
    let changed_two = changed(&files, two);
    let text = &changed_two[0].1;
    assert!(text.contains("fn emit("), "{text}");
    assert!(text.contains("Log.emit("), "{text}");
    compiles_clean(&files, &changed_two);
}

// [PKG-24]
#[test]
fn rename_refuses_a_standard_library_name() {
    let text = "fn size(items: Array[i32]) -> usize { items.len() }\n";
    let messages = vec![
        memory::initialize(&[]),
        memory::open("src/main.ast", text),
        rename_request(1, "src/main.ast", 0, 44, "length"),
        prepare_request(2, "src/main.ast", 0, 44),
    ];
    let mut host = Memory::new(&[("src/main.ast", text)]);
    let (answers, _) = memory::session(&mut host, &messages);
    let one = memory::answer(&answers, 1);
    assert!(
        one["error"]["message"]
            .as_str()
            .unwrap()
            .contains("standard library"),
        "{one}"
    );
    let two = memory::answer(&answers, 2);
    assert!(
        two["error"]["message"]
            .as_str()
            .unwrap()
            .contains("standard library"),
        "{two}"
    );
}

// [TYP-67]
#[test]
fn a_name_for_the_outside_stays_when_the_name_in_the_code_changes() {
    let main = "import std/encoding (Codec)\npub type User = { as as \"as\": u8, user_id as \"userId\": u32 } deriving (Codec)\n\n\
                pub fn read(user: User) -> u32 {\n  user.user_id\n}\n";
    let files = [("src/main.ast", main)];
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", main),
        rename_request(1, "src/main.ast", 4, 8, "number"),
        rename_request(2, "src/main.ast", 1, 18, "kind"),
    ];
    let answers = memory::session(&mut Memory::new(&files), &messages).0;
    let number = changed(&files, memory::answer(&answers, 1));
    let renamed = main
        .replace("user_id as", "number as")
        .replace("user.user_id", "user.number");
    assert_eq!(number, [("src/main.ast".to_owned(), renamed)]);
    let kind = changed(&files, memory::answer(&answers, 2));
    let renamed = main.replace("{ as as", "{ kind as");
    assert_eq!(kind, [("src/main.ast".to_owned(), renamed)]);
    compiles_clean(&files, &number);
}

// [PKG-24], [EXP-19]
#[test]
fn renaming_a_type_changes_it_in_a_for() {
    let main = "import shapes (Shape)\n\nfn main() -> Unit {\n  let shapes = []\n  \
                for shape: Shape in shapes { echo shape }\n}\n";
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", main),
        memory::open("src/shapes.ast", SHAPES),
        rename_request(1, "src/shapes.ast", 0, 10, "Form"),
        memory::at(2, "textDocument/hover", "src/main.ast", 4, 14),
        memory::at(3, "textDocument/hover", "src/main.ast", 4, 7),
    ];
    let files = [("src/main.ast", main), ("src/shapes.ast", SHAPES)];
    let (answers, _) = memory::session(&mut Memory::new(&files), &messages);
    let changed_files = changed(&files, memory::answer(&answers, 1));
    let line = "for shape: Form in shapes { echo shape }";
    assert!(
        changed_files.iter().any(|(_, text)| text.contains(line)),
        "{changed_files:?}"
    );
    for (id, shown) in [(2, "pub type Shape"), (3, "shape: Shape")] {
        let hover = &memory::answer(&answers, id)["result"]["contents"]["value"];
        assert!(hover.as_str().unwrap().contains(shown), "{hover}");
    }
}

// [PKG-24], [EXP-68]
#[test]
fn a_name_and_a_tag_in_a_text_of_a_pattern_are_renamed() {
    let main = "import std/core/steps (Steps)\n\npub opaque type Key = Array[String]\n\nimpl Steps for Key {}\n\n\
                fn key(text: Array[String], values: Array[String] from Display) -> Key {\n  \
                Key(steps.put_together(text, values))\n}\n\n\
                pub fn owner(of: Key) -> String {\n  match of {\n    key\"/a/${name}\" => name\n    \
                _ => \"\"\n  }\n}\n\npub fn made(name: String) -> Key { key\"/a/${name}\" }\n";
    let files = [("src/main.ast", main)];
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", main),
        rename_request(1, "src/main.ast", 12, 14, "person"),
        rename_request(2, "src/main.ast", 12, 5, "photo"),
        memory::at(3, "textDocument/hover", "src/main.ast", 12, 14),
    ];
    let answers = memory::session(&mut Memory::new(&files), &messages).0;
    let name = changed(&files, memory::answer(&answers, 1));
    let renamed = main.replace("${name}\" => name", "${person}\" => person");
    assert_eq!(name, [("src/main.ast".to_owned(), renamed)]);
    let tag = changed(&files, memory::answer(&answers, 2));
    let renamed = main
        .replace("key\"", "photo\"")
        .replace("fn key(", "fn photo(");
    assert_eq!(tag, [("src/main.ast".to_owned(), renamed)]);
    compiles_clean(&files, &name);
    let hover = &memory::answer(&answers, 3)["result"]["contents"]["value"];
    assert!(hover.as_str().unwrap().contains("name: String"), "{hover}");
}
