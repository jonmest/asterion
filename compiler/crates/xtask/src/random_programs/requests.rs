//! Puts a random program into a request of a web server that the program itself starts and asks.
//!
//! A panic in a request ends only that one, and runs the deferred code on its way (PRG-100). So the compiler treats every
//! call in such a program differently. Besides the program, there are small functions that panic for some numbers, with
//! deferred code, handlers, and closures around their calls. Each has a request of its own.
//!
//! JavaScript has no server to compare with. A build for a debugger (`ASTERION_FOR_DEBUGGER=1`) does not go through the
//! simplifier, so it says what is right.

use std::fmt::Write as _;

use super::numbers::Random;

const START: &str = "fn main() -> Unit does Console {";

/// How many functions with deferred code there are.
const AROUND: u64 = 6;

/// The program with its `main` in a request.
pub(super) fn in_request(program: &str, seed: u64) -> String {
    let mut rng = Random::new(seed ^ 0x5e4e);
    let imports = "import std/net/http (Http, HttpError, Route)\nimport std/observe/log\n";
    let program = program.replacen(START, "fn program() -> Unit does Console {", 1);
    let mut text = with_imports(&program, imports);
    text.push_str(include_str!("requests/helpers.txt"));
    for at in 0..AROUND {
        write_small(&mut rng, at, &mut text);
        write_around(&mut rng, at, &mut text);
    }
    text.push_str(
        "\nfn main() {\n  \
         with log.to_standard_error\n  let routes = [\n    \
         Route.get(\"/program\", fn(_) { program(); http.text(\"done\") }),\n",
    );
    for at in 0..AROUND {
        writeln!(
            text,
            "    Route.get(\"/around{at}/:n\", fn(request) http.text(\"${{around{at}(request.param(\"n\")?)}}\")),"
        )
        .ok();
    }
    text.push_str(
        "  ]\n  with url = http.served(fn() http.serve(\"127.0.0.1:0\", routes)?)?\n  ask_for(\"${url}/program\")\n",
    );
    for at in 0..AROUND {
        writeln!(
            text,
            "  for n in 0..7 {{ ask_for(\"${{url}}/around{at}/${{n}}\") }}"
        )
        .ok();
    }
    text.push_str("}\n");
    text
}

/// Imports come after the comment of the file and before everything else.
fn with_imports(program: &str, imports: &str) -> String {
    let is_before = |line: &&str| line.starts_with("//") || line.is_empty();
    let before: usize = program
        .split_inclusive('\n')
        .take_while(|line| is_before(&line.trim_end()))
        .map(str::len)
        .sum();
    let (before, rest) = program.split_at(before);
    format!("{before}{imports}\n{rest}")
}

/// A function that is small enough to come to its calls, and panics for some numbers.
fn write_small(rng: &mut Random, at: u64, text: &mut String) {
    let bad = rng.below(7);
    let other = rng.below(7);
    let body = match rng.below(6) {
        0 => format!("if n == {bad} {{ panic(\"small{at} ${{n}}\") }}\n  n + {other}"),
        1 => format!(
            "match n {{\n    {bad} => panic(\"small{at} has {bad}\")\n    m => m * {other}\n  }}"
        ),
        2 => format!("{other} / (n - {bad})"),
        3 => format!("[1, 2, 3, 4, 5, 6, 7].take({bad})[(n + {other}).to_usize() % 7]"),
        4 => format!(
            "match above_zero(n - {bad}) {{\n    Some(m) => m\n    None => if n == {other} {{ panic(\"none ${{n}}\") }} else {{ n }}\n  }}"
        ),
        _ => format!("above_zero(n - {bad}).map(fn(m) {other} / (m - 2)).unwrap_or(n)"),
    };
    writeln!(text, "\nfn small{at}(n: i64) -> i64 {{\n  {body}\n}}").ok();
}

/// A function that has something to do after such a call, however it ends.
fn write_around(rng: &mut Random, at: u64, text: &mut String) {
    let small = rng.below(at + 1);
    let call = match rng.below(5) {
        0 => format!("small{small}(n)"),
        1 => format!("small{small}(n) + small{at}(n + 1)"),
        2 => format!("Some(n).and_then(above_zero).map(small{small}).unwrap_or(-1)"),
        3 => format!("[n, n + 1].map(small{small}).sum()"),
        _ => format!("numbering {{ small{small}(Numbered.numbered(n)) }}"),
    };
    let body = match rng.below(5) {
        0 => format!("  defer print_line(\"left{at} ${{n}}\")\n  {call}\n"),
        1 => format!(
            "  let held = [\"a${{n}}\", \"b\"]\n  defer print_line(\"left{at} ${{held.len()}}\")\n  let first = {call}\n  \
             defer print_line(\"second ${{first}}\")\n  first + small{at}(first % 7)\n"
        ),
        2 => format!(
            "  let mut sum: i64 = 0\n  for step in 0..3 {{\n    defer print_line(\"step ${{step}} ${{sum}}\")\n    \
             let n = n + step\n    sum += {call}\n  }}\n  sum\n"
        ),
        3 => format!(
            "  numbering {{\n    defer print_line(\"left{at} ${{Numbered.numbered(n)}}\")\n    {call}\n  }}\n"
        ),
        _ => format!(
            "  let text = \"kept ${{n}}\"\n  let result = {call}\n  result + text.byte_len().to_i64()\n"
        ),
    };
    writeln!(
        text,
        "\nfn around{at}(n: i64) -> i64 does Console {{\n{body}}}"
    )
    .ok();
}
