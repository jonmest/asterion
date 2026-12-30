//! What the editor offers while code is typed, also when the code does not parse.

use serde_json::{Value, json};

use crate::memory::{self, Memory};

const GEOMETRY: &str = "/// A point on a plane.
pub type Point = { x: f64, y: f64 }

/// A shape on a plane.
pub type Shape =
  | Square { side: f64 }
  | Circle(f64)

/// How far the point is from the origin.
pub fn length(point: Point) -> f64 { (point.x * point.x + point.y * point.y).sqrt() }

pub fn origin() -> Point { Point { x: 0.0, y: 0.0 } }

fn hidden(point: Point) -> f64 { point.x }
";

/// `main.ast` with `line` as the first line of `main`.
fn main_with(line: &str) -> String {
    format!(
        "import geometry (Point, Shape, length)

fn area(shape: Shape) -> f64 {{
  match shape {{
    Circle(radius) => 3.14 * radius * radius
    Square {{ side }} => side * side
  }}
}}

fn main() -> Unit does Console {{
  let point = Point {{ x: 3.0, y: 4.0 }}
  let size = length(point)
{line}
}}
"
    )
}

/// The line of `{line}` in [`main_with`].
const LINE: u32 = 12;

fn package(main: &str) -> Memory {
    Memory::new(&[("src/main.ast", main), ("src/geometry.ast", GEOMETRY)])
}

/// The labels that a completion answer offers.
pub(super) fn labels(answer: &Value) -> Vec<String> {
    let items = answer["result"]["items"].as_array().unwrap();
    let labels = items
        .iter()
        .map(|item| item["label"].as_str().unwrap().to_owned());
    labels.collect()
}

/// The item with a label.
fn item<'answer>(answer: &'answer Value, label: &str) -> &'answer Value {
    let items = answer["result"]["items"].as_array().unwrap();
    items.iter().find(|item| item["label"] == label).unwrap()
}

/// Opens `main.ast` with `line` in it, and asks for completion at the end of that line.
fn complete_at_end(line: &str) -> Value {
    let main = main_with(line);
    let character = u32::try_from(line.len()).unwrap();
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", &main),
        memory::at(
            1,
            "textDocument/completion",
            "src/main.ast",
            LINE,
            character,
        ),
    ];
    let (answers, _) = memory::session(&mut package(&main), &messages);
    memory::answer(&answers, 1).clone()
}

// [PKG-24], [EXP-39]
#[test]
fn a_dot_after_a_value_offers_its_fields_and_functions() {
    let answer = complete_at_end("  let x = point.");
    let labels = labels(&answer);
    // The fields first, then the functions of the module of the type that take it first, then
    // those of the traits that the module can name. `origin` takes no point, and `hidden` is
    // private.
    assert_eq!(labels[..3], ["x", "y", "length"]);
    assert!(!labels.contains(&"origin".to_owned()), "{labels:?}");
    assert!(!labels.contains(&"hidden".to_owned()), "{labels:?}");
    let length = item(&answer, "length");
    assert_eq!(length["detail"], "pub fn length(point: Point) -> f64");
    assert_eq!(
        length["documentation"]["value"],
        "How far the point is from the origin."
    );
    assert_eq!(length["kind"], 3);
    assert_eq!(item(&answer, "x")["kind"], 5);
}

// [PKG-24], [TYP-104]
#[test]
fn a_dot_offers_functions_of_traits_but_none_that_are_for_the_module_only() {
    let answer = complete_at_end("  let items = [1, 2]; items.");
    let sum = item(&answer, "sum");
    let detail = "fn sum[Self.Item: Zero](local self) -> Self.Item";
    assert_eq!(sum["detail"], detail);
    let answer = complete_at_end("  point.x.");
    let labels = labels(&answer);
    let has = |label: &str| labels.iter().any(|other| other == label);
    assert!(has("round") && has("to_i32") && has("max"), "{labels:?}");
    let mut hidden = labels.iter().filter(|label| label.starts_with('_'));
    assert_eq!(hidden.next(), None);
}

