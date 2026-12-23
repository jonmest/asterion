//! What a program does whose log nobody reads.

use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::files::folder;

/// Writes more than a pipe holds, waits until its standard input ends, and writes once more.
const TALKATIVE: &str = r#"import std/observe/log with Field

fn main() {
  with log.to_standard_error
  for number in 0..5000 { log.info("line", fields: [Field.new("number", number)]) }
  print_line("goes on")
  let _ = Console.read_all()
  log.info("again")
}
"#;

fn started(name: &str, errors: Stdio) -> Child {
    let folder = folder::empty(name);
    folder::write(&folder.join("src/main.ast"), TALKATIVE);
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

// [PRG-172]
#[test]
fn a_program_goes_on_while_nobody_reads_its_log() {
    let (mut reader, writer) = io::pipe().unwrap();
    let mut program = started("logs_unread", writer.into());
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
    assert!(
        note.starts_with("nobody read the standard error for a while: "),
        "{note}"
    );
    assert!(last.contains("\"message\":\"again\""), "{last}");
    let lost = note.split(' ').rev().nth(3).unwrap();
    assert_eq!(
        lines.len() - 2 + lost.parse::<usize>().unwrap(),
        5000,
        "{note}"
    );
}

// [PRG-172], [PRG-11]
#[test]
fn a_program_goes_on_without_a_reader_and_with_a_full_disk() {
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    let program = started("logs_closed", writer.into());
    assert_eq!(ended(program), "goes on\n");
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let program = started("logs_full", full.into());
    assert_eq!(ended(program), "goes on\n");
}
