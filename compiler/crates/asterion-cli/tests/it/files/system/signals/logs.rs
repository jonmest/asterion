//! What a program does whose log nobody reads.

use std::fs::OpenOptions;
use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::files::folder;

/// Writes more than a pipe holds, waits until its standard input ends, and writes once more.
const TALKATIVE: &str = r#"import std/system/console
import std/observe/log (Field)

fn main() {
  with log.to_standard_error
  for number in 0..5000 { log.info("line", fields: [Field.new("number", number)]) }
  print_line("goes on")
  let _ = console.read_all()
  log.info("again")
}
"#;

/// Six tasks write an entry that a pipe has no room for beside another one. Meanwhile the program writes a
/// hundred that are below the level, and at the end it prints whether they waited, and whether an entry
/// took longer than the reader and the entries before it.
const CROWDED: &str = r#"import std/async (Async)
import std/observe/log (Field, Log)
import std/time (Clock, Duration, duration)

fn write_much() -> Duration does Log, Clock {
  let start = Clock.elapsed()
  log.info("much", fields: [Field.new("text", "x".repeat(60000))])
  Clock.elapsed() - start
}

fn main() {
  with log.to_standard_error
  let (waits, below) = async.scope(fn(scope) {
    let writing = [1, 2, 3, 4, 5, 6].map(fn(_) scope.spawn(write_much))
    Async.sleep(duration"100ms")
    let start = Clock.elapsed()
    for _ in 0..100 { log.debug("nobody sees this") }
    let below = Clock.elapsed() - start
    (writing.map(fn(task) task.wait()), below)
  })
  let longest = waits.max().unwrap_or(Duration.zero())
  print_line("below the level: ${below < duration"200ms"}")
  print_line("longest: ${longest > duration"300ms" && longest < duration"5s"}")
}
"#;

/// Writes an entry that is much longer than a pipe, and prints whether that held it for longer than the
/// second that it may wait. Then it waits until its standard input ends, and writes once more.
const LONG: &str = r#"import std/system/console
import std/observe/log (Field)
import std/time (Clock, duration)

fn main() {
  with log.to_standard_error
  let start = Clock.elapsed()
  log.info("much", fields: [Field.new("text", "x".repeat(400000))])
  print_line("${Clock.elapsed() - start < duration"4s"}")
  let _ = console.read_all()
  log.info("again")
}
"#;

fn started(name: &str, source: &str, errors: Stdio) -> Child {
    let folder = folder::empty(name);
    folder::write(&folder.join("src/main.ast"), source);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    Command::new(folder.join("dist/main"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(errors)
        .spawn()
        .unwrap()
}

/// Lets the program end, and gives what it printed.
fn ended(mut program: Child) -> String {
    drop(program.stdin.take());
    let mut printed = String::new();
    let mut output = program.stdout.take().unwrap();
    output.read_to_string(&mut printed).unwrap();
    assert!(program.wait().unwrap().success());
    printed
}

/// The message of a warning of the library itself, in a log that is JSON.
fn said_as_json(line: &str) -> &str {
    let entry = line.strip_suffix("\",\"fields\":{}}").expect(line);
    let (_, message) = entry
        .split_once("\"level\":\"warning\",\"message\":\"")
        .expect(line);
    message
}

// [PRG-172]
#[test]
fn a_program_goes_on_while_nobody_reads_its_log() {
    let (mut reader, writer) = io::pipe().unwrap();
    let mut program = started("logs_unread", TALKATIVE, writer.into());
    // The program says that it goes on, although nobody read anything so far.
    let mut first = [0; 8];
    let output = program.stdout.as_mut().unwrap();
    output.read_exact(&mut first).unwrap();
    assert_eq!(&first, b"goes on\n");
    let read = thread::spawn(move || {
        let mut text = String::new();
        reader.read_to_string(&mut text).unwrap();
        text
    });
    // The pipe is empty again after this.
    thread::sleep(Duration::from_millis(500));
    assert_eq!(ended(program), "");
    let text = read.join().unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let [.., note, last] = lines[..] else {
        panic!("{text}")
    };
    let note = said_as_json(note);
    assert!(
        note.starts_with("the standard error was not read for a while: "),
        "{note}"
    );
    assert!(last.contains("\"message\":\"again\""), "{last}");
    let missing = note.split(' ').rev().nth(3).unwrap();
    assert_eq!(
        lines.len() - 2 + missing.parse::<usize>().unwrap(),
        5000,
        "{note}"
    );
}

// [PRG-172]
#[test]
fn a_slow_reader_holds_a_long_entry_for_a_second_and_not_for_each_part_of_it() {
    let (mut reader, writer) = io::pipe().unwrap();
    let mut program = started("logs_slow", LONG, writer.into());
    let mut output = program.stdout.take().unwrap();
    let said = thread::spawn(move || {
        let mut first = [0; 5];
        output.read_exact(&mut first).unwrap();
        first
    });
    // There is room for one more part before each second is over.
    let mut text = Vec::new();
    let mut part = [0; 4096];
    while !said.is_finished() {
        let count = reader.read(&mut part).unwrap();
        text.extend_from_slice(&part[..count]);
        thread::sleep(Duration::from_millis(400));
    }
    assert_eq!(&said.join().unwrap(), b"true\n");
    let read = thread::spawn(move || {
        reader.read_to_end(&mut text).unwrap();
        String::from_utf8(text).unwrap()
    });
    // The pipe is empty again after this.
    thread::sleep(Duration::from_millis(500));
    drop(program.stdin.take());
    assert!(program.wait().unwrap().success());
    let text = read.join().unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let [cut, note, last] = lines[..] else {
        panic!("{} lines", lines.len())
    };
    assert!(cut.ends_with('x'), "{} bytes", cut.len());
    assert_eq!(
        said_as_json(note),
        "the standard error was not read for a while: 1 text is lost"
    );
    assert!(last.contains("\"message\":\"again\""), "{last}");
}

// [PRG-172], [EFF-33]
#[test]
fn an_entry_below_the_level_waits_for_no_reader() {
    let (mut reader, writer) = io::pipe().unwrap();
    let program = started("logs_crowded", CROWDED, writer.into());
    // Longer than the program needs to begin, and shorter than the second after which texts are lost.
    let read = thread::spawn(move || {
        let mut first = [0; 1];
        reader.read_exact(&mut first).unwrap();
        thread::sleep(Duration::from_millis(700));
        let mut text = String::new();
        reader.read_to_string(&mut text).unwrap();
        text
    });
    assert_eq!(ended(program), "below the level: true\nlongest: true\n");
    let text = read.join().unwrap();
    // The tasks stand in line, so no line has a part of another one, and none is lost.
    let lines = text.lines().map(str::len);
    assert_eq!(lines.filter(|length| *length > 60_000).count(), 6);
}

// [PRG-172], [PRG-11]
#[test]
fn a_program_goes_on_without_a_reader_and_with_a_full_disk() {
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    let program = started("logs_closed", TALKATIVE, writer.into());
    assert_eq!(ended(program), "goes on\n");
    let full = OpenOptions::new().write(true).open("/dev/full").unwrap();
    let program = started("logs_full", TALKATIVE, full.into());
    assert_eq!(ended(program), "goes on\n");
}
