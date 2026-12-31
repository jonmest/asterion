//! `asterion test`.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::files::folder;
use crate::program;

/// The exit code, and what was printed as results and as messages.
struct Outcome {
    code: Option<i32>,
    results: String,
    messages: String,
}

fn test(path: &Path) -> Outcome {
    let output = program::asterion(&["test", path.to_str().unwrap()]);
    Outcome {
        code: output.status.code(),
        results: String::from_utf8(output.stdout).unwrap(),
        messages: String::from_utf8(output.stderr).unwrap(),
    }
}

// [MOD-01]
#[test]
fn modules_are_named_after_their_place_in_src() {
    let folder = folder::empty("test_modules");
    fs::create_dir(folder.join("src/shop")).unwrap();
    let price = "pub fn total(price: i32) -> i32 { price * 2 }\n";
    let main = "import shop/price\n\ntest \"total\" { assert(price.total(2) == 4) }\n";
    fs::write(folder.join("src/shop/price.ast"), price).unwrap();
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let outcome = test(&folder);
    assert_eq!(outcome.messages, "");
    assert_eq!(outcome.results, "ok main: total\n1 of 1 tests passed\n");
    assert_eq!(outcome.code, Some(0));
}

#[test]
fn a_failing_test_fails_the_command() {
    let file = folder::empty("test_failing").join("a.ast");
    fs::write(&file, "test \"a\" { assert(false) }\ntest \"b\" {}\n").unwrap();
    let outcome = test(&file);
    assert_eq!(
        outcome.results,
        "failed a: a: an assertion failed\n  \
         a.ast:1: assert(false)\n  \
         a.ast:1 in test \"a\"\n\
         ok a: b\n\
         1 of 2 tests passed\n"
    );
    assert_eq!(outcome.code, Some(1));
}

// [MOD-22]
#[test]
fn only_the_tests_with_a_text_in_their_module_or_name_run() {
    let folder = folder::empty("test_only");
    let cart = "test \"is empty\" {}\ntest \"adds\" {}\n";
    fs::write(folder.join("src/cart.ast"), cart).unwrap();
    fs::write(folder.join("src/order.ast"), "test \"is empty\" {}\n").unwrap();
    let folder = folder.to_str().unwrap();
    for target in ["native", "browser"] {
        let only = |text, code| {
            let command = ["test", folder, "--target", target, "--only", text];
            let output = program::asterion(&command);
            assert_eq!(output.status.code(), Some(code), "{target}: {text}");
            let results = String::from_utf8(output.stdout).unwrap();
            (results, String::from_utf8(output.stderr).unwrap())
        };
        let (results, messages) = only("empty", 0);
        let expected = "ok cart: is empty\nok order: is empty\n2 of 2 tests passed\n";
        assert_eq!((results.as_str(), messages.as_str()), (expected, ""));
        let (results, _) = only("cart: ", 0);
        assert_eq!(
            results,
            "ok cart: is empty\nok cart: adds\n2 of 2 tests passed\n"
        );
        let (results, messages) = only("order: adds", 1);
        assert_eq!(results, "");
        assert_eq!(
            messages,
            "no test has `order: adds` in its name or in the name of its module\n"
        );
    }
}

// [MOD-25]
#[test]
fn a_seed_gives_other_cases_and_the_same_ones_again() {
    let file = folder::empty("test_seed").join("a.ast");
    let source = "import std/testing (any, random_cases)\n\n\
                  test \"a\" { random_cases(100) { let numbers: Array[u64] = any(); \
                  assert(numbers.len() < 9 || numbers[7] % 2 == 0) } }\n";
    fs::write(&file, source).unwrap();
    let path = file.to_str().unwrap();
    let results = |target: &str, seed: &[&str]| {
        let command = [&["test", path, "--target", target], seed].concat();
        let output = program::asterion(&command);
        assert_eq!(output.status.code(), Some(1));
        String::from_utf8(output.stdout).unwrap()
    };
    let usual = results("native", &[]);
    assert!(
        usual.contains("    [0, 0, 0, 0, 0, 0, 0, 1, 0]\n"),
        "{usual}"
    );
    assert!(usual.contains("  seed 0: case "), "{usual}");
    assert_eq!(results("native", &["--seed", "0"]), usual);
    let other = results("native", &["--seed", "18446744073709551615"]);
    assert!(
        other.contains("  seed 18446744073709551615: case "),
        "{other}"
    );
    assert_eq!(
        results("browser", &["--seed", "18446744073709551615"]),
        other
    );
}

