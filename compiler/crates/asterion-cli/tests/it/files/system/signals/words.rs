//! What a panic, a stack that runs out, and a profile show of functions that give back the parts of an object (MODE-42,
//! PRG-56). Needs the runtime library next to `asterion`: `just runtime`.

use std::fmt::Write as _;
use std::process::Command;

use crate::files::folder;
use crate::files::system::signals::inspect;
use crate::program;

/// Runs a program on both targets, which write the same, and checks what they write.
fn both(name: &str, source: &str, output: &str, errors: &str) {
    let folder = folder::empty(name);
    folder::write(&folder.join("src/main.ast"), source);
    for target in ["native", "browser"] {
        let run = program::asterion(&["run", "--target", target, folder.to_str().unwrap()]);
        let written = [run.stdout, run.stderr].map(|text| String::from_utf8(text).unwrap());
        assert_eq!(written, [output, errors], "{target}");
    }
}

// [MODE-42]
#[test]
fn a_panic_lists_the_calls_of_functions_that_give_parts_also_in_a_task() {
    let source = r#"import std/async (Async)

type Found = { value: i64, at: i64 }

fn found(items: Array[i64], at: i64, left: i64) -> Option[Found] {
  if left == 0 {
    let value = items[at.to_usize()]
    return if value > 0 { Some(Found { value, at }) } else { None }
  }
  let Some(inner) = found(items, at, left - 1) else { return None }
  Some(Found { value: inner.value + 1, at: inner.at })
}

fn sum(items: Array[i64], at: i64) -> i64 {
  match found(items, at, 2) {
    Some(f) => f.value + f.at
    None => 0
  }
}

fn main() -> Unit does Async, Console {
  let items: Array[i64] = [3, 0, 5]
  print_line("${sum(items, 0)} ${sum(items, 1)} ${sum(items, 2)}")
  async.scope(fn(scope) {
    let task = scope.spawn(fn() sum(items, 7))
    print_line("${task.wait()}")
  })
}
"#;
    let errors = "panic: there is no element at position 7 in an array with 3 elements
  src/main.ast:7 in found
  src/main.ast:10 in found
  src/main.ast:10 in found
  src/main.ast:15 in sum
  src/main.ast:25 in a function in main
  src/main.ast:24 in main
";
    both("words_panic", source, "5 0 9\n", errors);
}

// [MODE-42]
#[test]
fn a_stack_that_runs_out_is_found_in_a_function_that_gives_parts() {
    let source = "fn endless(n: i64) -> Option[(i64, i64)] {
  let Some((a, b)) = endless(n + 1) else { return None }
  Some((a + n, b + 1))
}

fn main() -> Unit does Console {
  match endless(0) {
    Some((a, b)) => print_line(\"${a} ${b}\")
    None => print_line(\"none\")
  }
}
";
    let errors = "panic: the program ran out of stack: too many calls are inside each other, as \
                  when a function calls itself without end
  src/main.ast:2 in endless
  ... the same call many more times
  src/main.ast:7 in main
";
    both("words_stack", source, "", errors);
}

// [ARC-11]
#[test]
fn a_function_that_ends_with_a_call_of_itself_still_needs_no_stack_for_it() {
    let source = "fn down(left: i64, sum: i64) -> (i64, i64) {
  if left == 0 { return (sum, left) }
  down(left - 1, sum + left)
}

fn started(left: i64) -> (i64, i64) { if left < 0 { (0, 0) } else { down(left, 0) } }

fn found(left: i64) -> Option[(i64, i64)] {
  if left < 0 { return None }
  if left == 0 { return Some((left, 1)) }
  found(left - 1)
}

fn main() -> Unit does Console {
  let (sum, end) = started(5000000)
  print_line(\"${sum} ${end}\")
  match found(5000000) {
    Some((a, b)) => print_line(\"${a} ${b}\")
    None => print_line(\"none\")
  }
}
";
    both("words_deep", source, "12500002500000 0\n0 1\n", "");
}

/// Only the last function of a long chain gives the second variant, and the first one has to know of it.
// [ARC-11]
#[test]
fn a_variant_comes_through_many_functions() {
    let mut source = "type Which = Early(i64) | Late(i64)\n".to_owned();
    for at in 0..24 {
        let last = if at == 23 {
            "Late(n)".to_owned()
        } else {
            format!("f{}(left - 1, n)", at + 1)
        };
        write!(
            source,
            "\nfn f{at}(left: i64, n: i64) -> Which {{
  if left == 0 {{ return Early(n + {at}) }}
  if left > 1000 {{ return f{at}(left - 1000, n) }}
  {last}
}}
"
        )
        .unwrap();
    }
    source.push_str(
        "
fn shown(left: i64) -> String {
  match f0(left, 100) {
    Early(n) => \"early ${n}\"
    Late(n) => \"late ${n}\"
  }
}

fn main() -> Unit does Console {
  for left in 22..25 { print_line(shown(left)) }
}
",
    );
    both(
        "words_chain",
        &source,
        "early 122\nearly 123\nlate 100\n",
        "",
    );
}

// [PRG-56]
#[test]
fn a_profile_names_a_function_that_gives_parts_and_its_callers() {
    let source = r#"import std/async (Async)
import std/observe/inspect (Inspect, InspectError)
import std/system/files (FileError, Files)
import std/time (Clock, Duration)

fn split(n: i64, left: i64) -> (i64, i64) {
  if left == 0 { return (n / 7, n % 7) }
  let (a, b) = split(n + left, left - 1)
  let (c, d) = split(n - left, left - 1)
  ((a + c) % 1000003, (b + d) % 1000003)
}

fn main() -> Unit does Async, Clock, Console, Files, Inspect, Fail[InspectError], Fail[FileError] {
  async.scope(fn(scope) {
    let profile = scope.spawn(fn() Inspect.cpu_profile(Duration.millis(400))?)
    let mut sum: i64 = 0
    for round in 0..150000 {
      let (a, b) = split(round.to_i64(), 9)
      sum = (sum + a + b) % 1000003
      async.check()
    }
    files.write_bytes("processor.pb.gz", profile.wait())?
    print_line("${sum > 0}")
  })?
}
"#;
    let executable = inspect::built("words_profiled", source);
    let folder = executable.parent().unwrap().to_owned();
    let output = Command::new(&executable)
        .current_dir(&folder)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "true\n",
        "{errors}"
    );
    let profile = inspect::unpacked(&folder.join("processor.pb.gz"));
    for name in ["split", "a function in main", "src/main.ast"] {
        assert!(profile.contains(name), "{name}");
    }
}
