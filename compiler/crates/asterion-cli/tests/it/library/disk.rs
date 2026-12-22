//! What commands do with a real terminal, and the zone of the machine.

use std::process::Command;

use crate::commands;

// [PRG-12], [PRG-33], [PRG-11]
#[test]
fn a_command_knows_its_zone_and_writes_its_progress_in_one_place() {
    let main = "import std/console with StandardError
import std/env with Env
import std/zone with ZoneError

fn main() -> Unit does Console, StandardError, Env, Fail[ZoneError] {
  StandardError.print(\"\\r40%\")
  StandardError.print(\"\\r80%\")
  StandardError.print_line(\"\")
  print_line(\"${Env.zone()} ${Console.is_terminal()}\")
}
";
    let folder = commands::package("zone_and_progress", main);
    let executable = commands::built(&folder, "zone_and_progress");
    let run = |zone: &str| {
        let output = Command::new(&executable).env("TZ", zone).output();
        commands::outcome(&output.unwrap())
    };
    let here = run(":Asia/Tokyo");
    assert_eq!(here.errors, "\r40%\r80%\n");
    assert_eq!(here.output, "Asia/Tokyo false\n");
    let unknown = run("CET-1CEST");
    assert_eq!(unknown.code, Some(1));
    let expected = "error: `CET-1CEST` is not a time zone such as `Europe/Stockholm`\n";
    assert!(unknown.errors.ends_with(expected), "{}", unknown.errors);
}

// [PRG-33], [PRG-11]
#[test]
fn text_without_a_line_end_reaches_the_standard_error_of_javascript() {
    let main = "import std/console with StandardError

fn main() -> Unit does Console, StandardError {
  StandardError.print(\"40%\")
  StandardError.print_line(\" done\")
  StandardError.print(\"end\")
  print_line(Console.is_terminal().debug())
}
";
    let folder = commands::package("progress_js", main);
    let ran = commands::asterion(&["run", "--target", "browser"], &folder);
    assert_eq!(ran.errors, "40% done\nend");
    assert_eq!(ran.output, "false\n");
}