// [PKG-24], [EXP-39]
#[test]
fn a_dot_after_code_that_is_not_checked_is_answered_without_the_dot() {
    // `point.x` is not checked while the dot after it has no name.
    let answer = complete_at_end("  let x = point.x.fl");
    let labels = labels(&answer);
    assert!(labels.contains(&"floor".to_owned()), "{labels:?}");
    assert!(labels.contains(&"sqrt".to_owned()), "{labels:?}");
}

// [PKG-24]
#[test]
fn a_change_that_is_not_analyzed_yet_does_not_wait() {
    let before = main_with("  let x = point");
    let after = main_with("  let x = point.");
    // All messages arrive at once, so the change is analyzed only after the answer.
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", &before),
        memory::at(1, "textDocument/hover", "src/main.ast", LINE, 13),
        memory::change("src/main.ast", &after),
        memory::at(2, "textDocument/completion", "src/main.ast", LINE, 16),
    ];
    let mut host = package(&before);
    let (answers, _) = memory::session(&mut host, &messages);
    assert_eq!(labels(memory::answer(&answers, 2))[..2], ["x", "y"]);
    // The packages were read once for the first text and once for the change, after the answer.
    assert_eq!(host.reads, 2);
    let answered = answers.iter().position(|message| message["id"] == 2);
    let published = answers
        .iter()
        .rposition(|message| message["method"] == "textDocument/publishDiagnostics");
    assert!(answered < published, "{answers:#?}");
}

// [PKG-24], [EXP-40]
#[test]
fn a_dot_after_a_module_an_effect_or_a_type_offers_what_it_has() {
    let main = main_with("  let p = geometry.\n  Console.\n  Point.");
    let main = main.replacen("import geometry (", "import geometry\nimport geometry (", 1);
    let line = LINE + 1;
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", &main),
        memory::at(1, "textDocument/completion", "src/main.ast", line, 19),
        memory::at(2, "textDocument/completion", "src/main.ast", line + 1, 10),
        memory::at(3, "textDocument/completion", "src/main.ast", line + 2, 8),
    ];
    let (answers, _) = memory::session(&mut package(&main), &messages);
    let module = labels(memory::answer(&answers, 1));
    assert_eq!(module, ["Point", "Shape", "length", "origin"]);
    let effect = labels(memory::answer(&answers, 2));
    assert_eq!(
        effect,
        [
            "write",
            "write_bytes",
            "write_error",
            "read_line",
            "read_bytes",
            "read_secret",
            "terminal",
            "print",
            "print_line",
            "print_error",
            "read_all",
            "input",
            "output",
            "styled",
            "ask",
            "ask_secret"
        ]
    );
    assert_eq!(item(memory::answer(&answers, 2), "write")["kind"], 2);
    // `Point.` offers every function of its module, as `Point.origin()` calls it as well.
    let ty = labels(memory::answer(&answers, 3));
    assert_eq!(ty[..2], ["length", "origin"]);
}

// [PKG-24], [EXP-40]
#[test]
fn a_dot_after_an_effect_also_offers_the_functions_that_have_it() {
    let main = main_with("  Files.");
    let import = "import std/system/files (Files)\nimport geometry (";
    let main = main.replacen("import geometry (", import, 1);
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", &main),
        memory::at(1, "textDocument/completion", "src/main.ast", LINE + 1, 8),
    ];
    let (answers, _) = memory::session(&mut package(&main), &messages);
    let names = labels(memory::answer(&answers, 1));
    assert!(names.contains(&"list".to_owned()), "{names:?}");
    assert!(names.contains(&"read_text".to_owned()), "{names:?}");
    // A record of `std/system/files`, and a function without the effect, are only behind `files.`.
    assert!(!names.contains(&"Entry".to_owned()), "{names:?}");
}

