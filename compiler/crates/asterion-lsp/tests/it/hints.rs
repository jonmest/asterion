//! Hints about places where a program can panic.

use serde_json::{Value, json};

use crate::memory::{self, Memory};

const ALL: &str = r#"import std/system/random with Random

pub fn divide(left: i32, right: i32) -> i32 { left / right }

pub fn remainder(left: i32, right: i32) -> i32 { left % right }

pub fn at(items: Array[i32], position: usize) -> i32 { items[position] }

pub fn option_value(option: Option[i32], message: String) -> i32 { option.expect(message) }

pub fn result_value(result: Result[i32, String], message: String) -> i32 {
  result.expect(message)
}

pub fn cut(items: Array[i32], from: usize, to: usize) -> Array[i32] {
  items.slice(from, to)
}

pub fn split_by(text: String, separator: String) -> Array[String] {
  text.split(separator)
}

pub fn split_once_by(text: String, separator: String) -> Option[(String, String)] {
  text.split_once(separator)
}

pub fn replace_part(text: String, part: String) -> String {
  text.replace(part, "x")
}

pub fn clamp_to(value: i32, low: i32, high: i32) -> i32 {
  value.clamp(low, high)
}

pub fn between(low: i32, high: i32) -> i32 does Random {
  random.between(low, high)
}

pub fn random_text(length: usize, characters: String) -> String does Random {
  random.text(length, characters)
}

pub fn clamp_assoc(value: i32, low: i32, high: i32) -> i32 {
  i32.clamp(value, low, high)
}

pub fn split_assoc(text: String, separator: String) -> Array[String] {
  String.split(text, separator)
}

fn main() -> Unit {
  let _ = 1
}
"#;

const SAFE: &str = r#"pub fn divide(left: i32) -> i32 {
  left / 2 + left % 3 + 4 / 2
}

pub fn float_divide(value: f64) -> f64 {
  value / 2.0 + value % 0.0 + 1.0 / 0.0
}

pub fn index_in_array() -> i32 {
  [1, 2, 3][1]
}

pub fn literal_separator(text: String) -> Array[String] {
  text.split(",")
}

pub fn literal_part(text: String) -> String {
  text.replace("a", "b")
}

fn main() -> Unit {
  let _ = 1
}

test "a test block gets no hints" {
  let divisor = 2
  let items = [1, 2, 3]
  let position = 1
  let value = 6 / divisor + 6 % divisor
  let _ = items[position] + Some(1).expect("value") + value
}
"#;

const ZERO: &str =
    "pub fn zero(value: i32) -> i32 { value / 0 }\n\nfn main() -> Unit { let _ = 1 }\n";

const REQUEST: &str = r#"import std/async with Async
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn answer(request: Request) -> Response {
  let count = i32.parse(http.query(request, "count").unwrap_or("1")).unwrap_or(1)
  http.response(200, "${120 / count} ${count / 2}")
}

fn main() -> Unit does HttpServer, Async, Fail[HttpError] { http.serve("127.0.0.1:8080", [route.all(answer)])? }
"#;

const BROKEN: &str = r#"fn divide(left: i32, right: i32) -> i32 { left / right }

fn main() -> Unit { "not a unit" }
"#;

