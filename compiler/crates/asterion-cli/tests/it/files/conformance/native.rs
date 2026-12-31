//! Runs the conformance programs on both targets, and checks that they print the same and end the
//! same (decision 0029). Those in `native/` use what a browser does not have, and
//! `rules.rs` checks what they print. The runtime library counts the objects, so
//! a program that leaves one alive fails. Needs the runtime library next to `asterion`: `just runtime`.
//!
//! One test runs the listed files of one folder, and large folders are cut in parts, so that no test
//! comes near the time limit of the test runner, also on the slow machines of GitHub.
//!
//! `just native-on` runs them for another machine: `ASTERION_TEST_TARGET` names its target, and
//! `ASTERION_RUN_WITH` what runs its programs here.

use std::env;
use std::fs;
use std::path::PathBuf;

use crate::program;

use super::same::{listed_names, part, same_as_javascript, tests_folder};
use super::{parts, same};

/// The folders of `tests/conformance`. A listed file must be in one of them.
const FOLDERS: [&str; 10] = [
    "effects",
    "expressions",
    "ffi",
    "modes",
    "modules",
    "opaque_types",
    "programs",
    "same_names",
    "traits",
    "types",
];

#[test]
fn every_native_file_is_run() {
    let names = listed_names("native.txt");
    assert!(!names.is_empty());
    for name in &names {
        let folder = name.split_once('/').map(|(first, _)| first);
        assert!(
            folder.is_some_and(|folder| FOLDERS.contains(&folder)),
            "{name} is in no folder that a test runs: add a test for the folder"
        );
        let path = tests_folder().join("conformance").join(name);
        assert!(path.is_file(), "{name} is listed but does not exist");
    }
}

// [PKG-03]
#[test]
fn programs_that_only_the_native_target_runs_are_refused_for_the_browser() {
    let mut names: Vec<_> = fs::read_dir(parts::root().join("native"))
        .unwrap()
        .map(|file| file.unwrap().path().with_extension(""))
        .map(|file| format!("native/{}", file.file_name().unwrap().display()))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    let package = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("native-in-the-browser");
    parts::copy_package(&package, &names);
    let arguments = ["test", "--target", "browser", package.to_str().unwrap()];
    let errors = String::from_utf8(program::asterion(&arguments).stderr).unwrap();
    // Each error has the line with its place after the message.
    let lines: Vec<_> = errors.lines().collect();
    let places = lines.windows(2).filter_map(|pair| match pair {
        [error, place] if error.starts_with("error[PKG-03]: ") => Some(*place),
        _ => None,
    });
    let places: Vec<_> = places.collect();
    for name in names {
        let file = format!("/{name}.ast:");
        let is_refused = places.iter().any(|place| place.contains(&file));
        assert!(is_refused, "{name} is not refused\n{errors}");
    }
}

#[test]
fn native_effects_1_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 0, 6));
}

#[test]
fn native_effects_2_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 1, 6));
}

#[test]
fn native_effects_3_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 2, 6));
}

#[test]
fn native_effects_4_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 3, 6));
}

#[test]
fn native_effects_5_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 4, 6));
}

#[test]
fn native_effects_6_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 5, 6));
}

#[test]
fn native_expressions_1_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 0, 10));
}

#[test]
fn native_expressions_2_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 1, 10));
}

#[test]
fn native_expressions_3_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 2, 10));
}

#[test]
fn native_expressions_4_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 3, 10));
}

#[test]
fn native_expressions_5_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 4, 10));
}

#[test]
fn native_expressions_6_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 5, 10));
}

#[test]
fn native_expressions_7_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 6, 10));
}

#[test]
fn native_expressions_8_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 7, 10));
}

#[test]
fn native_expressions_9_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 8, 10));
}

#[test]
fn native_expressions_10_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 9, 10));
}

#[test]
fn native_modes_1_of_2_do_what_javascript_does() {
    same_as_javascript(&part("modes", 0, 2));
}

#[test]
fn native_modes_2_of_2_do_what_javascript_does() {
    same_as_javascript(&part("modes", 1, 2));
}

#[test]
fn native_modules_1_of_4_do_what_javascript_does() {
    same_as_javascript(&part("modules", 0, 4));
}

