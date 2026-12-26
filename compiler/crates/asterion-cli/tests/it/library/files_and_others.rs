//! Files that other programs and other tasks use at the same time: watches, locks, and pipes.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::commands::{self, Outcome};
use crate::files::folder;

/// A built program and an empty folder in which it runs.
fn built(name: &str, main: &str) -> (PathBuf, PathBuf) {
    let folder = commands::package(name, main);
    let executable = commands::built(&folder, name);
    let place = folder.join("place");
    folder::create(&place);
    (executable, place)
}

fn run(executable: &Path, place: &Path, arguments: &[&str]) -> Outcome {
    let mut command = Command::new(executable);
    let output = command.args(arguments).current_dir(place).output();
    commands::outcome(&output.unwrap())
}

// [PRG-112], [EXP-19]
#[test]
fn a_task_sees_what_another_one_changes_and_can_be_cancelled() {
    let main = "import std/async with Async
import std/system/files with FileError, Files
import std/time with Duration

fn main() -> Unit does Async, Console, Files, Fail[FileError] {
  Files.create_folder(\"in\")?
  let nothing = async.timeout(Duration.millis(60)) {
    for changes in Files.watch(\"in\")? { print_line(changes.debug()) }
  }?
  print_line((nothing == None).debug())

  let changes = Files.watch(\"in\")
  with scope = async.scope
  scope.spawn {
    for changes in changes? {
      for change in changes { print_line(\"${change.kind.debug()} ${change.path}\") }
      if changes.any(fn(change) change.path == \"in/last\") { break }
    }
  }
  scope.spawn {
    Files.create_folder(\"in/a/b\")?
    Files.write_text(\"in/a/b/1\", \"1\")?
    Async.sleep(Duration.millis(200))
    // The folder is watched since it was found.
    for number in 0..5 { Files.write_text(\"in/a/b/2\", \"${number}\")? }
    Files.remove(\"in/a/b/1\")?
    Async.sleep(Duration.millis(200))
    Files.write_text(\"in/last\", \"\")?
  }
}
";
    let (executable, place) = built("watching", main);
    let ran = run(&executable, &place, &[]);
    assert_eq!(ran.errors, "");
    // How many changes come at once depends on how busy the machine is, and with it whether the saves of
    // `2` are one change or several. What each path went through does not.
    let of = |path: &str| {
        let lines = ran.output.lines();
        let kinds = lines.filter_map(|line| line.strip_suffix(path)?.strip_suffix(' '));
        let mut kinds: Vec<&str> = kinds.collect();
        kinds.dedup();
        kinds.join(", ")
    };
    assert_eq!(ran.output.lines().next(), Some("true"));
    assert_eq!(of("in/a"), "Created");
    assert_eq!(of("in/a/b"), "Created");
    assert_eq!(of("in/a/b/1"), "Created, Removed");
    let saved = of("in/a/b/2");
    assert!(
        ["Created", "Created, Changed"].contains(&saved.as_str()),
        "{saved}"
    );
    assert_eq!(ran.output.lines().last(), Some("Created in/last"));
}

/// Takes the lock and holds it until its input ends, or says what `locked_now` gives, or waits for
/// the lock for a short time, or for as long as it takes.
const LOCKING: &str = "import std/async with Async
import std/system/env with Env\nimport std/system/files with FileError, Files
import std/time with Duration

fn main() -> Unit does Async, Console, Env, Files, Fail[FileError] {
  match Env.arguments() {
    [\"hold\"] => Files.locked(\"lock\") {
      print_line(\"holds\")
      let _ = Console.read_line()
    }?
    [\"try\"] => print_line(Files.locked_now(\"lock\", fn() 1)?.debug())
    [\"short\"] => {
      let waited = async.timeout(Duration.millis(60)) { Files.locked(\"lock\", fn() 1)? }?
      print_line(waited.debug())
    }
    _ => print_line(Files.locked(\"lock\", fn() \"got it\")?)
  }
}
";

fn holding(executable: &Path, place: &Path) -> Child {
    let mut child = Command::new(executable)
        .arg("hold")
        .current_dir(place)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    output.read_line(&mut line).unwrap();
    assert_eq!(line, "holds\n");
    child
}

// [PRG-111]
#[test]
fn a_lock_holds_back_other_programs_until_its_program_ends_in_any_way() {
    let (executable, place) = built("locking", LOCKING);
    let mut first = holding(&executable, &place);
    assert_eq!(run(&executable, &place, &["try"]).output, "None\n");
    assert_eq!(run(&executable, &place, &["short"]).output, "None\n");
    // The program is ended without a chance to let go of anything.
    first.kill().unwrap();
    first.wait().unwrap();
    assert_eq!(run(&executable, &place, &["try"]).output, "Some(1)\n");

    let mut second = holding(&executable, &place);
    let waiting = Command::new(&executable)
        .arg("wait")
        .current_dir(&place)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    second.stdin.take().unwrap().write_all(b"\n").unwrap();
    assert!(second.wait().unwrap().success());
    let output = waiting.wait_with_output().unwrap();
    assert_eq!(commands::outcome(&output).output, "got it\n");
}

// [PRG-13], [PRG-53]
#[test]
fn a_named_pipe_is_told_apart_and_holds_nobody_up() {
    let main = "import std/system/files with FileError, Files

fn main() -> Unit does Console, Files, Fail[FileError] {
  for entry in Files.walk(\"in\")? { print_line(\"${entry.path} ${entry.kind.debug()}\") }
  if let Err(error) = Files.read_text(\"in/pipe\") { print_line(error) }
  if let Err(error) = Files.append_text(\"in/pipe\", \"x\") { print_line(error) }
  if let Err(error) = Files.copy(\"in/pipe\", \"x\") { print_line(error) }
  print_line(Files.find(\"in/*\")?.debug())
  Files.copy_folder(\"in\", \"out\")?
  print_line(Files.list(\"out\")?.debug())
}
";
    let (executable, place) = built("pipe_in_folder", main);
    folder::create(&place.join("in"));
    folder::write(&place.join("in/a"), "a");
    let made = Command::new("mkfifo").arg(place.join("in/pipe")).status();
    assert!(made.unwrap().success());
    let ran = run(&executable, &place, &[]);
    assert_eq!(ran.errors, "");
    let why = "`in/pipe`: it is a named pipe, which waits for another program";
    let expected = format!(
        "in/a PlainFile\nin/pipe Pipe\ncannot open {why}\ncannot open {why}\ncannot copy {why}\n\
         [\"in/a\"]\n[\"a\"]\n"
    );
    assert_eq!(ran.output, expected);
}

// [PRG-13]
#[test]
fn small_pieces_of_a_saved_file_are_written_together() {
    let main = "import std/system/files with FileError, Files

fn calls() -> i64 does Files, Fail[FileError] {
  let mut count: i64 = 0
  for line in Files.lines(\"/proc/self/io\")? {
    if let Some(number) = line.strip_prefix(\"syscw: \") {
      count = i64.parse(number).unwrap_or(0)
    }
  }
  count
}

fn main() -> Unit does Console, Files, Fail[FileError] {
  let before = calls()?
  {
    with file = files.write(\"numbers\")?
    for number in 0..20000 { file.write_text(\"${number}\\n\")? }
  }
  let after = calls()?
  print_line((after - before < 20).debug())
  let mut sum = 0
  for line in Files.lines(\"numbers\")? { sum += i32.parse(line).unwrap_or(0) }
  print_line(sum)
}
";
    let (executable, place) = built("small_pieces", main);
    let ran = run(&executable, &place, &[]);
    assert_eq!(ran.errors, "");
    assert_eq!(ran.output, "true\n199990000\n");
}

/// Stops to wait for a line more often than there are threads for work that blocks, reads a file, and then a line.
const GIVES_UP: &str = "import std/async with Async
import std/system/files with Files
import std/time with Duration

fn main() {
  for _ in 0..600 {
    let _ = async.timeout(Duration.millis(1)) { Console.read_line() }
  }
  let read = async.timeout(Duration.seconds(5)) { Files.exists(\"asterion.toml\") }
  print_line(\"${read.is_some()}\")
  print_line(Console.read_line().unwrap_or(\"nothing\"))
  print_line(Console.read_line().unwrap_or(\"nothing\"))
}
";

// [PRG-11]
#[test]
fn a_line_that_nobody_waits_for_any_more_takes_no_thread_from_files() {
    let (executable, place) = built("gives_up", GIVES_UP);
    let mut child = Command::new(executable)
        .current_dir(place)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(output.next().unwrap().unwrap(), "true");
    // What comes later is for whoever waits then.
    child.stdin.take().unwrap().write_all(b"one\ntwo").unwrap();
    assert_eq!(output.next().unwrap().unwrap(), "one");
    assert_eq!(output.next().unwrap().unwrap(), "two");
    assert!(child.wait().unwrap().success());
}

/// Forty tasks print more than a pipe holds, and another one goes on meanwhile and says so on the standard error.
const MANY_PRINT: &str = "import std/async with Async
import std/system/files with Files
import std/time with Duration

fn main() {
  async.scope(fn(scope) {
    for number in 0..40 {
      scope.spawn {
        for line in 0..100 { print_line(\"${number} ${line} ${\"x\".repeat(line * 70)}\") }
      }
    }
    for _ in 0..5 { Async.sleep(Duration.millis(50)) }
    let found = Files.exists(\"none\")?
    Console.write_error(\"${found}\\n\")
  })?
}
";

// [PRG-11]
#[test]
fn tasks_that_print_for_a_reader_that_stopped_hold_up_no_others() {
    let (executable, place) = built("many_print", MANY_PRINT);
    let mut child = Command::new(executable)
        .current_dir(place)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Nobody reads the output before this comes.
    let errors = BufReader::new(child.stderr.take().unwrap()).lines().next();
    assert_eq!(errors.unwrap().unwrap(), "false");
    let mut next = vec![0; 40];
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        let words: Vec<&str> = line.split(' ').collect();
        let [number, count, rest] = words[..] else {
            panic!("{line}")
        };
        let (number, count): (usize, usize) = (number.parse().unwrap(), count.parse().unwrap());
        assert_eq!((next[number], count * 70), (count, rest.len()));
        next[number] += 1;
    }
    assert_eq!(next, [100; 40]);
    assert!(child.wait().unwrap().success());
}

/// Forty tasks write more to the standard error than its reader takes, and another one waits twenty times.
const MANY_ERRORS: &str = "import std/async with Async
import std/time with Duration

fn main() {
  async.scope(fn(scope) {
    for number in 0..40 {
      scope.spawn { for _ in 0..30 { Console.print_error(\"${number} ${\"x\".repeat(1000)}\") } }
    }
    for _ in 0..20 { Async.sleep(Duration.millis(10)) }
    print_line(\"waited\")
  })
}
";

// [PRG-11], [PRG-172]
#[test]
fn a_slow_reader_of_the_errors_is_no_clock_for_other_tasks() {
    let (executable, place) = built("many_errors", MANY_ERRORS);
    let mut child = Command::new(executable)
        .current_dir(place)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut errors = child.stderr.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let (parts, written) = thread::scope(|scope| {
        let waited = scope.spawn(move || output.next().unwrap().unwrap());
        let mut all = Vec::new();
        let mut parts = None;
        let mut part = [0; 4096];
        while let Ok(count @ 1..) = errors.read(&mut part) {
            all.extend_from_slice(&part[..count]);
            if waited.is_finished() {
                parts.get_or_insert(all.len() / 4096);
            } else {
                thread::sleep(Duration::from_millis(100));
            }
        }
        assert_eq!(waited.join().unwrap(), "waited");
        (parts.unwrap(), String::from_utf8(all).unwrap())
    });
    // The wait takes a fifth of a second. If each of its steps waited for the reader, it would take two.
    assert!(parts < 12, "{parts}");
    assert_eq!(written.lines().count(), 1200);
    assert!(child.wait().unwrap().success());
}