const EXPECTED: [(&str, &str, &str); 14] = [
    (
        "left / right",
        "/",
        "can stop the program when the divisor is 0; `try_div` gives `None`",
    ),
    (
        "left % right",
        "%",
        "can stop the program when the divisor is 0; `try_rem` gives `None`",
    ),
    (
        "items[position]",
        "items[position]",
        "stops the program when the position is not in the array; `get` gives `None`",
    ),
    (
        "option.expect(message)",
        "expect",
        "stops the program when the value is `None`; `unwrap_or` gives a value instead",
    ),
    (
        "result.expect(message)",
        "expect",
        "stops the program when the value is `Err`; `?` passes the failure on instead",
    ),
    (
        "items.slice(from, to)",
        "slice",
        "stops the program when the range is not in the array; `checked_slice` gives `None` instead",
    ),
    (
        "text.split(separator)",
        "split",
        "stops the program when the separator is empty; `checked_split` gives `None` instead",
    ),
    (
        "text.split_once(separator)",
        "split_once",
        "stops the program when the separator is empty; `checked_split_once` gives `None` instead",
    ),
    (
        "text.replace(part, \"x\")",
        "replace",
        "stops the program when the part is empty; `checked_replace` gives `None` instead",
    ),
    (
        "value.clamp(low, high)",
        "clamp",
        "stops the program when low is above high; `try_clamp` gives `None` instead",
    ),
    (
        "random.between(low, high)",
        "between",
        "stops the program when low is above high; `checked_between` gives `None` instead",
    ),
    (
        "random.text(length, characters)",
        "text",
        "stops the program when there are no characters; `checked_text` gives `None` instead",
    ),
    (
        "i32.clamp(value, low, high)",
        "clamp",
        "stops the program when low is above high; `try_clamp` gives `None` instead",
    ),
    (
        "String.split(text, separator)",
        "split",
        "stops the program when the separator is empty; `checked_split` gives `None` instead",
    ),
];

fn position(text: &str, offset: usize) -> Value {
    let before = text.get(..offset).unwrap();
    let line = before.matches('\n').count();
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count();
    json!({
        "line": u32::try_from(line).unwrap(),
        "character": u32::try_from(column).unwrap(),
    })
}

fn range_of(source: &str, context: &str, part: &str) -> Value {
    let context_start = source.find(context).unwrap();
    let part_start = context_start + context.find(part).unwrap();
    let end = part_start + part.len();
    json!({
        "start": position(source, part_start),
        "end": position(source, end),
    })
}

fn published_for(source: &str) -> Vec<(String, Vec<Value>)> {
    let mut host = Memory::new(&[("src/main.ast", source)]);
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", source),
    ];
    let (messages, _) = memory::session(&mut host, &messages);
    memory::published(&messages)
}

// [PKG-24], [MODE-26]
#[test]
fn each_kind_of_operation_that_can_panic_gets_a_hint() {
    let published = published_for(ALL);
    assert_eq!(published.len(), 1, "{published:#?}");
    let diagnostics = &published[0].1;
    assert_eq!(diagnostics.len(), EXPECTED.len(), "{diagnostics:#?}");
    for (diagnostic, (context, part, message)) in diagnostics.iter().zip(EXPECTED) {
        assert_eq!(diagnostic["code"], "can-panic", "{diagnostic:#?}");
        assert_eq!(diagnostic["severity"], 4, "{diagnostic:#?}");
        assert_eq!(diagnostic["source"], "asterion", "{diagnostic:#?}");
        assert_eq!(diagnostic["message"], message, "{diagnostic:#?}");
        assert_eq!(
            diagnostic["range"],
            range_of(ALL, context, part),
            "{diagnostic:#?}"
        );
        assert!(message.chars().count() <= 100, "{message}");
    }
}

// [PKG-24], [TYP-64], [EXP-52]
#[test]
fn literal_divisors_floating_point_a_test_block_and_safe_calls_get_no_hints() {
    assert_eq!(published_for(SAFE), Vec::new());
}

// [PKG-24], [TYP-64]
#[test]
fn a_zero_in_the_code_gets_a_hint_after_its_warning() {
    let published = published_for(ZERO);
    assert_eq!(published.len(), 1, "{published:#?}");
    let diagnostics = &published[0].1;
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert_eq!(diagnostics[0]["code"], "TYP-64");
    assert_eq!(diagnostics[0]["severity"], 2);
    assert_eq!(diagnostics[1]["code"], "can-panic");
    assert_eq!(diagnostics[1]["severity"], 4);
    assert_eq!(
        diagnostics[1]["message"],
        "can stop the program when the divisor is 0; `try_div` gives `None`"
    );
    assert_eq!(diagnostics[1]["range"], range_of(ZERO, "value / 0", "/"));
}

