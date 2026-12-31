//! How often the readers of text look at a unit of it. What a value costs shall not grow with what came before it in
//! the same part, or a file of short rows takes many times as long as the text at once.
//!
//! No test looks at a clock. The programs run as JavaScript, where every reader looks at text with `charCodeAt`,
//! which a file that Node loads first counts.

use std::process::Command;

use crate::commands;
use crate::files::folder;

const COUNTING: &str = r#"const real = String.prototype.charCodeAt;
let looked = 0;
String.prototype.charCodeAt = function (at) { looked += 1; return real.call(this, at); };
process.on("exit", () => console.error("units looked at: " + looked));
"#;

/// How often a program that goes through `count` values looks at a unit. They all come in one part.
fn looked_at(name: &str, value: &str, through: &str, count: usize) -> usize {
    let folder = folder::empty(&format!("looked_at_{name}_{count}"));
    let counting = folder.join("counting.cjs");
    folder::write(&counting, COUNTING);
    let program = folder.join("main.ast");
    let code = format!(
        "import std/core/stream (Stream)
import std/encoding (DecodeError, Value)
import std/encoding/csv
import std/encoding/json

fn main() {{
  let parts: Stream[Array[u8], ()] = Stream.from_items([\"{value}\\n\".repeat({count}).to_bytes()])
  let mut count = 0
  for {through}? {{
    let _ = value
    count += 1
  }}
  print_line(\"${{count}}\")
}}
"
    );
    folder::write(&program, &code);
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "browser", program.to_str().unwrap()])
        .env(
            "NODE_OPTIONS",
            format!("--require \"{}\"", counting.display()),
        )
        .output();
    let ran = commands::outcome(&ran.unwrap());
    assert_eq!(ran.output, format!("{count}\n"), "{}", ran.errors);
    let mut lines = ran.errors.lines();
    let looked = lines.find_map(|line| line.strip_prefix("units looked at: "));
    looked.unwrap().parse().unwrap()
}

// [PRG-140]
#[test]
fn a_value_costs_the_same_wherever_it_is_in_its_part() {
    for (name, value, through) in [
        (
            "rows",
            "1,2",
            "value in csv.parse_stream(parts, header: false)",
        ),
        (
            "wrong_rows",
            "1,x",
            "value: Result[(i32, i32), DecodeError] in csv.decode_results(parts, header: false)",
        ),
        ("json", "12", "value: Value in json.decode_stream(parts)"),
    ] {
        let [few, many] = [100, 1000].map(|count| looked_at(name, value, through, count) / count);
        assert!(
            many <= few * 2,
            "{name}: {few} units for a value, and {many} with more before it"
        );
    }
}