// [MOD-22], [MOD-44]
#[test]
fn a_test_says_how_many_cases_counted_if_they_are_few() {
    let file = folder::empty("test_remarks").join("a.ast");
    let source = "import std/testing (assume, every_case, one_of, random_cases, remark)\n\n\
                  test \"few\" { random_cases(10) { assume(one_of(0..=99) + one_of(0..=99) == 0) } }\n\
                  test \"few of all\" { every_case { assume(one_of(0..=99) == 0) } }\n\
                  test \"enough\" { every_case { assume(one_of(0..=99) < 10) } }\n\
                  test \"says\" { remark(\"one\"); remark(\"two\") }\n\
                  test \"fails\" { remark(\"one\"); panic(\"no\") }\n";
    fs::write(&file, source).unwrap();
    let path = file.to_str().unwrap();
    for target in ["native", "browser"] {
        let output = program::asterion(&["test", path, "--target", target]);
        let results = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<_> = results.lines().collect();
        let few = lines[1].strip_suffix(" of 100 cases counted; `assume` was false in the others");
        assert!(
            few.is_some_and(|few| few.starts_with("  only ")),
            "{results}"
        );
        assert_eq!(
            [
                lines[0], lines[2], lines[3], lines[4], lines[5], lines[6], lines[7], lines[8]
            ],
            [
                "ok a: few",
                "ok a: few of all",
                "  only 1 of 100 cases counted; `assume` was false in the others",
                "ok a: enough",
                "ok a: says",
                "  one",
                "  two",
                "failed a: fails: no",
            ]
        );
    }
}

// [ARC-22]
#[test]
fn results_have_colors_only_when_asked_for() {
    let file = folder::empty("test_colors").join("a.ast");
    fs::write(&file, "test \"a\" { assert(1 == 2) }\ntest \"b\" {}\n").unwrap();
    let path = file.to_str().unwrap();
    for target in ["browser", "native"] {
        let results = |color: &str| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
            command.args(["test", path, "--target", target, "--color", color]);
            String::from_utf8(command.output().unwrap().stdout).unwrap()
        };
        assert!(!results("auto").contains('\u{1b}'), "a pipe has no colors");
        let expected = "\u{1b}[1;31mfailed\u{1b}[0m a: a: an assertion failed\n  \
                        a.ast:1: assert(1 == 2)\n\
                        \u{1b}[38;5;33m    left:  1\u{1b}[0m\n\
                        \u{1b}[38;5;166m    right: 2\u{1b}[0m\n  \
                        a.ast:1 in test \"a\"\n\
                        \u{1b}[38;5;33mok\u{1b}[0m a: b\n\
                        1 of 2 tests passed\n";
        assert_eq!(results("always"), expected, "{target}");
    }
}

#[test]
fn endless_recursion_is_a_panic() {
    let file = folder::empty("test_recursion").join("a.ast");
    let source = "fn f(x: i32) -> i32 { 1 + f(x) }\n\ntest \"a\" { let _ = f(1) }\n";
    fs::write(&file, source).unwrap();
    let outcome = test(&file);
    let message = "failed a: a: the program ran out of stack: too many calls are inside each \
                   other, as when a function calls itself without end\n  \
                   a.ast:1 in a.f\n  \
                   ... the same call many more times\n  \
                   a.ast:3 in test \"a\"\n\
                   0 of 1 tests passed\n";
    assert_eq!(program::without_times(&outcome.results), message);
}

// [PRG-04], [PRG-05]
#[test]
fn a_panic_in_a_value_ends_the_tests() {
    let file = folder::empty("test_value_panic").join("a.ast");
    let program = "let bad: i32 = 1 / (1 - 1)\n\ntest \"a\" { assert(bad == 0) }\n";
    fs::write(&file, program).unwrap();
    let outcome = test(&file);
    assert_eq!(
        outcome.messages,
        "panic: division by zero\n  a.ast:1 in a.bad\n"
    );
    assert_eq!((outcome.results.as_str(), outcome.code), ("", Some(101)));
}

#[test]
fn nothing_runs_if_there_is_an_error() {
    let file = folder::empty("test_error").join("a.ast");
    fs::write(&file, "test \"a\" { let x: Bool = 1 }\n").unwrap();
    let outcome = test(&file);
    assert!(outcome.messages.contains("TYP-"), "{}", outcome.messages);
    assert_eq!((outcome.results.as_str(), outcome.code), ("", Some(1)));
}

#[test]
fn missing_files_are_reported() {
    let outcome = test(Path::new("no/such/folder"));
    assert!(outcome.messages.starts_with("no/such/folder: "));
    assert_eq!(outcome.code, Some(1));

    let outcome = test(&folder::empty("test_nothing"));
    assert!(outcome.messages.contains("there are no `.ast` files"));
    assert_eq!(outcome.code, Some(1));
}

// [EXP-07]
#[test]
fn a_warning_about_a_copy_is_printed_once_and_not_for_each_test() {
    let folder = folder::empty("test_copy_warning");
    let main = "fn grow(n: i32) -> Array[Array[i32]] {
  let mut out: Array[i32] = [0]
  let mut all: Array[Array[i32]] = []
  for i in 0..n {
    out = out.set(0, i)
    all = all.push(out)
  }
  all
}

test \"first\" { assert(grow(2).len() == 2) }

test \"second\" { assert(grow(3).len() == 3) }
";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let outcome = test(&folder);
    assert_eq!(
        outcome.messages.matches("warning[EXP-07]").count(),
        1,
        "{}",
        outcome.messages
    );
    assert!(
        outcome
            .messages
            .contains("each step of this loop copies `out`")
    );
    assert_eq!(
        outcome.results,
        "ok main: first\nok main: second\n2 of 2 tests passed\n"
    );
    assert_eq!(outcome.code, Some(0));
}
