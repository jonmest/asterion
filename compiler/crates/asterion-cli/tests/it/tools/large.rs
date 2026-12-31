//! Programs with many declarations in one file, which take as long for each of them as small ones do.

use std::fmt::Write as _;
use std::ops::Range;
use std::process::Command;
use std::time::Duration;

use crate::commands;
use crate::files::folder;

/// How much larger the second program is.
const TIMES: usize = 6;

/// The time that the processor works to run a command for a program, the shortest of a few. Other
/// programs on the machine do not count.
fn time_of(command: &str, name: &str, text: &str) -> Duration {
    let file = folder::empty(name).join("main.ast");
    folder::write(&file, text);
    let times = (0..3).map(|_| {
        let timed = "TIMEFORMAT=%3U; time \"$0\" \"$2\" \"$1\"";
        let output = Command::new("bash")
            .args(["-c", timed, env!("CARGO_BIN_EXE_asterion")])
            .arg(&file)
            .arg(command)
            .env("LC_ALL", "C")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{shown}");
        let seconds = shown.lines().last().and_then(|line| line.parse().ok());
        Duration::from_secs_f64(seconds.unwrap())
    });
    times.min().unwrap_or_default()
}

/// Looking at each declaration from every other one takes `TIMES * TIMES` as long.
fn assert_grows_with_the_text(
    command: &str,
    name: &str,
    program_of: fn(usize) -> String,
    count: usize,
) {
    let small = time_of(command, name, &program_of(count));
    let large = time_of(command, name, &program_of(count * TIMES));
    let most = small * u32::try_from(TIMES * 5 / 3).unwrap_or(u32::MAX);
    assert!(
        large < most,
        "{count} declarations take {small:?}, {TIMES} times as many {large:?}"
    );
}

// [ARC-20]
#[test]
fn a_file_with_many_tests_takes_time_for_each_of_them_once() {
    let tests = |count: usize| {
        let mut text = String::new();
        for number in 0..count {
            writeln!(
                text,
                "test \"number {number}\" {{\n  let twice = {number} * 2\n  \
                 assert(twice == {number} + {number})\n  assert(twice >= {number})\n}}"
            )
            .unwrap();
        }
        text
    };
    assert_grows_with_the_text("check", "many_tests", tests, 300);
}

// [ARC-20]
#[test]
fn many_types_that_implement_one_trait_are_not_compared_with_each_other() {
    let types = |count: usize| {
        let mut text = String::new();
        for number in 0..count {
            writeln!(
                text,
                "pub type Order{number} = {{ id: i32 }} deriving (Eq)\n\
                 pub fn same_{number}(one: Order{number}) -> Bool {{ one == one }}"
            )
            .unwrap();
        }
        text
    };
    assert_grows_with_the_text("check", "many_types", types, 300);
}

// [ARC-20], [TYP-06]
#[test]
fn a_field_of_a_large_record_takes_no_look_at_all_the_others() {
    let record = |count: usize| {
        let mut text = "type Large = {\n".to_owned();
        for number in 0..count {
            writeln!(text, "  field_{number}: i32,").unwrap();
        }
        text.push_str("} deriving (Eq, Debug)\n\nfn main() { print_line(1) }\n");
        text
    };
    assert_grows_with_the_text("check", "large_record", record, 500);
}

// [ARC-20]
#[test]
fn a_long_table_in_the_program_takes_time_for_each_row_once() {
    let table = |count: usize| {
        let mut text = "type Row = { id: i32, name: String }\n\nfn main() {\n".to_owned();
        text.push_str("  let names = [\n");
        for number in 0..count {
            writeln!(text, "    \"name {number}\",").unwrap();
        }
        text.push_str("  ]\n  let written = [\n");
        for number in 0..count {
            writeln!(text, "    Row {{ id: {number}, name: \"row {number}\" }},").unwrap();
        }
        text.push_str("  ]\n  assert(names.len() == written.len())\n}\n");
        text
    };
    assert_grows_with_the_text("run", "long_table", table, 500);
}