// [PKG-24]
#[test]
fn a_file_with_an_error_gets_no_hints() {
    let published = published_for(BROKEN);
    assert_eq!(published.len(), 1, "{published:#?}");
    let diagnostics = &published[0].1;
    assert!(!diagnostics.is_empty(), "{diagnostics:#?}");
    for diagnostic in diagnostics {
        assert_eq!(diagnostic["severity"], 1, "{diagnostic:#?}");
        assert!(diagnostic["code"] != "can-panic", "{diagnostic:#?}");
    }
}

// [PKG-24]
#[test]
fn a_helper_in_a_test_file_gets_no_hints() {
    let text = "pub fn first(items: Array[i32]) -> i32 { items.first().expect(\"one\") }\n";
    for (path, count) in [("src/main.ast", 1), ("src/main_test.ast", 0)] {
        let messages = [memory::initialize(&[]), memory::open(path, text)];
        let (said, _) = memory::session(&mut Memory::new(&[(path, text)]), &messages);
        let hints = memory::published(&said)
            .into_iter()
            .flat_map(|(_, shown)| shown);
        assert_eq!(hints.count(), count, "{path}");
    }
}

const OTHER: &str = r"pub fn grouped(left: i32, offset: i32, right: i32) -> i32 {
  (left + offset) / right
}

pub fn negative(left: i32, right: i32) -> i32 {
  -left / right
}

pub fn right_group(left: i32, right: i32) -> i32 {
  left / (right + 1)
}

pub fn at_offset(items: Array[i32], position: usize) -> i32 {
  items[position + 1]
}

pub fn assign(items: Array[i32], position: usize, value: i32) -> Array[i32] {
  let mut copy = items
  copy[position] = value
  copy
}

fn main() -> Unit {
  let _ = 1
}
";

fn actions_for_range(source: &str, range: &Value) -> Vec<Value> {
    let params = json!({
        "textDocument": { "uri": memory::uri("src/main.ast") },
        "range": range,
        "context": { "diagnostics": [] },
    });
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", source),
        memory::request(1, "textDocument/codeAction", &params),
    ];
    let mut host = Memory::new(&[("src/main.ast", source)]);
    let (answers, _) = memory::session(&mut host, &messages);
    memory::answer(&answers, 1)["result"]
        .as_array()
        .unwrap()
        .clone()
}

fn actions_at(source: &str, context: &str, part: &str) -> Vec<Value> {
    actions_for_range(source, &range_of(source, context, part))
}

fn action_at(source: &str, context: &str, part: &str) -> Value {
    let actions = actions_at(source, context, part);
    assert_eq!(actions.len(), 1, "{actions:#?}");
    actions[0].clone()
}

fn assert_fix(action: &Value, title: &str, range: &Value, new_text: &str) {
    assert_eq!(action["title"], title, "{action:#?}");
    assert_eq!(action["kind"], "quickfix", "{action:#?}");
    let changes = action["edit"]["changes"].as_object().unwrap();
    assert_eq!(changes.len(), 1, "{action:#?}");
    let uri = memory::uri("src/main.ast");
    assert_eq!(
        changes[uri.as_str()],
        json!([{ "range": range, "newText": new_text }]),
        "{action:#?}"
    );
}

fn apply_edit(source: &str, action: &Value) -> String {
    let uri = memory::uri("src/main.ast");
    let edits = action["edit"]["changes"][uri.as_str()].as_array().unwrap();
    assert_eq!(edits.len(), 1, "{action:#?}");
    let edit = &edits[0];
    let start = offset(source, &edit["range"]["start"]);
    let end = offset(source, &edit["range"]["end"]);
    let new_text = edit["newText"].as_str().unwrap();
    format!(
        "{}{}{}",
        source.get(..start).unwrap(),
        new_text,
        source.get(end..).unwrap()
    )
}

