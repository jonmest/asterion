//! Programs with many declarations in one file, which take as long for each of them as small ones do.

use std::fmt::Write as _;
use std::process::Command;
use std::time::Duration;

use crate::files::folder;

/// How much larger the second program is.
const TIMES: usize = 6;

/// The time that the processor works to check a program, the shortest of a few. Other programs on the
/// machine do not count.
fn time_of(name: &str, text: &str) -> Duration {
    let file = folder::empty(name).join("main.ast");
    folder::write(&file, text);
    let times = (0..3).map(|_| {
        let timed = "TIMEFORMAT=%3U; time \"$0\" check \"$1\"";
        let output = Command::new("bash")
            .args(["-c", timed, env!("CARGO_BIN_EXE_asterion")])
            .arg(&file)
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
fn assert_grows_with_the_text(name: &str, program_of: fn(usize) -> String, count: usize) {
    let small = time_of(name, &program_of(count));
    let large = time_of(name, &program_of(count * TIMES));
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
    assert_grows_with_the_text("many_tests", tests, 300);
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
    assert_grows_with_the_text("many_types", types, 300);
}
