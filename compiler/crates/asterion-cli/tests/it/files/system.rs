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
        .args(["build", folder.to_str().unwrap()])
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
            "panic: a bug\n",
        ),
    ];
    let header = "import std/async with Async\nimport std/clock with Duration\nimport std/console with Console\n\n";
    for (name, sync_code, async_code, code, stdout, stderr) in cases {
        for (kind, body) in [("sync", sync_code), ("async", async_code)] {
            let folder = folder::empty(&format!("system_async_{name}_{kind}"));
            let source = if kind == "async" {
                format!("{header}{body}")
            } else {
                format!("import std/console with Console\n\n{body}")
            };
            fs::write(folder.join("src/main.ast"), source).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
                .args(["run", folder.to_str().unwrap()])
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(code), "{name} {kind}");
            assert_eq!(String::from_utf8(output.stdout).unwrap(), stdout);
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
        .args(["build", folder.to_str().unwrap()])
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
         setTimeout(() => {{ saved.stdout.write(logs.join('|') + '::' + errors.join('|')); }}, 150);\n"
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
             let bad: i32 = 1 / 0\n\n\
             fn main() -> Unit does Async { let _ = bad; Async.sleep(Duration.millis(1)) }\n",
            "panic: division by zero\n",
        ),
        (
            "stack_overflow",
            "import std/async with Async\nimport std/clock with Duration\n\n\
             fn deep(n: i32) -> i32 does Async { if n == 0 { Async.sleep(Duration.millis(2)) }; 1 + deep(n + 1) }\n\n\
             fn main() -> Unit does Async { let _ = deep(0) }\n",
            "panic: the program ran out of stack\n",
        ),
    ];
    for (name, source, expected) in cases {
        let folder = folder::empty(&format!("system_async_{name}"));
        fs::write(folder.join("src/main.ast"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["run", folder.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(101), "{name}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            expected,
            "{name}"
        );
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
        .args(["build", folder.to_str().unwrap()])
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

const WAITING_EFFECT_HANDLER: &str = r#"import std/async with Async
import std/clock with Duration
import std/console with Console

effect Db { fn load(id: i32) -> String }

effect Cache { fn get(id: i32) -> String }

effect Net2 { fn fetch(id: i32) -> String }

fn find(id: i32) -> String does Db { Db.load(id) }

fn with_db[T, E](body: fn() -> T does (Db, E)) -> T does (Async, E) {
  handle body() {
    Db.load(id) => {
      Async.sleep(Duration.millis(2))
      resume("row ${id}")
    }
  }
}

fn with_sync_db[T, E](body: fn() -> T does (Db, E)) -> T does E {
  handle body() { Db.load(id) => resume("mem ${id}") }
}

fn with_cache[T, E](body: fn() -> T does (Cache, E)) -> T does E {
  handle body() { Cache.get(id) => resume("cache ${id}") }
}

fn with_net_db[T, E](body: fn() -> T does (Db, E)) -> T does (Net2, E) {
  handle body() { Db.load(id) => resume(Net2.fetch(id)) }
}

fn with_net[T, E](body: fn() -> T does (Net2, E)) -> T does (Async, E) {
  handle body() {
    Net2.fetch(id) => {
      Async.sleep(Duration.millis(2))
      resume("net ${id}")
    }
  }
}

type Loader = { load: fn(i32) -> String does Db }

trait Repo {
  fn fetch(self, id: i32) -> String does Db
}

type LiveRepo = {}

type FixedRepo = {}

impl Repo for LiveRepo {
  fn fetch(self, id: i32) -> String does Db { find(id) }
}

impl Repo for FixedRepo {
  fn fetch(self, _id: i32) -> String { "fixed" }
}

fn read_repo[T: Repo](repo: T, id: i32) -> String does Db { repo.fetch(id) }

fn find_or_fail(id: i32) -> String does Db, Fail[String] {
  let row = find(id)
  if id < 0 { Fail.raise("bad ${id}") }
  row
}

fn count_db(left: i32) -> i32 does Db {
  if left == 0 {
    0
  } else {
    let _ = Db.load(left)
    count_db(left - 1)
  }
}

fn main() -> Unit does Async, Console {
  let loader = Loader { load: find }
  let plain = with_sync_db(fn() find(0))
  let direct = with_db(fn() find(1))
  let mapped = with_db(fn() [2, 3].map(find))
  let rec = with_db(fn() (loader.load)(4))
  let trait_live = with_db(fn() read_repo(LiveRepo {}, 5))
  let trait_fixed = with_db(fn() read_repo(FixedRepo {}, 6))
  let nest_a = with_db(fn() with_cache(fn() "${Cache.get(1)}+${find(1)}"))
  let nest_b = with_cache(fn() with_db(fn() "${Cache.get(2)}+${find(2)}"))
  let err_in: Result[String, String] = with_db(fn() try find_or_fail(-1))
  let err_out: Result[String, String] = try with_db(fn() find_or_fail(-2))
  let after_resume = handle find(7) {
    Db.load(id) => {
      let answer = resume("ok ${id}")
      Async.sleep(Duration.millis(2))
      "${answer}!"
    }
  }
  let stopped = handle find(8) {
    Db.load(_) => {
      Async.sleep(Duration.millis(2))
      "stopped"
    }
  }
  let two_level = with_net(fn() with_net_db(fn() find(9)))
  let deferred = with_db(fn() {
    defer Console.print_line("defer_outer")
    defer Console.print_line("defer_${find(10)}")
    Console.print_line("body_${find(11)}")
    "done"
  })
  let mut calls = 0
  let deep = handle count_db(100000) {
    Db.load(id) => {
      calls = calls + 1
      if id == 50000 { Async.sleep(Duration.millis(2)) }
      resume("")
    }
  }
  Console.print_line("${plain}|${direct}|${mapped.join(",")}|${rec}|${trait_live}|${trait_fixed}")
  Console.print_line("${nest_a}|${nest_b}")
  let in_text = match err_in {
    Ok(v) => v
    Err(e) => e
  }
  let out_text = match err_out {
    Ok(v) => v
    Err(e) => e
  }
  Console.print_line("${in_text}|${out_text}|${after_resume}|${stopped}|${two_level}|${deferred}")
  Console.print_line("${deep}|${calls}")
}
"#;

// [EFF-26], [PRG-09]
#[test]
fn waiting_handler_for_application_effect_runs_with_real_runtime() {
    let folder = folder::empty("system_waiting_db");
    fs::write(folder.join("src/main.ast"), WAITING_EFFECT_HANDLER).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let js = fs::read_to_string(folder.join("dist/main.js")).unwrap();
    let (_, code) = js.split_once("\n})();\n").unwrap();
    assert!(code.contains("function $find("), "{code}");
    assert!(code.contains("function* $find$wait("), "{code}");
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(node.stderr).unwrap(), "");
    assert_eq!(node.status.code(), Some(0));
    let expected = "\
        body_row 11\n\
        defer_row 10\n\
        defer_outer\n\
        mem 0|row 1|row 2,row 3|row 4|row 5|fixed\n\
        cache 1+row 1|cache 2+row 2\n\
        bad -1|bad -2|ok 7!|stopped|net 9|done\n\
        0|100000\n";
    assert_eq!(String::from_utf8(node.stdout).unwrap(), expected);
}

// [EFF-26]
#[test]
fn plain_handler_for_application_effect_stays_ordinary_javascript() {
    let source = r#"import std/console with Console

effect Db { fn load(id: i32) -> String }

fn find(id: i32) -> String does Db { Db.load(id) }

fn with_sync_db[T, E](body: fn() -> T does (Db, E)) -> T does E {
  handle body() { Db.load(id) => resume("mem ${id}") }
}

fn main() -> Unit does Console {
  Console.print_line(with_sync_db(fn() [1, 2].map(find).join(",")))
}
"#;
    let folder = folder::empty("system_plain_db");
    fs::write(folder.join("src/main.ast"), source).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success());
    let js = fs::read_to_string(folder.join("dist/main.js")).unwrap();
    let (_, code) = js.split_once("\n})();\n").unwrap();
    assert!(!code.contains("function*"), "{code}");
    assert!(!code.contains("$.dual"), "{code}");
    assert!(!code.contains("$.pair"), "{code}");
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(node.stdout).unwrap(), "mem 1,mem 2\n");
}