fn offset(source: &str, position: &Value) -> usize {
    let line = usize::try_from(position["line"].as_u64().unwrap()).unwrap();
    let column = usize::try_from(position["character"].as_u64().unwrap()).unwrap();
    let line_start = source
        .match_indices('\n')
        .take(line)
        .last()
        .map_or(0, |(index, _)| index + 1);
    let rest = source.get(line_start..).unwrap();
    let bytes: usize = rest.chars().take(column).map(char::len_utf8).sum();
    line_start + bytes
}

// [PKG-24]
#[test]
fn division_and_remainder_get_checked_calls() {
    let divide = action_at(ALL, "left / right", "/");
    assert_fix(
        &divide,
        "Use `try_div`, which gives `None`",
        &range_of(ALL, "left / right", "left / right"),
        "left.try_div(right)",
    );
    assert_eq!(
        apply_edit(ALL, &divide),
        ALL.replacen("left / right", "left.try_div(right)", 1)
    );
    let remainder = action_at(ALL, "left % right", "%");
    assert_fix(
        &remainder,
        "Use `try_rem`, which gives `None`",
        &range_of(ALL, "left % right", "left % right"),
        "left.try_rem(right)",
    );
    assert_eq!(
        apply_edit(ALL, &remainder),
        ALL.replacen("left % right", "left.try_rem(right)", 1)
    );
}

// [PKG-24]
#[test]
fn operands_keep_their_text_and_get_parentheses_when_they_need_them() {
    let grouped = action_at(OTHER, "(left + offset) / right", "/");
    assert_fix(
        &grouped,
        "Use `try_div`, which gives `None`",
        &range_of(OTHER, "(left + offset) / right", "(left + offset) / right"),
        "(left + offset).try_div(right)",
    );
    assert_eq!(
        apply_edit(OTHER, &grouped),
        OTHER.replacen(
            "(left + offset) / right",
            "(left + offset).try_div(right)",
            1
        )
    );
    let negative = action_at(OTHER, "-left / right", "/");
    assert_fix(
        &negative,
        "Use `try_div`, which gives `None`",
        &range_of(OTHER, "-left / right", "-left / right"),
        "(-left).try_div(right)",
    );
    assert_eq!(
        apply_edit(OTHER, &negative),
        OTHER.replacen("-left / right", "(-left).try_div(right)", 1)
    );
    let right_group = action_at(OTHER, "left / (right + 1)", "/");
    assert_fix(
        &right_group,
        "Use `try_div`, which gives `None`",
        &range_of(OTHER, "left / (right + 1)", "left / (right + 1)"),
        "left.try_div((right + 1))",
    );
    assert_eq!(
        apply_edit(OTHER, &right_group),
        OTHER.replacen("left / (right + 1)", "left.try_div((right + 1))", 1)
    );
}

// [PKG-24]
#[test]
fn reading_an_index_becomes_get() {
    let indexed = action_at(ALL, "items[position]", "items[position]");
    assert_fix(
        &indexed,
        "Use `get`, which gives `None`",
        &range_of(ALL, "items[position]", "items[position]"),
        "items.get(position)",
    );
    assert_eq!(
        apply_edit(ALL, &indexed),
        ALL.replacen("items[position]", "items.get(position)", 1)
    );
    let offset = action_at(OTHER, "items[position + 1]", "items[position + 1]");
    assert_fix(
        &offset,
        "Use `get`, which gives `None`",
        &range_of(OTHER, "items[position + 1]", "items[position + 1]"),
        "items.get(position + 1)",
    );
    assert_eq!(
        apply_edit(OTHER, &offset),
        OTHER.replacen("items[position + 1]", "items.get(position + 1)", 1)
    );
}

struct CallFix {
    context: &'static str,
    part: &'static str,
    name: &'static str,
    old: &'static str,
    new: &'static str,
}

