//! Waiting file and console input handlers with the real runtime.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::sleep;
use std::time::Duration as Time;

use super::browser;
use super::deadline::TARGETS;
use super::general::run_with_input;
use crate::files::folder;

fn write_program(name: &str, source: &str) -> PathBuf {
    let folder = folder::empty(name);
    fs::write(folder.join("src/main.ast"), source).unwrap();
    folder
}

fn run_in(folder: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .current_dir(folder)
        .output()
        .unwrap()
}

const LARGE_READ: &str = r#"import std/async with Async
import std/system/files with FileError, Files
import std/time with Clock, Duration

fn main() -> Unit does Async, Clock, Console, Files, Fail[FileError] {
  async.scope(fn(scope) {
    scope.spawn(fn() {
      let mut tick = 0
      while tick < 15 {
        Async.sleep(Duration.millis(20))
        tick = tick + 1
        Console.print_line("tick ${tick}")
      }
    })
    scope.spawn(fn() {
      let text = files.read_text("book.txt")?
      Console.print_line("read ${text.byte_len()}")
    })
  })?
}
"#;

// [PRG-13], [EFF-20], [EFF-21]
#[test]
fn a_task_keeps_printing_while_another_reads_a_large_file() {
    let folder = folder::empty("system_files_waiting_large_read");
    let size = 30 * 1024 * 1024;
    fs::write(folder.join("book.txt"), vec![b'a'; size]).unwrap();
    fs::write(folder.join("src/main.ast"), LARGE_READ).unwrap();
    let output = run_in(&folder);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    let read = format!("read {size}");
    let at = lines.iter().position(|line| *line == read).unwrap();
    assert!(at > 0, "{stdout}");
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.starts_with("tick "))
            .count(),
        15
    );
    for tick in 1..=15 {
        assert!(lines.contains(&format!("tick {tick}").as_str()), "{stdout}");
    }
}

const WAITING_INPUT: &str = r#"import std/async with Async
import std/time with Clock, Duration

fn main() -> Unit does Async, Clock, Console {
  Console.print_line("ready")
  async.scope(fn(scope) {
    scope.spawn(fn() {
      let mut tick = 0
      while tick < 12 {
        Async.sleep(Duration.millis(20))
        tick = tick + 1
        Console.print_line("tick ${tick}")
      }
    })
    scope.spawn(fn() {
      match Console.read_line() {
        Some(line) => Console.print_line("line ${line}")
        None => Console.print_line("none")
      }
    })
  })
}
"#;

// [PRG-11], [EFF-20], [EFF-21]
#[test]
fn a_task_keeps_printing_while_another_waits_for_a_line() {
    let folder = write_program("system_console_waiting_line", WAITING_INPUT);
    for target in TARGETS {
        let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["run", "--target", target])
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut ready = String::new();
        out.read_line(&mut ready).unwrap();
        assert_eq!(ready, "ready\n");
        // Five ticks come while the other task waits for its line. Then the line comes.
        let mut ticks = String::new();
        loop {
            let mut line = String::new();
            assert!(out.read_line(&mut line).unwrap() > 0, "{ticks}");
            ticks.push_str(&line);
            if line == "tick 5\n" {
                break;
            }
        }
        let mut input = child.stdin.take().unwrap();
        input.write_all(b"hello\n").unwrap();
        drop(input);
        let mut rest = String::new();
        out.read_to_string(&mut rest).unwrap();
        let mut errors = String::new();
        child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut errors)
            .unwrap();
        let status = child.wait().unwrap();
        assert_eq!(errors, "");
        assert_eq!(status.code(), Some(0));
        let stdout = format!("{ready}{ticks}{rest}");
        let lines: Vec<&str> = stdout.lines().collect();
        let line_at = lines.iter().position(|line| *line == "line hello").unwrap();
        let before = lines[..line_at]
            .iter()
            .filter(|line| line.starts_with("tick "))
            .count();
        assert!(before >= 5, "{stdout}");
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.starts_with("tick "))
                .count(),
            12
        );
    }
}

const END_WITH_INPUT: &str = r#"import std/async with Async
import std/time with Clock, Duration

