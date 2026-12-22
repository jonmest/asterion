//! Waiting file and console input handlers with the real runtime.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::sleep;
use std::time::Duration as Time;

use super::browser;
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

fn run_with_input(folder: &Path, input: &[u8]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    command.arg("run").current_dir(folder);
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut running = command.stderr(Stdio::piped()).spawn().unwrap();
    running.stdin.take().unwrap().write_all(input).unwrap();
    running.wait_with_output().unwrap()
}

fn build_and_run_node(folder: &Path) -> Output {
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("build")
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    Command::new("node")
        .arg("dist/main.js")
        .current_dir(folder)
        .output()
        .unwrap()
}

const LARGE_READ: &str = r#"import std/async with Async
import std/clock with Clock, Duration
import std/console with Console
import std/files with FileError, Files

fn main() -> Unit does Async, Clock, Console, Files, Fail[FileError] {
  async.scope(fn(scope) {
    scope.start(fn() {
      let mut tick = 0
      while tick < 15 {
        Async.sleep(Duration.millis(20))
        tick = tick + 1
        Console.print_line("tick ${tick}")
      }
    })
    scope.start(fn() {
      let text = files.read_text("book.txt")
      Console.print_line("read ${text.byte_len()}")
    })
  })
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
import std/clock with Clock, Duration
import std/console with Console

fn main() -> Unit does Async, Clock, Console {
  Console.print_line("ready")
  async.scope(fn(scope) {
    scope.start(fn() {
      let mut tick = 0
      while tick < 12 {
        Async.sleep(Duration.millis(20))
        tick = tick + 1
        Console.print_line("tick ${tick}")
      }
    })
    scope.start(fn() {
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
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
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

const END_WITH_INPUT: &str = r#"import std/async with Async
import std/clock with Clock, Duration
import std/console with Console

fn main() -> Unit does Async, Clock, Console {
  let result = async.timeout(Duration.millis(30), fn() Console.read_line())
  Console.print_line("${result == None}")
}
"#;

// [PRG-05], [PRG-11], [EFF-46]
#[test]
fn the_program_ends_when_main_ends_while_input_is_still_awaited() {
    let folder = write_program("system_console_waiting_end", END_WITH_INPUT);
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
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

const TWO_WRITES: &str = r#"import std/async with Async
import std/console with Console
import std/files with FileError, Files

fn main() -> Unit does Async, Console, Files, Fail[FileError] {
  let first = "A".repeat(200000)
  let second = "B".repeat(250000)
  async.scope(fn(scope) {
    scope.start(fn() {
      files.opened("one.txt", Write, fn(file) file.write_text(first))
    })
    scope.start(fn() {
      files.opened("two.txt", Write, fn(file) file.write_text(second))
    })
  })
  let one = files.read_text("one.txt")
  let two = files.read_text("two.txt")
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
    let built = build_and_run_node(&folder);
    assert_eq!(String::from_utf8(built.stderr).unwrap(), "");
    assert_eq!(built.status.code(), Some(0));
    assert_eq!(String::from_utf8(built.stdout).unwrap(), expected);
}

const FILE_SYSTEM: &str = include_str!("../file_system.ast");

fn wait_file_system(folder: &Path) -> Output {
    let source = FILE_SYSTEM
        .replacen(
            "import std/console with Console\n",
            "import std/async with Async\nimport std/console with Console\n",
            1,
        )
        .replace(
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
        "panic: the file was closed\n  src/main.ast:96 in main\n"
    );
    // The other program has one more import.
    assert_eq!(
        String::from_utf8(waited.stderr.clone()).unwrap(),
        "panic: the file was closed\n  src/main.ast:97 in main\n"
    );
    assert_eq!(sync.status.code(), waited.status.code());
    assert_eq!(waited.status.code(), Some(101));
    assert!(
        String::from_utf8(waited.stdout)
            .unwrap()
            .contains("`src/main.ast` exists already")
    );
}

const ASKED: &str = r#"import std/console with Console

fn main() -> Unit does Console {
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
    ASKED
        .replacen(
            "import std/console with Console\n",
            "import std/async with Async\nimport std/console with Console\n",
            1,
        )
        .replace(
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

const BROWSER: &str = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/files with FileError, Files

fn main() -> Unit does Async, Console, Files {
  let line = Console.read_line()
  let rest = Console.read_all()
  let problem = match try Files.open("x", Read) {
    Ok(_) => "opened"
    Err(error) => match error.problem {
      Other(message) => message
      _ => "other"
    }
  }
  Console.print_line("${line == None} ${rest == ""} ${problem}")
}
"#;

// [PRG-11], [PRG-13], [EFF-20]
#[test]
fn console_input_and_files_stay_as_they_are_in_a_browser() {
    let folder = write_program("system_waiting_browser", BROWSER);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("build")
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
    assert_eq!(
        String::from_utf8(ran.stdout).unwrap(),
        "true true there are no files here::"
    );
}

const CANCEL_FILE: &str = r#"import std/async with Async
import std/clock with Clock, Duration
import std/console with Console
import std/files with FileError, Files

fn main() -> Unit does Async, Clock, Console, Files, Fail[FileError] {
  Console.print_line("start")
  let result = async.timeout(Duration.millis(30), fn() {
    let file = Files.open("pipe", Read)
    Console.print_line("opened")
    Files.close(file)
  })
  Console.print_line("${result == None}")
}
"#;

// [PRG-13], [EFF-36], [PRG-05]
#[test]
fn cancelling_a_file_operation_lets_it_finish_and_then_stops_the_task() {
    let folder = write_program("system_files_waiting_cancel", CANCEL_FILE);
    let fifo = folder.join("pipe");
    let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(made.success());
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .current_dir(&folder)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    out.read_line(&mut first).unwrap();
    assert_eq!(first, "start\n");
    // The timeout of 30 ms is over long before this. Only a stopped task can end the program.
    sleep(Time::from_millis(1000));
    assert!(
        child.try_wait().unwrap().is_none(),
        "the task stopped before its file operation finished"
    );
    let mut writer = fs::OpenOptions::new().write(true).open(&fifo).unwrap();
    drop(writer.write_all(b"x"));
    drop(writer);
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
    assert_eq!(rest, "true\n");
}
