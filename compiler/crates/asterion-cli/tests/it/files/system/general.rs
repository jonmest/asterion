//! The effects that the system handles.

use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use super::browser;
use super::deadline::TARGETS;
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
    for target in TARGETS {
        let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
        let output = command
            .args(["run", "--target", target, folder.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "true\n");
    }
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
    for target in TARGETS {
        let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
        let output = command
            .args(["run", "--target", target, folder.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        let printed = "70000 0\ntrue true\nbbbbbbbbbbbb\ntrue\n";
        assert_eq!(String::from_utf8(output.stdout).unwrap(), printed);
    }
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

/// Runs the program in `folder` on both targets, and gives it `input`. Both do the same.
pub(super) fn run_with_input(folder: &Path, input: &[u8]) -> Output {
    let [native, browser] = TARGETS.map(|target| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
        command.args(["run", "--target", target, folder.to_str().unwrap()]);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut running = command.stderr(Stdio::piped()).spawn().unwrap();
        running.stdin.take().unwrap().write_all(input).unwrap();
        running.wait_with_output().unwrap()
    });
    assert_eq!(native, browser);
    native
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

const SLEEPING: &str = r#"import std/async with Async
import std/clock with Clock, Duration
import std/console with Console

fn main() -> Unit does Async, Clock, Console {
  Console.print_line("before")
  let start = Clock.now().unix_millis()
  Async.sleep(Duration.millis(30))
  let elapsed = Clock.now().unix_millis() - start
  Console.print_line("after")
  Console.print_line("${elapsed >= 20}")
}
"#;

// [EFF-20], [EFF-41], [PRG-03], [PRG-06]
#[test]
fn a_program_sleeps_with_async() {
    let folder = folder::empty("system_async");
    fs::write(folder.join("src/main.ast"), SLEEPING).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "before\nafter\ntrue\n"
    );
    assert_eq!(output.status.code(), Some(0));

    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let record = fs::read_to_string(folder.join("dist/build.json")).unwrap();
    assert!(
        record.contains("\"effects\": [\"Async\", \"Clock\", \"Console\"]"),
        "{record}"
    );
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(node.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(node.stdout).unwrap(),
        "before\nafter\ntrue\n"
    );
    assert_eq!(node.status.code(), Some(0));
}

// [EFF-20], [PRG-05]
#[test]
fn failures_and_panics_after_sleep_match_synchronous_ones() {
    let cases = [
        (
            "fail",
            "fn main() -> Unit does Console, Fail[String] {\n  defer Console.print_line(\"closed\")\n  Fail.raise(\"disk full\")\n}\n",
            "fn main() -> Unit does Async, Console, Fail[String] {\n  defer Console.print_line(\"closed\")\n  Async.sleep(Duration.millis(5))\n  Fail.raise(\"disk full\")\n}\n",
            1,
            "closed\n",
            "error: disk full\n",
        ),
        (
            "panic",
            "fn main() -> Unit does Console {\n  defer Console.print_line(\"skipped\")\n  panic(\"a bug\")\n}\n",
            "fn main() -> Unit does Async, Console {\n  defer Console.print_line(\"skipped\")\n  Async.sleep(Duration.millis(5))\n  panic(\"a bug\")\n}\n",
            101,
            "",
            "panic: a bug\n  src/main.ast:LINE in main\n",
        ),
    ];
    let header = "import std/async with Async\nimport std/clock with Duration\nimport std/console with Console\n\n";
    for (name, sync_code, async_code, code, stdout, stderr) in cases {
        let kinds = [("sync", sync_code), ("async", async_code)];
        let both = TARGETS.map(|target| kinds.map(|(kind, body)| (kind, body, target)));
        for (kind, body, target) in both.into_iter().flatten() {
            let folder = folder::empty(&format!("system_async_{name}_{kind}"));
            let source = if kind == "async" {
                format!("{header}{body}")
            } else {
                format!("import std/console with Console\n\n{body}")
            };
            fs::write(folder.join("src/main.ast"), source).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
                .args(["run", "--target", target, folder.to_str().unwrap()])
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(code), "{name} {kind} {target}");
            assert_eq!(String::from_utf8(output.stdout).unwrap(), stdout);
            // The place of a panic is in the message (MODE-26).
            let line = if kind == "async" { "8" } else { "5" };
            let stderr = stderr.replace("LINE", line);
            assert_eq!(String::from_utf8(output.stderr).unwrap(), stderr);
        }
    }
}

// [EFF-20], [PRG-05]
#[test]
fn waiting_defer_and_browser_mode_work() {
    let folder = folder::empty("system_async_extras");
    let defer_fail = r#"import std/async with Async
import std/clock with Duration
import std/console with Console

fn main() -> Unit does Async, Console, Fail[String] {
  defer {
    Async.sleep(Duration.millis(5))
    Console.print("cleaned")
  }
  Async.sleep(Duration.millis(5))
  Fail.raise("later")
}
"#;
    fs::write(folder.join("src/main.ast"), defer_fail).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(node.status.code(), Some(1));
    assert_eq!(String::from_utf8(node.stdout).unwrap(), "cleaned");
    assert_eq!(String::from_utf8(node.stderr).unwrap(), "error: later\n");

    // Without `globalThis.process`, `startWaiting` still runs with `setTimeout` and flushes print.
    let js = fs::read_to_string(folder.join("dist/main.js")).unwrap();
    let browser = format!(
        "const errors = [];\nconst logs = [];\nconst saved = globalThis.process;\n\
         globalThis.process = undefined;\nconsole.log = (s) => logs.push(s);\n\
         console.error = (s) => errors.push(s);\n{js}\n\
         {}\n",
        browser::capture(2)
    );
    let browser_file = folder.join("dist/browser.mjs");
    fs::write(&browser_file, browser).unwrap();
    let ran = Command::new("node").arg(&browser_file).output().unwrap();
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(ran.stdout).unwrap(),
        "cleaned::error: later"
    );
}

