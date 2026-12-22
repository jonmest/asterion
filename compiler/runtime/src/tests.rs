//! Runs the tests of a program, each in a process of its own, so that a test that panics ends only
//! itself. The output is that of the JavaScript target: a line for each test, and then the count.

use std::env;
use std::io::{self, Write};

use asterion_runtime_panics::console;
use asterion_runtime_panics::failure;
use asterion_runtime_values::text;

use crate::load::Image;
use crate::stopping;

/// The exit code of a test that passed but left objects alive.
const OBJECTS_LEFT: i32 = failure::OBJECTS_LEFT;

/// Runs all tests and gives back the exit code.
pub(crate) fn run(image: &Image) -> i32 {
    failure::run_tests();
    let header = image.header;
    let colors = Colors {
        is_on: env::var_os("ASTERION_COLORS").is_some(),
    };
    let mut passed = 0;
    for test in 0..header.test_count {
        let entry = header.tests + test * 24;
        let module = text::string(image.word(entry));
        let name = text::string(image.word(entry + 8));
        let function = image.word(entry + 16);
        match run_one(function) {
            None => {
                println!("{} {module}: {name}", colors.paint(BLUE, "ok"));
                passed += 1;
            }
            Some(message) => println!(
                "{} {module}: {name}: {}",
                colors.paint(RED, "failed"),
                colors.message(&message)
            ),
        }
    }
    println!("{passed} of {} tests passed", header.test_count);
    io::stdout().flush().ok();
    i32::from(passed != header.test_count)
}

/// Colors for the result of a test, if `asterion` asks for them: blue for what only the left value
/// has and orange for the right one, as in the messages of the compiler.
struct Colors {
    is_on: bool,
}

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

/// Runs one test in a child process, and gives back the message of its failure.
fn run_one(function: u64) -> Option<String> {
    console::flush();
    let mut files = [0; 2];
    // SAFETY: `files` has room for the two descriptors that `pipe2` writes.
    if unsafe { libc::pipe2(files.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Some("cannot start the test".to_owned());
    }
    let [reading, writing] = files;
    // SAFETY: only this thread of the runtime library runs while tests run, so the child can go on
    // with a copy of it.
    let parent = unsafe { libc::getpid() };
    // SAFETY: as above.
    let child = unsafe { libc::fork() };
    if child == 0 {
        stopping::end_with(parent, libc::SIGKILL);
        close(reading);
        failure::report_to(writing);
        run_child(function, writing);
    }
    close(writing);
    let message = read_all(reading);
    close(reading);
    let status = wait(child);
    match status {
        Some(0) => None,
        Some(_) | None if !message.is_empty() => Some(message),
        Some(_) | None => Some("the test ended without a message".to_owned()),
    }
}

/// The child: runs the test, and checks that it left no object alive.
fn run_child(function: u64, report: i32) -> ! {
    let failed = failure::failed(Image::call(function));
    if let Some(message) = &failed {
        failure::write_all(report, format!("it failed with {message}").as_bytes());
    }
    if failure::checks_objects()
        && let Some(message) = failure::objects_left()
    {
        failure::write_all(report, message.as_bytes());
        failure::end(OBJECTS_LEFT);
    }
    failure::end(i32::from(failed.is_some()))
}

fn read_all(file: i32) -> String {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        // SAFETY: `buffer` is valid for its length, which is what `read` may write.
        let read = unsafe { libc::read(file, buffer.as_mut_ptr().cast(), buffer.len()) };
        let Ok(read) = usize::try_from(read) else {
            break;
        };
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(buffer.get(..read).unwrap_or_default());
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Waits for a child, and gives back its exit code.
fn wait(child: libc::pid_t) -> Option<i32> {
    let mut status = 0;
    // SAFETY: `status` is valid for `waitpid` to write.
    let waited = unsafe { libc::waitpid(child, &raw mut status, 0) };
    (waited == child && libc::WIFEXITED(status)).then(|| libc::WEXITSTATUS(status))
}

fn close(file: i32) {
    // SAFETY: closing a descriptor that this process opened and no longer uses.
    unsafe {
        libc::close(file);
    }
}
