//! Our programs in `benchmarks/`, so that they do not rot when the language changes: each is built and
//! runs once with a tiny size. How fast they are is measured by `just bench` and by no test.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::commands;
use crate::files::folder;

/// How many tests share the programs.
const PARTS: usize = 8;

/// The modules whose functions are all in `benchmarks/sweep`, and the word that a case begins with.
const SWEPT: [(&str, &str); 18] = [
    ("std/core/array", "array"),
    ("std/core/char", "char"),
    ("std/core/compare", "compare"),
    ("std/core/decimal/number", "decimal"),
    ("std/core/float", "float"),
    ("std/core/integer", "integer"),
    ("std/core/iter", "iter"),
    ("std/core/list", "list"),
    ("std/core/map", "map"),
    ("std/core/numeric", "numeric"),
    ("std/core/option", "option"),
    ("std/core/queue", "queue"),
    ("std/core/range", "range"),
    ("std/core/result", "result"),
    ("std/core/set", "set"),
    ("std/core/sorted_map", "sorted_map"),
    ("std/core/sorted_set", "sorted_set"),
    ("std/core/string", "string"),
];

/// A line of `programs.txt`.
struct Program {
    place: String,
    tiny: String,
    result: String,
}

fn benchmarks() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../benchmarks")
}

fn text(path: &Path) -> String {
    String::from_utf8(folder::read(path)).unwrap()
}

/// The files of ours in a folder of `benchmarks/`: the name of each, and its text.
fn sources(place: &str) -> Vec<(String, String)> {
    let entries = fs::read_dir(benchmarks().join(place)).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    let ours = paths.filter(|path| path.extension().is_some_and(|end| end == "ast"));
    let named = ours.map(|path| {
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        (name, text(&path))
    });
    named.collect()
}

fn programs() -> Vec<Program> {
    let text = text(&benchmarks().join("programs.txt"));
    let lines = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let programs = lines.map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [place, _, tiny, result, ..] = fields[..] else {
            panic!("`{line}` has too few fields");
        };
        let [place, tiny, result] = [place, tiny, result].map(str::to_owned);
        Program {
            place,
            tiny,
            result,
        }
    });
    programs.collect()
}

/// Writes a program into a package as `just bench` does, and builds it.
fn built(name: &str, place: &str) -> PathBuf {
    let package = commands::package(name, "");
    for (file, text) in [sources("shared"), sources(place)].concat() {
        let file = if file == "ours.ast" {
            "main.ast"
        } else {
            &file
        };
        folder::write(&package.join("src").join(file), &text);
    }
    commands::built(&package, name)
}

/// Runs every eighth program, beginning with the one at `part`.
fn programs_give_what_the_list_says(part: usize) {
    let mut count = 0;
    for program in programs().iter().skip(part).step_by(PARTS) {
        let name = format!("bench_{}", program.place.replace(['/', '-'], "_"));
        let mut command = Command::new(built(&name, &program.place));
        let ran = commands::outcome(&command.args([&program.tiny, "0"]).output().unwrap());
        assert_eq!(ran.code, Some(0), "{}: {}", program.place, ran.errors);
        // A line has the time and the result.
        let result = ran.output.trim_end().split_once(' ').map(|(_, it)| it);
        assert_eq!(result, Some(&*program.result), "{}", program.place);
        count += 1;
    }
    assert!(count > 5);
}

/// The functions that everybody can call: those of the module, and those that its traits give.
fn public_functions(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut is_in_trait = false;
    for line in text.lines() {
        if line.starts_with("pub") && line.contains(" trait ") {
            is_in_trait = true;
        } else if line == "}" {
            is_in_trait = false;
        }
        let function = line.strip_prefix("pub fn ").or_else(|| {
            let of_trait = line.strip_prefix("  fn ").filter(|_| is_in_trait);
            of_trait.filter(|rest| !rest.starts_with('_'))
        });
        found.extend(function.and_then(|rest| rest.split(['(', '[']).next()));
    }
    found
}

// [TYP-30]
#[test]
fn the_sweep_has_a_case_for_every_function_of_the_basic_types() {
    let cases: String = sources("sweep").into_iter().map(|(_, text)| text).collect();
    let library: Vec<_> = asterion_compile::library().collect();
    let mut missing = Vec::new();
    for (module, word) in SWEPT {
        let (_, text) = library.iter().find(|(path, _)| *path == module).unwrap();
        let functions = public_functions(text);
        assert!(!functions.is_empty(), "{module}");
        for function in functions {
            // More words after the name say which case of the function it is.
            let begin = format!("\"{word}.{function}");
            if ["\"", " "]
                .iter()
                .all(|end| !cases.contains(&format!("{begin}{end}")))
            {
                missing.push(format!("{word}.{function}"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "write a case in benchmarks/sweep for: {missing:?}"
    );
}

// [TYP-30]
#[test]
fn every_case_of_the_sweep_runs() {
    let mut command = Command::new(built("bench_sweep", "sweep"));
    let ran = commands::outcome(&command.arg("100").output().unwrap());
    assert_eq!(ran.code, Some(0), "{}", ran.errors);
    assert!(ran.output.lines().count() > 300, "{}", ran.output);
}

// [CMD-05]
#[test]
fn the_other_programs_of_the_benchmarks_compile() {
    for place in ["around/hello", "services/web"] {
        built(&format!("bench_{}", place.replace('/', "_")), place);
    }
}

// [CMD-05]
#[test]
fn the_programs_of_the_benchmarks_do_the_same_work_1_of_8() {
    programs_give_what_the_list_says(0);
}

// [CMD-05]
#[test]
fn the_programs_of_the_benchmarks_do_the_same_work_2_of_8() {
    programs_give_what_the_list_says(1);
}

// [CMD-05]
#[test]
fn the_programs_of_the_benchmarks_do_the_same_work_3_of_8() {
    programs_give_what_the_list_says(2);
}

// [CMD-05]
#[test]
fn the_programs_of_the_benchmarks_do_the_same_work_4_of_8() {
    programs_give_what_the_list_says(3);
}

// [CMD-05]
#[test]
fn the_programs_of_the_benchmarks_do_the_same_work_5_of_8() {
    programs_give_what_the_list_says(4);
}

// [CMD-05]
#[test]
fn the_programs_of_the_benchmarks_do_the_same_work_6_of_8() {
    programs_give_what_the_list_says(5);
}

// [CMD-05]
#[test]
fn the_programs_of_the_benchmarks_do_the_same_work_7_of_8() {
    programs_give_what_the_list_says(6);
}

// [CMD-05]
#[test]
fn the_programs_of_the_benchmarks_do_the_same_work_8_of_8() {
    programs_give_what_the_list_says(7);
}