// [EFF-20], [PRG-04], [PRG-05]
#[test]
fn async_main_reports_value_panic_and_stack_overflow() {
    let cases = [
        (
            "value_panic",
            "import std/async with Async\nimport std/clock with Duration\n\n\
             let bad: i32 = 1 / (1 - 1)\n\n\
             fn main() -> Unit does Async { let _ = bad; Async.sleep(Duration.millis(1)) }\n",
            "panic: division by zero\n  src/main.ast:4 in bad\n",
        ),
        (
            "stack_overflow",
            "import std/async with Async\nimport std/clock with Duration\n\n\
             fn deep(n: i32) -> i32 does Async { if n == 0 { Async.sleep(Duration.millis(2)) }; 1 + deep(n + 1) }\n\n\
             fn main() -> Unit does Async { let _ = deep(0) }\n",
            "panic: the program ran out of stack\n  src/main.ast:4 in deep\n  ... the same call \
             many more times\n  src/main.ast:6 in main\n",
        ),
    ];
    for (name, source, expected) in cases {
        let folder = folder::empty(&format!("system_async_{name}"));
        fs::write(folder.join("src/main.ast"), source).unwrap();
        for target in TARGETS {
            let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
                .args(["run", "--target", target, folder.to_str().unwrap()])
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(101), "{name} {target}");
            assert_eq!(
                String::from_utf8(output.stderr).unwrap(),
                expected,
                "{name} {target}"
            );
        }
    }
}

// [EFF-20], [EFF-26]
#[test]
fn own_effect_named_async_is_not_compiled_as_waiting() {
    let source = r#"import std/console with Console

effect Async { fn tick(n: i32) -> i32 }

fn run(n: i32) -> i32 does Async { Async.tick(n) + 1 }

fn main() -> Unit does Console {
  let result = handle run(5) { Async.tick(n) => resume(n * 2) }
  Console.print_line("${result}")
}
"#;
    let folder = folder::empty("system_own_async");
    fs::write(folder.join("src/main.ast"), source).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success());
    let js = fs::read_to_string(folder.join("dist/main.js")).unwrap();
    let (_, code) = js.split_once("\n})();\n").unwrap();
    assert!(!code.contains("function*"), "{code}");
    assert!(code.contains("$.start("), "{code}");
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(node.stdout).unwrap(), "11\n");
}