// [ARC-20], [EXP-07]
#[test]
fn a_long_loop_takes_time_for_each_change_of_an_array_once() {
    let changes = |count: usize| {
        let mut text =
            "fn main() {\n  let mut all: Array[i32] = []\n  for _ in 0..2 {\n".to_owned();
        for number in 0..count {
            writeln!(
                text,
                "    let more{number} = all.push({number})\n    all = more{number}\n    all = all.push(1)"
            )
            .unwrap();
        }
        text + "  }\n  print_line(\"${all.len()}\")\n}\n"
    };
    assert_grows_with_the_text("check", "changes_in_a_loop", changes, 700);
}

/// Each step has to find its own position again, and what it reads of the variable, without a look at all others.
// [ARC-20], [EXP-07]
#[test]
fn a_long_loop_takes_time_for_each_change_of_an_element_once() {
    let changes = |count: usize| {
        let mut text = "type Row = { items: Array[usize], count: usize }
fn main() {
  let mut rows = [Row { items: [], count: 0 }, Row { items: [], count: 1 }]
  let mut grid: Array[Array[usize]] = [[0], [0]]
  let mut i: usize = 0
  for n in 0..2 {
"
        .to_owned();
        for number in 0..count {
            writeln!(
                text,
                "    rows[i].items = rows[i].items.push({number})\n    grid[n % 2][0] = grid[n % 2][0] + 1\n    i = 1 - i"
            )
            .unwrap();
        }
        text + "  }\n  print_line(\"${rows[i].count + grid[0][0]}\")\n}\n"
    };
    assert_grows_with_the_text("check", "elements_in_a_loop", changes, 500);
}

// [ARC-20]
#[test]
fn a_match_with_many_arms_takes_time_for_each_of_them_once() {
    let arms = |count: usize| {
        let mut text = "fn number(name: String) -> i32 {\n  match name {\n".to_owned();
        for number in 0..count {
            writeln!(text, "    \"name {number}\" => {number}").unwrap();
        }
        text.push_str("    _ => -1\n  }\n}\n\nfn main() {\n  assert(number(\"name 7\") == 7)\n}\n");
        text
    };
    assert_grows_with_the_text("run", "many_arms", arms, 300);
}

// [ARC-20]
#[test]
fn a_record_can_have_more_than_a_thousand_fields() {
    let mut text = "import std/encoding (Codec)\n\ntype Row = {".to_owned();
    for number in 0..1_500 {
        write!(text, " field_{number}: i32,").unwrap();
    }
    text.push_str(" } deriving (Codec)\n\nfn main() {\n  print_line(1)\n}\n");
    time_of("check", "many_fields", &text);
}

// [ARC-20]
#[test]
fn the_code_of_a_record_with_many_fields_grows_with_the_fields() {
    let record = |count: usize| {
        let mut text = "import std/encoding (Codec, DecodeError)\nimport std/encoding/json\n\n\
                        type Row = {"
            .to_owned();
        for number in 0..count {
            write!(text, " field_{number}: i32,").unwrap();
        }
        text.push_str(
            " } deriving (Codec)\n\nfn main() {\n  \
             let row: Result[Row, DecodeError] = attempt { json.decode(\"{}\")? }\n  \
             assert(row.map(fn(row) json.encode(row)).is_err())\n}\n",
        );
        text
    };
    assert_grows_with_the_text("run", "wide_record", record, 100);
}

/// Decodes a text for a record with 120 fields, whose field at `wrong` is a number, for each of them and
/// for none.
const WIDE: &str = r#"
fn text(wrong: i32) -> String {
  let part = fn(i: i32) if i == wrong { "\"f${i}\": 7" } else { "\"f${i}\": \"value ${i}\"" }
  "{${(0..120).map(part).join(", ")}}"
}

fn main() {
  for wrong in 0..=120 {
    let read: Result[Wide, DecodeError] = attempt { json.decode(text(wrong))? }
    match read {
      Ok(wide) => {
        let again: Result[Wide, DecodeError] = attempt { json.decode(json.encode(wide))? }
        assert(wrong == 120 && again == Ok(wide))
      }
      Err(error) => assert("${error}".ends_with("f${wrong}: expected a string, found a number"))
    }
  }
}
"#;

// [ARC-14]
#[test]
fn a_wide_record_leaves_nothing_behind_wherever_its_decoder_stops() {
    let mut text =
        "import std/encoding (Codec, DecodeError)\nimport std/encoding/json\n\ntype Wide = {"
            .to_owned();
    for number in 0..120 {
        write!(text, " f{number}: String,").unwrap();
    }
    text.push_str(" } deriving (Eq, Codec)\n");
    text.push_str(WIDE);
    let file = folder::empty("wide_decoder").join("main.ast");
    folder::write(&file, &text);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .arg(&file)
        // The program panics if an object is let go of twice, or is left at the end.
        .env("ASTERION_CHECK_OBJECTS", "2")
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{shown}");
}

/// The program with `count` type parameters in the same code. Each value is pushed to an array, which has to know
/// whether it is an object. Every third one is a text.
fn many_types(form: &str, count: usize) -> String {
    let list = |range: Range<usize>, write: fn(usize) -> String| {
        range.map(write).collect::<Vec<_>>().join(", ")
    };
    let types = |range| list(range, |at| format!("T{at}"));
    let parameters = |range| list(range, |at| format!("p{at}: T{at}"));
    let value = |at: usize| match at % 3 {
        0 => format!("\"t{at}\""),
        _ => at.to_string(),
    };
    let values = |range| list(range, value);
    let sum = |range| list(range, |at| format!("[p{at}, p{at}].push(p{at}).len()"));
    let (all, some) = (0..count, 2..count);
    let body = format!("{{ [{}].sum() }}", sum(all.clone()));
    match form {
        "function" => format!(
            "fn all[{}]({}) -> usize {body}
fn main() {{ print_line(all({})) }}",
            types(all.clone()),
            parameters(all.clone()),
            values(all),
        ),
        // `Self` is one of them.
        "trait" => {
            let own = 1..count;
            let body = body.replacen("[p0, p0].push(p0).len()", "3", 1);
            let head = format!(
                "fn all[{}](self, {}) -> usize",
                types(own.clone()),
                parameters(own.clone())
            );
            format!(
                "type One = {{ name: String }}
trait Many {{ {head} }}
impl Many for One {{ {head} {body} }}
fn through[M: Many](many: M) -> usize {{ many.all({}) }}
fn main() {{ print_line(through(One {{ name: \"a\" }})) }}",
                values(own),
            )
        }
        // Two are those of the implementation.
        _ => {
            let head = format!(
                "fn all[{}](self, {}) -> usize",
                types(some.clone()),
                parameters(some.clone())
            );
            let first = "let (p0, p1) = (self.first, self.second)";
            format!(
                "type Two[A, B] = {{ first: A, second: B }}
trait Many {{ {head} }}
impl[A, B] Many for Two[A, B] {{ {head} {{ {first}
{body} }} }}
fn main() {{ print_line(Two {{ first: \"a\", second: 1 }}.all({})) }}",
                values(some),
            )
        }
    }
}

/// A word says of each type parameter whether it stands for objects, and what is in them. With more than it has bits
/// for, the program would take a number for an address.
// [TYP-08], [ARC-14]
#[test]
fn more_type_parameters_than_a_native_program_can_have_are_an_error() {
    for form in ["function", "trait", "implementation"] {
        for count in [31, 32, 33, 34, 70] {
            let file = folder::empty(&format!("types_{form}_{count}")).join("main.ast");
            folder::write(&file, &many_types(form, count));
            let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
                .args(["run", "--target", "native", file.to_str().unwrap()])
                .env("ASTERION_CHECK_OBJECTS", "2")
                .output();
            let ran = commands::outcome(&output.unwrap());
            let is_possible = count <= 32;
            let expected = if is_possible {
                format!("{}\n", count * 3)
            } else {
                String::new()
            };
            assert_eq!(ran.output, expected, "{form} {count}: {}", ran.errors);
            let said = "type parameters at the same time, and 32 is the most";
            assert_eq!(
                ran.errors.contains(said),
                !is_possible,
                "{form} {count}: {}",
                ran.errors
            );
        }
    }
}
