//! Runs the program.

use std::process::{Command, Output};

pub(crate) fn asterion(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(arguments)
        .output()
        .unwrap()
}

/// The results of tests without how long the slow ones took (MOD-22), which is not the same twice.
pub(crate) fn without_times(results: &str) -> String {
    let lines = results.lines().map(|line| {
        let is_result = ["ok ", "failed "].iter().any(|word| line.starts_with(word));
        // The time comes last, or before why the test failed.
        let ends = [line.find("s): "), line.strip_suffix("s)").map(str::len)];
        let end = ends.into_iter().flatten().next().filter(|_| is_result);
        let parts = end.and_then(|end| line.split_at_checked(end));
        let parts = parts.and_then(|(before, after)| {
            let (name, time) = before.rsplit_once(" (")?;
            time.parse::<f64>().ok()?;
            Some(format!("{name}{}\n", after.strip_prefix("s)")?))
        });
        parts.unwrap_or_else(|| format!("{line}\n"))
    });
    lines.collect()
}

// [MOD-22]
#[test]
fn only_the_times_of_tests_are_left_out() {
    let results = "ok a: b (1.2s)\nfailed a: c (d) (10.0s): it (2.0s)\n  left: (1.0s)\nok a: (e)\n";
    let expected = "ok a: b\nfailed a: c (d): it (2.0s)\n  left: (1.0s)\nok a: (e)\n";
    assert_eq!(without_times(results), expected);
}