const REFUSED_AND_UNKNOWN: &str = r#"import std/console with Console
import std/http with Http, HttpProblem

fn show(url: String) -> Unit does Console, Http {
  match try http.get(url) {
    Ok(response) => Console.print_line("answered ${response.status}")
    Err(error) => {
      let kind = match error.problem {
        HttpProblem.Refused(_) => "Refused"
        HttpProblem.NameNotFound(_) => "NameNotFound"
        HttpProblem.BadUrl => "BadUrl"
        _ => "other"
      }
      Console.print_line("${kind} ${error.display()}")
    }
  }
}

fn main() -> Unit does Console, Http {
  show("http://__CLOSED__/notes")
  show("http://notes.invalid/notes")
  show("/notes")
}
"#;

// [PRG-16]
#[test]
fn a_closed_port_and_an_unknown_name_fail_with_words_of_the_language() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = closed.local_addr().unwrap();
    drop(closed);
    let folder = folder::empty("system_http_refused_and_unknown");
    let source = REFUSED_AND_UNKNOWN.replace("__CLOSED__", &address.to_string());
    fs::write(folder.join("src/main.ast"), source).unwrap();
    for target in TARGETS {
        let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["run", "--target", target, folder.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        let stdout = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lines.len(), 3, "{stdout}");
        let refused = format!(
            "Refused `http://{address}/notes`: the server refused the connection (connect \
         ECONNREFUSED {address})"
        );
        assert_eq!(lines[0], refused);
        let unknown =
            "NameNotFound `http://notes.invalid/notes`: the name of the server was not found (";
        assert!(lines[1].starts_with(unknown), "{stdout}");
        assert!(lines[1].contains("notes.invalid)"), "{stdout}");
        assert_eq!(
            lines[2],
            "BadUrl `/notes` is not a whole URL: a URL without `http://` or `https://` can only be \
         used in a page in a browser"
        );
    }
}

const WAITING_PASSWORD: &str = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/crypto/password
import std/random with Random

effect Ready {
  fn done() -> Unit
  fn seen() -> Bool
}

fn main() -> Unit does Async, Console, Random {
  let mut ran = false
  handle async.scope(fn(scope) {
    scope.start(fn() {
      Async.sleep(Duration.millis(5))
      Ready.done()
    })
    let hash = password.hash("correct horse")
    assert(password.matches("correct horse", hash))
    Console.print_line("${Ready.seen()}")
  }) {
    Ready.done() => {
      ran = true
      resume(())
    }
    Ready.seen() => resume(ran)
  }
}
"#;

// [PRG-30]
#[test]
fn hashing_a_password_lets_other_tasks_run() {
    let folder = folder::empty("system_password_waiting");
    fs::write(folder.join("src/main.ast"), WAITING_PASSWORD).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", folder.to_str().unwrap()])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(output.status.code(), Some(0), "{printed}{errors}");
    assert_eq!(errors, "");
    assert_eq!(printed, "true\n");
}

const SLOW_MATCH: &str = r#"import std/async with Async
import std/clock with Clock
import std/console with Console
import std/crypto/password
import std/random with Random
fn main() -> Unit does Async, Clock, Console, Random {
  let hash = password.hash("correct horse")
  let a = Clock.now().unix_millis()
  assert(!password.matches("correct horse", ""))
  let b = Clock.now().unix_millis()
  assert(password.matches("correct horse", hash))
  let c = Clock.now().unix_millis()
  Console.print_line("${b - a >= 10 && c - b >= 10}")
}
"#;

// [PRG-30]
#[test]
fn a_malformed_hash_takes_as_long_as_a_real_one() {
    let folder = folder::empty("system_slow_match");
    fs::write(folder.join("src/main.ast"), SLOW_MATCH).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true\n");
}
