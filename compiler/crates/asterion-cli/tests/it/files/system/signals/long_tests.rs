//! Tests that do not end (MOD-22): a line says which one still runs, and it fails after a while.
//! Needs the runtime library next to `asterion`: `just runtime`.

use crate::files::folder;
use crate::program;

/// Tests that never end: one that calculates, and one whose tasks go on for ever.
const TESTS: &str = r#"import std/async (Async, Channel)
import std/time (Duration)

fn round(count: i32) -> i32 {
  let mut n = count
  while n > 0 { n = n % 7 + 1 }
  n
}

test "calculates" { assert(round(1) == 0) }

test "polls" {
  async.simulated {
    async.scope(fn(scope) {
      let line: Channel[i32] = scope.channel(1)
      scope.spawn {
        while true { Async.sleep(Duration.seconds(1)) }
      }
      let _ = line.receive()
    })
  }
}

test "ends" { assert(true) }
"#;

/// A test that fails, and does not end for a simpler case.
const PROPERTY: &str = r#"import std/testing (any, random_cases)

test "is small" {
  random_cases(100) {
    let number: i32 = any()
    let mut left = number
    while left == 7 { left = left * 1 }
    assert(number < 7)
  }
}
"#;

/// A test whose third case does not end.
const CASES: &str = r#"import std/testing (every_case, one_of)

test "all end" {
  every_case {
    let number = one_of(1..=9)
    while number == 3 {}
  }
}
"#;

/// The results and the errors of the tests with a limit of two seconds.
fn results(target: &str) -> (String, String) {
    results_of("long_tests", target, TESTS)
}

/// The same for these tests, in a folder with this name.
fn results_of(name: &str, target: &str, tests: &str) -> (String, String) {
    let folder = folder::empty(&format!("{name}_{target}"));
    folder::write(&folder.join("src/main.ast"), tests);
    let path = folder.to_str().unwrap();
    let output = program::asterion(&["test", "--time-limit", "2", "--target", target, path]);
    assert!(!output.status.success());
    let results = String::from_utf8(output.stdout).unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    (program::without_times(&results), errors)
}

// [MOD-22]
#[test]
fn a_test_that_does_not_end_fails_with_what_it_does() {
    let (results, errors) = results("native");
    assert_eq!(
        errors,
        "still running: main: calculates (0s)\nstill running: main: polls (0s)\n"
    );
    let calls = "    src/main.ast:13 in a function in test \"polls\"\n    \
                 src/main.ast:12 in test \"polls\"\n";
    let polls = "failed main: polls: it did not end within 2 seconds\n  \
                 the body of `async.simulated` waits to receive from channel 1\n    \
                 src/main.ast:19 in a function in test \"polls\"\n";
    assert!(results.contains(&format!("{polls}{calls}")), "{results}");
    assert!(results.contains("  task 1 "), "{results}");
    assert!(
        results
            .contains("failed main: calculates: it did not end within 2 seconds\n  src/main.ast:"),
        "{results}"
    );
    assert!(
        results.contains(" in main.round\n") || results.contains(" in round\n"),
        "{results}"
    );
    assert!(
        results.ends_with("ok main: ends\n1 of 3 tests passed\n"),
        "{results}"
    );
}

// [MOD-25]
#[test]
fn a_case_that_failed_is_shown_when_the_search_for_a_simpler_one_does_not_end() {
    for target in ["native", "browser"] {
        let (results, _) = results_of("long_property", target, PROPERTY);
        let found = "\n  \
                     while it looked for a simpler case than this one:\n  \
                     a case of `random_cases` fails with these values:\n    \
                     9\n  \
                     an assertion failed\n  \
                     src/main.ast:8: assert(number < 7)\n    \
                     left:  9\n    \
                     right: 7\n";
        assert!(
            results.contains("failed main: is small: it did not end within 2 seconds"),
            "{results}"
        );
        assert!(results.contains(found), "{results}");
    }
}

// [MOD-22], [MOD-43]
#[test]
fn a_case_that_does_not_end_is_named() {
    for target in ["native", "browser"] {
        let (results, _) = results_of("long_case", target, CASES);
        let found = "\n  while it ran case 3 of `every_case`\n";
        assert!(results.contains(found), "{results}");
    }
}

// [MOD-22]
#[test]
fn a_test_for_the_browser_that_does_not_end_ends_the_run() {
    let (results, errors) = results("browser");
    assert_eq!(errors, "still running: main: calculates (0s)\n");
    assert_eq!(
        results,
        "failed main: calculates: it did not end within 2 seconds, and the tests after it did not \
         run\n"
    );
}