fn main() -> Unit does Async, Clock, Console {
  let result = async.timeout(Duration.millis(30), fn() Console.read_line())
  Console.print_line("${result == None}")
}
"#;

// [PRG-05], [PRG-11], [EFF-46]
#[test]
fn the_program_ends_when_main_ends_while_input_is_still_awaited() {
    let folder = write_program("system_console_waiting_end", END_WITH_INPUT);
    for target in TARGETS {
        let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["run", "--target", target])
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = None;
        for _ in 0..750 {
            if let Some(status) = child.try_wait().unwrap() {
                output = Some(status);
                break;
            }
            sleep(Time::from_millis(20));
        }
        let status = output.unwrap_or_else(|| {
            drop(child.kill());
            panic!("the program waited for input after main ended")
        });
        let mut stdout = String::new();
        child
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut stdout)
            .unwrap();
        let mut stderr = String::new();
        child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut stderr)
            .unwrap();
        assert_eq!(stderr, "");
        assert_eq!(status.code(), Some(0));
        assert_eq!(stdout, "true\n");
    }
}

const TWO_WRITES: &str = r#"import std/async with Async
import std/system/files with FileError, Files

fn main() -> Unit does Async, Console, Files, Fail[FileError] {
  let first = "A".repeat(200000)
  let second = "B".repeat(250000)
  async.scope(fn(scope) {
    scope.spawn(fn() {
      Files.open("one.txt", Write)?.write_text(first)?
    })
    scope.spawn(fn() {
      Files.open("two.txt", Write)?.write_text(second)?
    })
  })?
  let one = files.read_text("one.txt")?
  let two = files.read_text("two.txt")?
  Console.print_line("${one == first} ${two == second} ${one.byte_len()} ${two.byte_len()}")
}
"#;

// [PRG-13], [EFF-21], [PRG-05]
#[test]
fn two_tasks_write_two_files_and_both_are_whole() {
    let folder = write_program("system_files_waiting_two_writes", TWO_WRITES);
    let expected = "true true 200000 250000\n";
    let ran = run_in(&folder);
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), expected);
}

const FILE_SYSTEM: &str = include_str!("../file_system.ast");

fn wait_file_system(folder: &Path) -> Output {
    let source = format!("import std/async with Async\n{FILE_SYSTEM}").replace(
        "fn main() -> Unit does Console, Files, Fail[FileError] {",
        "fn main() -> Unit does Async, Console, Files, Fail[FileError] {",
    );
    fs::write(folder.join("src/main.ast"), source).unwrap();
    run_in(folder)
}

// [PRG-13], [EFF-26]
#[test]
fn the_existing_file_program_behaves_the_same_with_both_handlers() {
    let blocking = folder::empty("system_files_waiting_existing_blocking");
    let waiting = folder::empty("system_files_waiting_existing_waiting");
    fs::write(blocking.join("src/main.ast"), FILE_SYSTEM).unwrap();
    let sync = run_in(&blocking);
    let waited = wait_file_system(&waiting);
    assert_eq!(
        String::from_utf8(sync.stdout.clone()).unwrap(),
        String::from_utf8(waited.stdout.clone()).unwrap()
    );
    assert_eq!(
        String::from_utf8(sync.stderr.clone()).unwrap(),
        "panic: the file was closed\n  src/main.ast:89 in main\n"
    );
    // The other program has one more import.
    assert_eq!(
        String::from_utf8(waited.stderr.clone()).unwrap(),
        "panic: the file was closed\n  src/main.ast:90 in main\n"
    );
    assert_eq!(sync.status.code(), waited.status.code());
    assert_eq!(waited.status.code(), Some(101));
    assert!(
        String::from_utf8(waited.stdout)
            .unwrap()
            .contains("cannot open `src/main.ast`: it exists already")
    );
}

const ASKED: &str = r#"fn main() -> Unit does Console {
  Console.print("Lines: ")
  while let Some(line) = Console.read_line() {
    if line == "stop" { break }
    Console.print_line("[${line}]")
  }
  Console.print("rest: ${Console.read_all().byte_len()} ")
  Console.print_line("${Console.read_line() == None} ${Console.read_all() == ""}")
  Console.print("end")
}
"#;

