//! The effects that the system handles.

use std::fs;
use std::process::Command;

use crate::files::folder;

const STARTED: &str = r#"import std/console.{Console}
import std/env.{Env, EnvError}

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

const TIMED: &str = r#"import std/clock.{Clock}
import std/console.{Console}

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
