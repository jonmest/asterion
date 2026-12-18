//! The effects that the system handles.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::files::folder;

const STARTED: &str = r#"import std/console with Console
import std/env with Env, EnvError

fn main() -> Unit does Console, Env, Fail[EnvError] {
  for argument in Env.args() { Console.print_line(argument) }
  Console.print_line(Env.var("ASTERION_TEST_NAME"))
  let missing = match try Env.var("ASTERION_TEST_MISSING") {
    Ok(_) => "is set"
    Err(error) => error.display()
  }
  Console.print_line(missing)
  Console.print_line(Env.var("ASTERION_TEST_MISSING"))
}
"#;

const TIMED: &str = r#"import std/clock with Clock
import std/console with Console

fn main() -> Unit does Clock, Console {
  let now = Clock.now().unix_millis()
  // Between the years 2020 and 2100.
  Console.print_line("${now > 1577836800000 && now < 4102444800000}")
}
"#;

// [PRG-14]
#[test]
fn a_program_reads_the_clock() {
    let folder = folder::empty("system_clock");
    fs::write(folder.join("src/main.ast"), TIMED).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    let output = command
        .args(["run", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true\n");
}

const DRAWN: &str = r#"import std/console with Console
import std/random with Random

fn main() -> Unit does Console, Random {
  let number = random.between(1, 6)
  let part = random.float()
  Console.print_line("${Random.bytes(70000).len()} ${Random.bytes(0).len()}")
  Console.print_line("${number >= 1 && number <= 6} ${part >= 0.0 && part < 1.0}")
  Console.print_line("${random.text(12, "ab").replace("a", "b")}")
  Console.print_line("${random.text(40, "0123456789") != random.text(40, "0123456789")}")
}
"#;

// [PRG-15]
#[test]
fn a_program_gets_random_values() {
    let folder = folder::empty("system_random");
    fs::write(folder.join("src/main.ast"), DRAWN).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    let output = command
        .args(["run", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    let printed = "70000 0\ntrue true\nbbbbbbbbbbbb\ntrue\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), printed);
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

/// Runs the program in `folder`, and gives it `input`.
fn run_with_input(folder: &Path, input: &[u8]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    command.args(["run", folder.to_str().unwrap()]);
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut running = command.stderr(Stdio::piped()).spawn().unwrap();
    running.stdin.take().unwrap().write_all(input).unwrap();
    running.wait_with_output().unwrap()
}

// [PRG-11]
#[test]
fn a_program_reads_its_input() {
    let folder = folder::empty("system_console");
    fs::write(folder.join("src/main.ast"), ASKED).unwrap();
    // The lines end in two ways, one is empty, and one is not UTF-8.
    let output = run_with_input(&folder, b"a\r\nb\n\n\xFFc\nstop\nmore\nlast");
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    let printed = "Lines: [a]\n[b]\n[]\n[\u{FFFD}c]\nrest: 9 true true\nend";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), printed);
    let output = run_with_input(&folder, b"no line end");
    let printed = "Lines: [no line end]\nrest: 0 true true\nend";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), printed);
    let output = run_with_input(&folder, b"");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Lines: rest: 0 true true\nend"
    );
}

// [PRG-12]
#[test]
fn a_program_gets_its_arguments_and_the_environment() {
    let folder = folder::empty("system_env");
    fs::write(folder.join("src/main.ast"), STARTED).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    command.args(["run", folder.to_str().unwrap(), "first", "--second", "a b"]);
    command.env("ASTERION_TEST_NAME", "Anna");
    command.env_remove("ASTERION_TEST_MISSING");
    let output = command.output().unwrap();
    let missing = "the environment variable `ASTERION_TEST_MISSING` is not set\n";
    let printed = format!("first\n--second\na b\nAnna\n{missing}");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), printed);
    let errors = format!("error: {missing}");
    assert_eq!(String::from_utf8(output.stderr).unwrap(), errors);
    assert_eq!(output.status.code(), Some(1));
}