// [PKG-24]
#[test]
fn without_a_dot_the_names_in_scope_and_the_keywords_are_offered() {
    let answer = complete_at_end("  s");
    let names = labels(&answer);
    // The variables, the latest first, then the declarations and imports of the module with the
    // variants of the types, then the prelude, then the keywords that start a statement.
    let first = [
        "size", "point", "area", "main", "geometry", "Point", "Shape", "Square", "Circle",
    ];
    assert_eq!(names[..first.len()], first);
    assert_eq!(item(&answer, "geometry")["detail"], "import geometry");
    assert!(names.contains(&"Some".to_owned()), "{names:?}");
    assert!(names.contains(&"print_line".to_owned()), "{names:?}");
    assert!(!names.contains(&"radius".to_owned()), "{names:?}");
    // After them, there are only names that need an import.
    let last = names.iter().position(|name| name == "handle").unwrap();
    let items = answer["result"]["items"].as_array().unwrap();
    let rest = items[last + 1..].iter();
    assert!(rest.clone().count() > 0);
    assert!(
        rest.clone()
            .all(|item| !item["additionalTextEdits"].is_null())
    );
    assert!(names.contains(&"let".to_owned()), "{names:?}");
    assert_eq!(item(&answer, "size")["detail"], "f64");
    // In the middle of a line, there are no keywords.
    let inside = labels(&complete_at_end("  let z = s"));
    assert!(!inside.contains(&"let".to_owned()), "{inside:?}");
}

// [PKG-24]
#[test]
fn a_pattern_after_match_offers_the_variants() {
    let main = main_with("  let s: Shape = Circle(1.0)\n  match s {\n    \n  }");
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", &main),
        memory::at(1, "textDocument/completion", "src/main.ast", LINE + 2, 4),
    ];
    let (answers, _) = memory::session(&mut package(&main), &messages);
    let answer = memory::answer(&answers, 1);
    assert_eq!(labels(answer), ["Square", "Circle"]);
    assert_eq!(item(answer, "Circle")["detail"], "Circle(f64)");
}

/// The answer to `textDocument/signatureHelp` at the end of `line` in `main.ast`.
fn signature_at_end(line: &str) -> Value {
    let main = main_with(line);
    let character = u32::try_from(line.len()).unwrap();
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", &main),
        memory::at(
            1,
            "textDocument/signatureHelp",
            "src/main.ast",
            LINE,
            character,
        ),
    ];
    let (answers, _) = memory::session(&mut package(&main), &messages);
    memory::answer(&answers, 1)["result"].clone()
}

// [PKG-24], [EXP-39]
#[test]
fn signature_help_shows_the_parameters_and_marks_the_current_one() {
    let named = signature_at_end("  let a = length(");
    assert_eq!(
        named["signatures"][0]["label"],
        "pub fn length(point: Point) -> f64"
    );
    assert_eq!(
        named["signatures"][0]["parameters"],
        json!([{ "label": "point: Point" }])
    );
    assert_eq!(
        named["signatures"][0]["documentation"]["value"],
        "How far the point is from the origin."
    );
    assert_eq!(named["activeParameter"], 0);
    // The value before the dot is the first argument.
    let method = signature_at_end("  let a = point.x.pow(");
    assert_eq!(
        method["signatures"][0]["label"],
        "fn pow(self, exponent: Self) -> Self"
    );
    assert_eq!(method["activeParameter"], 1);
    let second = signature_at_end("  let a = point.x.clamp(0.0, ");
    assert_eq!(second["activeParameter"], 2);
    // After `_`, which waits for the first argument, comes the second.
    let gap = signature_at_end("  let a = point.x.clamp(_, ");
    assert_eq!(gap["activeParameter"], 2);
    let piped = signature_at_end("  let a = 1.0 |> point.x.clamp(_, ");
    assert_eq!(piped["activeParameter"], 2);
    // Outside of a call there is none.
    assert_eq!(signature_at_end("  let a = (1, 2)"), Value::Null);
}

// [PKG-24], [EXP-10]
#[test]
fn functions_are_offered_after_the_sign_of_a_pipeline() {
    for line in ["  let a = point |> le", "  let a = point |> "] {
        let answer = complete_at_end(line);
        assert!(labels(&answer).contains(&"length".to_owned()), "{line}");
    }
    let answer = complete_at_end("  let a = point |> geometry.");
    assert!(labels(&answer).contains(&"length".to_owned()));
}

// [PKG-24], [EXP-19]
#[test]
fn the_type_of_a_loop_is_offered_after_its_colon() {
    for line in ["  for shape: ", "  for shape: Sh"] {
        let answer = complete_at_end(line);
        assert!(labels(&answer).contains(&"Shape".to_owned()), "{line}");
    }
}