fn waiting_asked() -> String {
    format!("import std/async with Async\n\n{ASKED}").replace(
        "fn main() -> Unit does Console {",
        "fn main() -> Unit does Async, Console {",
    )
}

// [PRG-11], [EFF-26]
#[test]
fn the_existing_console_program_behaves_the_same_with_both_handlers() {
    let sync_folder = write_program("system_console_waiting_existing_sync", ASKED);
    let wait_folder = write_program("system_console_waiting_existing_wait", &waiting_asked());
    let cases: [(&[u8], &str); 3] = [
        (
            b"a\r\nb\n\n\xFFc\nstop\nmore\nlast",
            "Lines: [a]\n[b]\n[]\n[\u{FFFD}c]\nrest: 9 true true\nend",
        ),
        (
            b"no line end",
            "Lines: [no line end]\nrest: 0 true true\nend",
        ),
        (b"", "Lines: rest: 0 true true\nend"),
    ];
    for (input, expected) in cases {
        for folder in [&sync_folder, &wait_folder] {
            let output = run_with_input(folder, input);
            assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
            assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
        }
    }
}

// [PRG-11]
#[test]
fn a_line_keeps_the_sign_that_some_files_begin_with() {
    let sync_folder = write_program("system_console_mark_sync", ASKED);
    let wait_folder = write_program("system_console_mark_wait", &waiting_asked());
    for folder in [&sync_folder, &wait_folder] {
        let output = run_with_input(folder, "\u{FEFF}a\n\u{FEFF}b\nstop\n".as_bytes());
        let printed = "Lines: [\u{FEFF}a]\n[\u{FEFF}b]\nrest: 0 true true\nend";
        assert_eq!(String::from_utf8(output.stdout).unwrap(), printed);
    }
}

const BROWSER: &str = r#"import std/async with Async
import std/time with Duration

fn main() -> Unit does Async, Console {
  let line = Console.read_line()
  let rest = Console.read_all()
  Console.print_line("${line == None} ${rest == ""}")
}
"#;

// [PRG-11], [EFF-20]
#[test]
fn there_is_no_console_input_in_a_browser() {
    let folder = write_program("system_waiting_browser", BROWSER);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser"])
        .current_dir(&folder)
        .output()
        .unwrap();
    assert!(built.status.success());
    let js = fs::read_to_string(folder.join("dist/main.js")).unwrap();
    let wrapper = format!(
        "const logs = [];\nconst errors = [];\nconst saved = globalThis.process;\n\
         globalThis.process = undefined;\nconsole.log = (line) => logs.push(line);\n\
         console.error = (line) => errors.push(line);\n{js}\n\
         {}\n",
        browser::capture(1)
    );
    let file = folder.join("dist/browser.mjs");
    fs::write(&file, wrapper).unwrap();
    let ran = Command::new("node").arg(&file).output().unwrap();
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "true true::");
}

const CANCEL_FILE: &str = r#"import std/async with Async
import std/system/files with FileError, Files
import std/time with Clock, Duration

fn main() -> Unit does Async, Clock, Console, Files, Fail[FileError] {
  Console.print_line("start")
  let result = async.timeout(Duration.millis(30), fn() {
    let _ = Files.read_text("/dev/stdin")?
    Console.print_line("read")
  })?
  Console.print_line("${result == None}")
}
"#;

// [PRG-13], [EFF-36], [PRG-05]
#[test]
fn a_task_that_waits_for_a_file_is_cancelled_at_once() {
    let folder = write_program("system_files_waiting_cancel", CANCEL_FILE);
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .current_dir(&folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Nobody ever writes into the pipe, so only a cancelled task can end the program.
    let input = child.stdin.take().unwrap();
    let ran = child.wait_with_output().unwrap();
    drop(input);
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "start\ntrue\n");
    assert_eq!(ran.status.code(), Some(0));
}

const CANCELLED_INPUT: &str = r#"import std/async with Async
import std/time with Duration

fn main() -> Unit does Async, Console {
  print_line("${async.timeout(Duration.millis(30), fn() Console.read_line()) == None}")
  print_line(Console.read_line().unwrap_or("nothing"))
  print_line(Console.read_all())
}
"#;