const CALL_FIXES: [CallFix; 9] = [
    CallFix {
        context: "items.slice(from, to)",
        part: "slice",
        name: "checked_slice",
        old: "items.slice(from, to)",
        new: "items.checked_slice(from, to)",
    },
    CallFix {
        context: "text.split(separator)",
        part: "split",
        name: "checked_split",
        old: "text.split(separator)",
        new: "text.checked_split(separator)",
    },
    CallFix {
        context: "text.split_once(separator)",
        part: "split_once",
        name: "checked_split_once",
        old: "text.split_once(separator)",
        new: "text.checked_split_once(separator)",
    },
    CallFix {
        context: "text.replace(part, \"x\")",
        part: "replace",
        name: "checked_replace",
        old: "text.replace(part, \"x\")",
        new: "text.checked_replace(part, \"x\")",
    },
    CallFix {
        context: "value.clamp(low, high)",
        part: "clamp",
        name: "try_clamp",
        old: "value.clamp(low, high)",
        new: "value.try_clamp(low, high)",
    },
    CallFix {
        context: "random.between(low, high)",
        part: "between",
        name: "checked_between",
        old: "random.between(low, high)",
        new: "random.checked_between(low, high)",
    },
    CallFix {
        context: "random.text(length, characters)",
        part: "text",
        name: "checked_text",
        old: "random.text(length, characters)",
        new: "random.checked_text(length, characters)",
    },
    CallFix {
        context: "i32.clamp(value, low, high)",
        part: "clamp",
        name: "try_clamp",
        old: "i32.clamp(value, low, high)",
        new: "i32.try_clamp(value, low, high)",
    },
    CallFix {
        context: "String.split(text, separator)",
        part: "split",
        name: "checked_split",
        old: "String.split(text, separator)",
        new: "String.checked_split(text, separator)",
    },
];

// [PKG-24]
#[test]
fn library_calls_are_renamed_to_their_safe_partners() {
    for fix in CALL_FIXES {
        let action = action_at(ALL, fix.context, fix.part);
        let title = format!("Use `{}`, which gives `None`", fix.name);
        assert_fix(
            &action,
            &title,
            &range_of(ALL, fix.context, fix.part),
            fix.name,
        );
        assert_eq!(apply_edit(ALL, &action), ALL.replacen(fix.old, fix.new, 1));
    }
}

// [PKG-24]
#[test]
fn a_range_that_touches_no_hint_gives_no_actions() {
    assert_eq!(actions_at(ALL, "left / right", "left"), Vec::<Value>::new());
    assert_eq!(actions_at(ALL, "fn divide", "divide"), Vec::<Value>::new());
}

// [PKG-24]
#[test]
fn expect_and_an_index_assignment_get_no_action() {
    assert_eq!(
        actions_at(ALL, "option.expect(message)", "expect"),
        Vec::<Value>::new()
    );
    assert_eq!(
        actions_at(ALL, "result.expect(message)", "expect"),
        Vec::<Value>::new()
    );
    assert_eq!(
        actions_at(OTHER, "copy[position] = value", "copy[position]"),
        Vec::<Value>::new()
    );
}

// [PKG-24], [TYP-65]
#[test]
fn a_division_by_a_value_from_a_request_is_a_warning_without_a_hint() {
    let published = published_for(REQUEST);
    assert_eq!(published.len(), 1, "{published:#?}");
    let diagnostics = &published[0].1;
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    let warning = &diagnostics[0];
    assert_eq!(warning["code"], "TYP-65");
    assert_eq!(warning["severity"], 2);
    assert_eq!(
        warning["range"],
        range_of(REQUEST, "120 / count", "120 / count")
    );
    assert_eq!(
        warning["message"],
        "a request can cause a panic here\n`try_div` gives `None` instead"
    );
    let label = &warning["relatedInformation"][0];
    assert_eq!(
        label["message"],
        "`count` comes from the request and can be 0"
    );
}

