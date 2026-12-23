//! How a native program ends before `main` does: because somebody asks for it, or because what it
//! writes is lost (PRG-05, PRG-11). Pending `defer` expressions run in both cases.
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::thread::{available_parallelism, sleep};
use std::time::Duration;

use super::inspect::{built, send};
use crate::files::folder;

/// Waits for a program that has to end soon.
fn ended(program: &mut Child) -> ExitStatus {
    for _ in 0..4000 {
        if let Some(status) = program.try_wait().unwrap() {
            return status;
        }
        sleep(Duration::from_millis(5));
    }
    program.kill().unwrap();
    program.wait().unwrap();
    panic!("the program did not end");
}

/// A program that has written its first line, which is `start`.
struct Started {
    program: Child,
    output: BufReader<ChildStdout>,
}

fn started(executable: &Path) -> Started {
    let mut program = Command::new(executable)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(program.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    assert_eq!(line, "start\n");
    Started { program, output }
}

impl Started {
    /// Sends the signal, waits for the end, and gives back what else the program wrote.
    fn stopped_by(mut self, name: &str, number: i32) -> String {
        // The program is most likely in its last line by now.
        sleep(Duration::from_millis(50));
        send(&self.program, name);
        let status = ended(&mut self.program);
        assert_eq!(status.signal(), Some(number), "{name}: {status}");
        let mut rest = String::new();
        self.output.read_to_string(&mut rest).unwrap();
        rest
    }
}

/// A program that writes `start`, and then does what the lines say, with pending code.
fn that_does(name: &str, lines: &str) -> PathBuf {
    let source = format!(
        "import std/async with Async\nimport std/clock with Duration\n\
         import std/console with StandardError\n\n\
         fn main() -> Unit does Async, Console, StandardError {{\n  \
         defer print_line(\"cleaned up\")\n  print_line(\"start\")\n{lines}\n  \
         print_line(\"end\")\n}}\n"
    );
    built(name, &source)
}

// [PRG-05]
#[test]
fn a_main_without_a_scope_runs_its_deferred_code_when_it_is_asked_to_stop() {
    let sleeps = that_does("ends_sleeps", "  Async.sleep(Duration.seconds(100))");
    for (name, number) in [("INT", 2), ("TERM", 15), ("HUP", 1)] {
        assert_eq!(started(&sleeps).stopped_by(name, number), "cleaned up\n");
    }
    let reads = that_does("ends_reads", "  let _ = Console.read_line()");
    assert_eq!(started(&reads).stopped_by("TERM", 15), "cleaned up\n");
    let between = "  while true { async.scope(fn(_) { Async.sleep(Duration.millis(1)) }) }";
    let between = that_does("ends_between", between);
    assert_eq!(started(&between).stopped_by("TERM", 15), "cleaned up\n");
    let writes = that_does(
        "ends_writes",
        "  while true { StandardError.print_line(\"\") }",
    );
    assert_eq!(started(&writes).stopped_by("TERM", 15), "cleaned up\n");
}

// [PRG-05]
#[test]
fn deferred_code_of_main_runs_to_its_end_once() {
    let source = r#"import std/async with Async
import std/clock with Duration

fn main() -> Unit does Async, Console {
  defer print_line("last")
  let _ = attempt {
    defer {
      print_line("start")
      Async.sleep(Duration.millis(300))
      async.scope(fn(scope) { scope.start { Async.sleep(Duration.millis(10)) } })
      print_line("first")
    }
    Fail.raise("leave")
  }
  print_line("never")
}
"#;
    let program = built("ends_in_defer", source);
    assert_eq!(started(&program).stopped_by("TERM", 15), "first\nlast\n");
}

// [PRG-05]
#[test]
fn a_program_that_only_calculates_ends_without_its_deferred_code() {
    let calculates = "  let mut n = 1\n  while n > 0 { n = n % 7 + 1 }";
    let main = that_does("ends_calculates", calculates);
    assert_eq!(started(&main).stopped_by("TERM", 15), "");
    let in_task = "  async.scope(fn(scope) {\n    scope.start {\n      let mut n = 1\n      \
                   while n > 0 { n = n % 7 + 1 }\n    }\n  })";
    let task = that_does("ends_calculates_in_task", in_task);
    assert_eq!(started(&task).stopped_by("INT", 2), "");
}

/// The signal of a program that writes into a pipe that nobody reads.
const SIGPIPE: i32 = 13;

/// Writes numbers for ever.
const COUNT: &str = "let mut n = 0\n  while true { print_line(n); n = n + 1 }";

/// A program whose `main` has pending code that writes a file, and then does what the lines say.
fn endless(name: &str, lines: &str) -> PathBuf {
    let source = format!(
        "import std/async with Async\nimport std/files with Files\n\n\
         fn main() -> Unit does Async, Console, Files {{\n  \
         defer {{ let _ = Files.save_text(\"cleaned\", \"up\") }}\n  {lines}\n}}\n"
    );
    built(name, &source)
}

// [PRG-11]
#[test]
fn a_program_ends_silently_when_nobody_reads_its_output() {
    let in_task = format!("async.scope(fn(scope) {{ scope.start {{ {COUNT} }} }})");
    for (name, lines) in [("ends_pipe", COUNT), ("ends_pipe_in_task", &in_task)] {
        let executable = endless(name, lines);
        let work = executable.parent().unwrap();
        let mut program = Command::new(&executable)
            .current_dir(work)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(program.stdout.take().unwrap());
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        assert_eq!(line, "0\n");
        drop(output);
        let status = ended(&mut program);
        assert_eq!(status.signal(), Some(SIGPIPE), "{status}");
        let mut errors = String::new();
        let mut stderr = program.stderr.take().unwrap();
        stderr.read_to_string(&mut errors).unwrap();
        assert_eq!(errors, "");
        assert_eq!(fs::read_to_string(work.join("cleaned")).unwrap(), "up");
    }
}

/// Runs a program in a folder with a full disk as its standard output, and gives back its errors.
fn on_a_full_disk(folder: &Path, command: &[&str]) -> String {
    let output = Command::new("sh")
        .args(["-c", "exec \"$@\" > /dev/full", "sh"])
        .args(command)
        .current_dir(folder)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    String::from_utf8(output.stderr).unwrap()
}

// [PRG-11]
#[test]
fn output_that_a_full_disk_loses_is_an_error() {
    let lost = "error: cannot write to the standard output: no space left on device\n";
    let executable = endless("ends_full", COUNT);
    let work = executable.parent().unwrap();
    let errors = on_a_full_disk(work, &[executable.to_str().unwrap()]);
    assert_eq!(errors, lost);
    assert_eq!(fs::read_to_string(work.join("cleaned")).unwrap(), "up");
    // Text without a line end is written when the program ends.
    let source = "fn main() -> Unit does Console { print(\"no line end\") }\n";
    let late = built("ends_full_late", source);
    let errors = on_a_full_disk(work, &[late.to_str().unwrap()]);
    assert_eq!(errors, lost);
}

// [PRG-11], [MOD-22]
#[test]
fn results_of_tests_that_nobody_reads_end_the_run() {
    let folder = folder::empty("ends_results");
    let tests = (0..200).map(|number| format!("test \"{number}\" {{ assert(true) }}\n"));
    let tests: Vec<_> = tests.collect();
    folder::write(&folder.join("src/main.ast"), &tests.concat());
    let mut program = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["test", folder.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(program.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    assert_eq!(line, "ok main: 0\n");
    drop(output);
    ended(&mut program);
    let mut errors = String::new();
    let mut stderr = program.stderr.take().unwrap();
    stderr.read_to_string(&mut errors).unwrap();
    assert_eq!(errors, "");
    let errors = on_a_full_disk(&folder, &[env!("CARGO_BIN_EXE_asterion"), "test", "."]);
    assert_eq!(
        errors,
        "error: cannot write to the standard output: no space left on device\n"
    );
}

// [EXP-48]
#[test]
fn a_crash_does_not_write_the_reserved_memory() {
    let source = r#"import std/async with Async
import std/files with FileError, Files

fn main() -> Unit does Async, Console, Files, Fail[FileError] {
  async.scope(fn(scope) {
    scope.start { print("") }
    print_line(Files.read_text("/proc/self/smaps")?)
  })?
}
"#;
    let output = Command::new(built("ends_reserved", source))
        .output()
        .unwrap();
    let maps = String::from_utf8(output.stdout).unwrap();
    // The kibibytes that the system would write after a crash: `dd` means that it leaves them out.
    let (mut size, mut written) = (0, 0);
    for line in maps.lines() {
        if let Some(rest) = line.strip_prefix("Size:") {
            size = rest.trim().trim_end_matches(" kB").parse::<u64>().unwrap();
        }
        if let Some(flags) = line.strip_prefix("VmFlags:")
            && !flags.split_whitespace().any(|flag| flag == "dd")
        {
            written += size;
        }
    }
    assert!(written > 0, "{maps}");
    assert!(
        written < 256 << 10,
        "{written} kB are written after a crash"
    );
}

// [EFF-32]
#[test]
fn tasks_that_calculate_run_at_the_same_time_while_the_body_waits() {
    let source = r"import std/async with Async, Task
import std/clock with Clock, Time

type Span = { start: Time, end: Time }

fn work(seed: u32) -> Span does Clock {
  let start = Clock.now()
  let mut n = seed
  for _ in 0..40000000 { n = (n * 31 + 7) % 1000003 }
  let end = if n < 2000000 { Clock.now() } else { start }
  Span { start: start, end: end }
}

fn overlap(count: u32) -> Bool does Async, Clock {
  async.scope(fn(scope) {
    let mut tasks: Array[Task[Span]] = []
    for seed in 0..count { tasks = tasks.push(scope.spawn { work(seed) }) }
    let times = tasks.map(fn(task) task.wait())
    times.all(fn(one) times.all(fn(other) one.start < other.end))
  })
}

fn main() -> Unit does Async, Clock, Console {
  for count in [2, 4] { print_line(overlap(count)) }
}
";
    if available_parallelism().map_or(1, usize::from) < 5 {
        return;
    }
    let output = Command::new(built("ends_two_tasks", source))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true\ntrue\n");
}