#[test]
fn native_modules_2_of_4_do_what_javascript_does() {
    same_as_javascript(&part("modules", 1, 4));
}

#[test]
fn native_modules_3_of_4_do_what_javascript_does() {
    same_as_javascript(&part("modules", 2, 4));
}

#[test]
fn native_modules_4_of_4_do_what_javascript_does() {
    same_as_javascript(&part("modules", 3, 4));
}

#[test]
fn native_opaque_types_do_what_javascript_does() {
    same_as_javascript(&part("opaque_types", 0, 1));
}

#[test]
fn native_programs_1_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 0, 32));
}

#[test]
fn native_programs_2_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 1, 32));
}

#[test]
fn native_programs_3_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 2, 32));
}

#[test]
fn native_programs_4_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 3, 32));
}

#[test]
fn native_programs_5_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 4, 32));
}

#[test]
fn native_programs_6_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 5, 32));
}

#[test]
fn native_programs_7_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 6, 32));
}

#[test]
fn native_programs_8_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 7, 32));
}

#[test]
fn native_programs_9_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 8, 32));
}

#[test]
fn native_programs_10_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 9, 32));
}

#[test]
fn native_programs_11_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 10, 32));
}

#[test]
fn native_programs_12_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 11, 32));
}

#[test]
fn native_programs_13_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 12, 32));
}

#[test]
fn native_programs_14_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 13, 32));
}

#[test]
fn native_programs_15_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 14, 32));
}

#[test]
fn native_programs_16_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 15, 32));
}

#[test]
fn native_programs_17_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 16, 32));
}

#[test]
fn native_programs_18_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 17, 32));
}

#[test]
fn native_programs_19_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 18, 32));
}

#[test]
fn native_programs_20_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 19, 32));
}

#[test]
fn native_programs_21_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 20, 32));
}

#[test]
fn native_programs_22_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 21, 32));
}

#[test]
fn native_programs_23_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 22, 32));
}

#[test]
fn native_programs_24_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 23, 32));
}

#[test]
fn native_programs_25_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 24, 32));
}

#[test]
fn native_programs_26_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 25, 32));
}

#[test]
fn native_programs_27_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 26, 32));
}

#[test]
fn native_programs_28_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 27, 32));
}

#[test]
fn native_programs_29_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 28, 32));
}

#[test]
fn native_programs_30_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 29, 32));
}

#[test]
fn native_programs_31_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 30, 32));
}

#[test]
fn native_programs_32_of_32_do_what_javascript_does() {
    same_as_javascript(&part("programs", 31, 32));
}

#[test]
fn native_same_names_do_what_javascript_does() {
    same_as_javascript(&part("same_names", 0, 1));
}

#[test]
fn native_traits_1_of_3_do_what_javascript_does() {
    same_as_javascript(&part("traits", 0, 3));
}

#[test]
fn native_traits_2_of_3_do_what_javascript_does() {
    same_as_javascript(&part("traits", 1, 3));
}

#[test]
fn native_traits_3_of_3_do_what_javascript_does() {
    same_as_javascript(&part("traits", 2, 3));
}

#[test]
fn native_types_1_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 0, 8));
}

#[test]
fn native_types_2_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 1, 8));
}

#[test]
fn native_types_3_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 2, 8));
}

#[test]
fn native_types_4_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 3, 8));
}

#[test]
fn native_types_5_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 4, 8));
}

#[test]
fn native_types_6_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 5, 8));
}

#[test]
fn native_types_7_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 6, 8));
}

#[test]
fn native_types_8_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 7, 8));
}

/// Changes arrays 200,000 times each in variables that a closure or a clause of a handler shares,
/// and prints whether that took less than 10 seconds. Copying the array for each change takes
/// minutes.
const SHARED: &str = "import std/time (Clock, Duration)

effect Emit {
  fn item(n: usize) -> Unit
}

fn main() -> Unit does Clock, Console {
  let count: usize = 200000
  let start = Clock.now()
  let mut items: Array[usize] = []
  let add = fn(n: usize) { items = items.push(n) }
  for n in 0..count { add(n) }
  let change = fn(n: usize) { items[n] = n + 1 }
  for n in 0..count { change(n) }
  let mut others: Array[usize] = []
  handle { for n in 0..count { Emit.item(n) } } {
    Emit.item(n) => {
      others = others.push(n)
      resume(())
    }
  }
  assert(items.len() == count && items[count - 1] == count && others.len() == count)
  print_line((Clock.now().since(start) < Duration.seconds(10)).debug())
}
";