// [PKG-24], [TYP-65]
#[test]
fn the_quick_fix_of_a_warned_operation_is_offered_anywhere_on_the_warning() {
    let expected = range_of(REQUEST, "120 / count", "120 / count");
    for part in ["/", "count", "120"] {
        let action = action_at(REQUEST, "120 / count", part);
        assert_fix(
            &action,
            "Use `try_div`, which gives `None`",
            &expected,
            "120.try_div(count)",
        );
        assert_eq!(
            apply_edit(REQUEST, &action),
            REQUEST.replacen("120 / count", "120.try_div(count)", 1)
        );
    }
}

/// The text after the change of an action.
fn applied(source: &str, action: &Value) -> String {
    let changes = action["edit"]["changes"].as_object().unwrap();
    let edits = changes.values().next().unwrap().as_array().unwrap();
    let offset = |position: &Value| {
        let number = |name: &str| usize::try_from(position[name].as_u64().unwrap()).unwrap();
        let before = source.split_inclusive('\n').take(number("line"));
        before.map(str::len).sum::<usize>() + number("character")
    };
    let mut edits: Vec<_> = edits
        .iter()
        .map(|edit| {
            let range = &edit["range"];
            let text = edit["newText"].as_str().unwrap();
            (offset(&range["start"]), offset(&range["end"]), text)
        })
        .collect();
    edits.sort_by_key(|(start, _, _)| *start);
    let mut result = source.to_owned();
    for (start, end, text) in edits.into_iter().rev() {
        result.replace_range(start..end, text);
    }
    result
}

/// The titles of the actions at `part`, and the text after the first one.
fn fixed(source: &str, part: &str) -> (Vec<String>, String) {
    let actions = actions_at(source, part, part);
    let titles = actions
        .iter()
        .map(|action| action["title"].as_str().unwrap().to_owned());
    let first = actions
        .first()
        .unwrap_or_else(|| panic!("no action at {part}"));
    (titles.collect(), applied(source, first))
}

// [PKG-24], [MOD-31]
#[test]
fn an_import_that_is_missing_can_be_added() {
    let code = "fn f(a: Route) -> Unit {}\n\nfn main() -> Unit {}\n";
    let (titles, changed) = fixed(code, "Route");
    let wanted = [
        "Import `Route` from `std/http`",
        "Import `Route` from `std/page/routes`",
    ];
    assert_eq!(titles, wanted);
    assert_eq!(changed, format!("import std/http with Route\n\n{code}"));
    let code = "/// About this module.\n\n/// About f.\nfn f(a: Route) -> Unit {}\n";
    let (_, changed) = fixed(code, "Route");
    assert!(
        changed.starts_with("/// About this module.\n\nimport std/http with Route\n\n/// About f.")
    );
    let code =
        "import std/cache\nimport std/encoding with Value\n\nfn f(a: Route, b: Value) -> Unit {}\n";
    let (_, changed) = fixed(code, "Route");
    let start = "import std/cache\nimport std/encoding with Value\nimport std/http with Route\n\n";
    assert!(changed.starts_with(start), "{changed}");
    // The standard library comes before other modules, as the formatter puts it.
    let code = "import app\n\nfn f(a: Route) -> Unit {}\n";
    let (_, changed) = fixed(code, "Route");
    let start = "import std/http with Route\n\nimport app\n\n";
    assert!(changed.starts_with(start), "{changed}");
    let code = "import std/http as web with Request\n\nfn f(a: Route, b: Request) -> Unit {}\n";
    let (titles, changed) = fixed(code, "Route");
    let line = "import std/http as web with Request, Route";
    assert_eq!(titles, wanted);
    assert!(changed.starts_with(&format!("{line}\n\n")), "{changed}");
    let code = "fn f() -> Unit { let _ = json.parse(\"1\") }\n";
    assert!(
        fixed(code, "json")
            .1
            .starts_with("import std/encoding/json\n\nfn")
    );
}

