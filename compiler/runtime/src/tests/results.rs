//! Runs the tests of a program one after the other, and writes their results. The output is that of
//! the JavaScript target: a line for each test, and then the count.

use std::env;
use std::time::{Duration, Instant};

use asterion_runtime_panics::console;
use asterion_runtime_panics::failure;
use asterion_runtime_values::text;

use crate::load::Image;
use crate::tests::running::{Ended, Limit, Test};

/// Runs all tests and gives back the exit code.
pub(crate) fn run(image: &Image) -> i32 {
    failure::run_tests();
    let header = image.header;
    let colors = Colors {
        is_on: env::var_os("ASTERION_COLORS").is_some(),
    };
    let limit = Limit::given();
    let mut passed = 0;
    for test in 0..header.test_count {
        let entry = header.tests + test * 24;
        let module = text::string(word(image, entry));
        let name = text::string(word(image, entry + 8));
        let function = word(image, entry + 16);
        let start = Instant::now();
        let full_name = format!("{module}: {name}");
        let test = Test {
            name: &full_name,
            function,
        };
        let ended = test.run(limit);
        let time = time_of(start.elapsed());
        match ended {
            Ended::Passed(remarks) => {
                let ok = colors.paint(BLUE, "ok");
                say(&format!("{ok} {full_name}{time}{remarks}"));
                passed += 1;
            }
            Ended::Failed(message) => say(&format!(
                "{} {full_name}{time}: {}",
                colors.paint(RED, "failed"),
                colors.message(&message)
            )),
        }
    }
    say(&format!("{passed} of {} tests passed", header.test_count));
    i32::from(passed != header.test_count)
}

/// A word of the table of tests, or the end of the program if the image is broken.
fn word(image: &Image, place: u64) -> u64 {
    match image.word(place) {
        Ok(word) => word,
        Err(problem) => {
            console::print_error_line(format!("error: {problem}").as_bytes());
            failure::end(70)
        }
    }
}

/// Writes a line of the results. If nobody can read them, no more tests run (PRG-11).
fn say(line: &str) {
    if let Err(lost) = console::print(format!("{line}\n").as_bytes()) {
        failure::end_without_output(lost);
    }
}

/// How long a test took, in seconds, if it is slow (MOD-22).
fn time_of(time: Duration) -> String {
    if time < SLOW {
        return String::new();
    }
    format!(" ({:.1}s)", time.as_secs_f64())
}

/// Colors for the result of a test, if `asterion` asks for them: blue for what only the left value
/// has and orange for the right one, as in the messages of the compiler.
struct Colors {
    is_on: bool,
}

/// From when on the result of a test says how long it took.
const SLOW: Duration = Duration::from_secs(1);

const RED: &str = "1;31";
const BLUE: &str = "38;5;33";
const ORANGE: &str = "38;5;166";

impl Colors {
    fn paint(&self, code: &str, text: &str) -> String {
        if self.is_on {
            format!("\u{1b}[{code}m{text}\u{1b}[0m")
        } else {
            text.to_owned()
        }
    }

    /// The message of a test that failed, whose values have a sign or a name before them.
    fn message(&self, message: &str) -> String {
        let lines = message.split('\n').map(|line| {
            let starts = |starts: [&str; 2]| starts.iter().any(|start| line.starts_with(start));
            if starts(["    - ", "    left: "]) {
                self.paint(BLUE, line)
            } else if starts(["    + ", "    right: "]) {
                self.paint(ORANGE, line)
            } else {
                line.to_owned()
            }
        });
        lines.collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod times {
    use std::time::Duration;

    use super::time_of;

    // [MOD-22]
    #[test]
    fn only_a_slow_test_says_how_long_it_took() {
        assert_eq!(time_of(Duration::from_millis(999)), "");
        assert_eq!(time_of(Duration::from_millis(1000)), " (1.0s)");
        assert_eq!(time_of(Duration::from_millis(61_440)), " (61.4s)");
    }
}