// [EXP-07]
#[test]
fn an_array_in_a_shared_variable_is_changed_in_place_on_the_native_target() {
    let place = same::package("native_shared_arrays", SHARED);
    let ran = same::run(&place, &["--target", "native"]);
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true\n", "{errors}");
}

/// Reads long inputs with the library, and prints which of them took longer than five seconds. Each one copied
/// all that was read so far at each step once, and took between 9 seconds and minutes for these.
const LONG: &str = "import std/core/stream (Stream)
import std/encoding (Value)
import std/encoding/json
import std/encoding/yaml
import std/time (Clock, Duration)
import std/web/page (View, p, route, text) as ui
import std/web/page/visit

fn is_soon(name: String, wanted: usize, work: fn() -> usize) -> Unit does Clock, Console {
  let start = Clock.elapsed()
  assert(work() == wanted)
  if Clock.elapsed() - start > Duration.seconds(5) { print_line(\"${name} took too long\") }
}

fn many(count: i32) -> Unit does View {
  for _ in 0..count { text(\"a\"); p { text(\"b\") } }
}

fn main() {
  let count: usize = 40000
  let names = (0..count).to_array().map(fn(n) \"\\\"k${n}\\\": ${n}\")
  let fields = fn(value: Value) match value {
    Object(fields) => fields.len()
    _ => 0
  }

  let text = \"{${names.join(\",\")}}\"
  is_soon(\"json\", count, fn() json.parse(text).map(fields).unwrap_or(0))
  let text = names.join(\"\\n\")
  is_soon(\"yaml\", count, fn() yaml.parse(text).map(fields).unwrap_or(0))

  let part: Array[u8] = Array.repeat(97, 20)
  is_soon(\"a line in many parts\", count * 20) {
    let parts = Stream.from_items(Array.repeat(part, count))
    let lines = parts.lines(most_bytes: 1000000).to_array().unwrap_or([])
    lines.map(fn(line) line.byte_len()).sum()
  }

  is_soon(\"a page\", count * 4 - 1) {
    with visit.without_calls
    visit.open([route(\"/\", fn() many(40000))]).text().byte_len()
  }
}
";

// [EXP-07]
#[test]
fn long_inputs_are_read_without_copying_what_was_read_before() {
    let place = same::package("native_long_inputs", LONG);
    for target in ["native", "browser"] {
        let ran = same::run(&place, &["--target", target]);
        let errors = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "{target}: {errors}");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "", "{target}");
    }
}

/// The same for what only native programs have.
const LONG_NATIVE: &str = "import std/database (Query, sql)
import std/system/args (Arguments, Program, Stop)
import std/time (Clock, Duration)

type Input = { tag: Array[String], files: Array[String] } deriving (Arguments)

fn main() {
  let start = Clock.elapsed()
  let count: usize = 20000
  let given = Array.repeat([\"--tag\", \"a\", \"b\"], count).flatten()
  let read: Result[Input, Stop] = args.parse(Program.new(\"tool\").positional(.files), given)
  assert(read.map(fn(input) (input.tag.len(), input.files.len())) == Ok((count, count)))
  print_line(\"${Clock.elapsed() - start < Duration.seconds(5)}\")

  let start = Clock.elapsed()
  let none: Array[i32] = []
  let conditions = Array.repeat(sql\"a not in (${Query.list(none)})\", 5000)
  let query = conditions.fold(sql\"\", fn(all, one) sql\"${all} and ${one}\")
  assert(query.text().ends_with(\"a not in (null)\"))
  print_line(\"${Clock.elapsed() - start < Duration.seconds(5)}\")
}
";

// [EXP-07]
#[test]
fn long_arguments_and_queries_are_read_without_copying_what_was_read_before() {
    let place = same::package("native_long_arguments", LONG_NATIVE);
    let ran = same::run(&place, &["--target", "native"]);
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "true\ntrue\n",
        "{errors}"
    );
}