// [PKG-24], [MOD-31]
#[test]
fn an_import_that_is_wrong_can_be_changed() {
    let end = "\nfn main() -> Unit {}\n";
    for (before, part, after) in [
        (
            "import std/web with Route\n",
            "import std",
            "import std/http with Route\n",
        ),
        (
            "import std/encoding/jsn as j\n",
            "import std",
            "import std/encoding/json as j\n",
        ),
        (
            "import std/time with Route, Time\n",
            "Route",
            "import std/http with Route\nimport std/time with Time\n",
        ),
        (
            "import std/time with Route\n",
            "Route",
            "import std/http with Route\n",
        ),
        (
            "import std/encoding/compress with Gzip\n",
            "Gzip",
            "import std/encoding/compress with Format\n",
        ),
        (
            "import std/time with sleep\n",
            "sleep",
            "import std/async with Async\n",
        ),
        ("import std/system/console with Some\n", "Some", ""),
        (
            "import std/time with DecodeError\nimport std/encoding with Value\n",
            "DecodeError",
            "import std/encoding with DecodeError, Value\n",
        ),
    ] {
        let (_, changed) = fixed(&format!("{before}{end}"), part);
        let wanted = format!("{after}{end}");
        // Without the import, the file does not start with an empty line.
        assert_eq!(changed, wanted.trim_start(), "{before}");
    }
}

// [PKG-24], [GRM-01]
#[test]
fn a_statement_after_a_block_can_go_on_its_own_line() {
    let code = "fn main() -> Unit {\n  for x in [1] { let _ = x } exit(1)\n}\n";
    let (titles, changed) = fixed(code, "exit");
    assert_eq!(titles, ["Put `exit` on a line of its own"]);
    let after = "fn main() -> Unit {\n  for x in [1] { let _ = x }\n  exit(1)\n}\n";
    assert_eq!(changed, after);
    let arms = "fn f(n: i32) -> i32 {\n  match n { 1 => { 2 } _ => 3 }\n}\n";
    assert!(fixed(arms, "_ => 3").1.contains("{ 2 }\n  _ => 3 }"));
}

// [PKG-24], [TYP-41]
#[test]
fn a_type_that_has_to_be_written_can_be_added() {
    let code = "import std/encoding with Decode, DecodeError\nimport std/encoding/json\n\n\
                type User = { name: String } deriving (Decode)\n\n\
                fn f(text: String) -> String {\n  \
                  let found = json.decode(text)\n  \
                  match found { Ok(it) => it.name, Err(_) => \"\" }\n}\n";
    let (titles, changed) = fixed(code, "it.name");
    let line = "let found: Result[User, DecodeError] = ";
    assert_eq!(
        titles,
        [format!("Write its type after the name: `{line}...`")]
    );
    assert_eq!(changed, code.replace("let found = ", line));
    let code = "type User = { name: String }\nfn f() -> Unit { let _ = fn(it) it.name }\n";
    let (_, changed) = fixed(code, "it) it.name");
    assert_eq!(changed, code.replace("fn(it)", "fn(it: User)"));
}

// [ARC-22], [TYP-48], [GRM-11], [EXP-05]
#[test]
fn a_form_of_another_language_can_be_changed_to_the_one_that_is_meant() {
    for (before, part, after) in [
        (
            "let a = n >> 4 & 15",
            "n >> 4 & 15",
            "let a = n.shift_right(4).bit_and(15)",
        ),
        (
            "let a = [n] |> f() == [2]",
            "[n] |> f()",
            "let a = ([n] |> f()) == [2]",
        ),
        (
            "let (mut a, b) = (n, 1)",
            "(mut a, b)",
            "let (a_value, b) = (n, 1)\n  let mut a = a_value",
        ),
    ] {
        let code = |line: &str| format!("fn g(n: i32) -> Unit {{\n  {line}\n}}\n");
        assert_eq!(fixed(&code(before), part).1, code(after));
    }
}