// [PRG-11], [EFF-36]
#[test]
fn a_line_that_comes_after_a_cancelled_wait_is_for_the_next_one() {
    let folder = write_program("system_console_waiting_cancel", CANCELLED_INPUT);
    for target in TARGETS {
        let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["run", "--target", target])
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut first = String::new();
        out.read_line(&mut first).unwrap();
        assert_eq!(first, "true\n", "{target}");
        let mut input = child.stdin.take().unwrap();
        input.write_all(b"one\ntwo\nthree").unwrap();
        drop(input);
        let mut rest = String::new();
        out.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "one\ntwo\nthree\n", "{target}");
        assert!(child.wait().unwrap().success());
    }
}

const CHECKED: &str = r#"import std/async with Async
import std/system/files with FileError, Files
import std/time with Clock, Duration

fn take_turns() -> Unit does Async, Files, Console, Fail[FileError] {
  let first = Files.open("lock", ReadWrite)?
  first.lock(Alone)?
  with scope = async.scope
  scope.spawn(fn() {
    let second = Files.open("lock", ReadWrite)?
    print_line("the second waits")
    second.lock(Alone)?
    print_line("the second has it")
    second.close()
  })
  Async.sleep(Duration.millis(200))
  print_line("the first lets go")
  first.close()
}

fn look() -> Unit does Async, Files, Console, Fail[FileError] {
  Files.create_folder("in")?
  let changes = Files.watch("in")
  with scope = async.scope
  scope.spawn(fn() {
    let found = changes.next()?.unwrap_or([])
    print_line("${found.len()} change")
  })
  Async.sleep(Duration.millis(200))
  Files.write_text("in/a.txt", "a")?
}

fn main() -> Unit does Async, Clock, Console, Files, Fail[FileError] {
  with files.checked(fn(_) Ok(()))
  let result = async.timeout(Duration.seconds(20), fn() {
    take_turns()?
    look()?
  })?
  print_line("${result.is_some()}")
}
"#;

// While one task waited for the lock or a change, no other task could use any file.
// [PRG-13], [EFF-33]
#[test]
fn a_task_that_waits_with_a_checked_file_keeps_no_other_waiting() {
    let folder = write_program("system_files_waiting_checked", CHECKED);
    let ran = run_in(&folder);
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(ran.stdout).unwrap(),
        "the second waits\nthe first lets go\nthe second has it\n1 change\ntrue\n"
    );
}

/// Writes a long text and gives up after a while, and then a short one to the same file, as a service does whose
/// client goes away while it saves. Then the same with a copy, which stops between two of its files.
const GIVEN_UP: &str = r#"import std/async with Async
import std/system/files with Files
import std/time with Duration, duration

fn main() {
  let long = "old ".repeat(5000000)
  let mut given_up = 0
  let mut wrong = 0

  for wait in 1..=10 {
    let done = async.timeout(Duration.millis(wait * 12)) { Files.write_text("note.txt", long)? }?
    if done == None { given_up += 1 }
    Files.write_text("note.txt", "new")?
    Async.sleep(duration"60ms")
    if Files.read_text("note.txt")? != "new" { wrong += 1 }
  }

  let left = Files.list(".")?.filter(fn(name) name.starts_with(".asterion"))
  print_line("${given_up > 0} ${wrong} ${left.len()}")

  let part = "x".repeat(1000000)
  Files.create_folder("from")?
  for n in 0..100 { Files.write_text("from/${n}.txt", part)? }
  let copied = async.timeout(duration"5ms") { Files.copy_folder("from", "to")? }?
  let before = Files.list("to").unwrap_or([]).len()
  Async.sleep(duration"100ms")
  let after = Files.list("to").unwrap_or([]).len()
  print_line("${copied == None} ${before < 100} ${after == before}")
}
"#;

// [PRG-13], [EFF-46]
#[test]
fn a_change_of_a_file_that_was_given_up_does_not_come_later() {
    let folder = write_program("files_given_up", GIVEN_UP);
    let output = run_in(&folder);
    let problems = String::from_utf8_lossy(&output.stderr);
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "true 0 0\ntrue true true\n", "{problems}");
}
