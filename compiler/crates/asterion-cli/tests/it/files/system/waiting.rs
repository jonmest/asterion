//! Waiting handlers for application effects.

use std::fs;
use std::process::Command;

use crate::files::folder;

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
  let err_in: Result[String, String] = with_db(fn() find_or_fail(-1))
  let err_out: Result[String, String] = with_db(fn() find_or_fail(-2)?)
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
        .args(["build", "--target", "browser", folder.to_str().unwrap()])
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
        .args(["build", "--target", "browser", folder.to_str().unwrap()])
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

/// Writes `source` as a program, builds it, and returns the code after the runtime and what Node
/// prints when it runs it.
fn build_and_run(name: &str, source: &str) -> (String, String) {
    let folder = folder::empty(name);
    fs::write(folder.join("src/main.ast"), source).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let js = fs::read_to_string(folder.join("dist/main.js")).unwrap();
    let (_, code) = js.split_once("\n})();\n").unwrap();
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    (code.to_owned(), String::from_utf8(node.stdout).unwrap())
}

// [EFF-26]
#[test]
fn a_waiting_handler_that_nothing_calls_leaves_function_values_alone() {
    // Nothing calls `slow`, so its handler that waits makes no function value with `Db` a pair.
    let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console

effect Db { fn load(id: i32) -> String }

fn find(id: i32) -> String does Db { Db.load(id) }

trait Store {
  fn name(self) -> String
  fn slow(self) -> String does Async
}

type Disk = {}

impl Store for Disk {
  fn name(self) -> String { "disk" }
  fn slow(self) -> String does Async {
    handle find(1) {
      Db.load(id) => {
        Async.sleep(Duration.millis(1))
        resume("slow ${id}")
      }
    }
  }
}

fn label[T: Store](store: T) -> String { store.name() }

fn main() -> Unit does Async, Console {
  let found = handle [1, 2].map(find) { Db.load(id) => resume("p${id}") }
  Console.print_line("${label(Disk {})} ${found.join(",")}")
}
"#;
    let (code, printed) = build_and_run("system_unused_waiting_handler", source);
    assert!(
        code.contains("$impl_Iter_for_Array_T_map([1, 2], $find, "),
        "{code}"
    );
    assert!(!code.contains("$.pair"), "{code}");
    assert!(!code.contains("$.dual"), "{code}");
    assert_eq!(printed, "disk p1,p2\n");
}

// [EFF-26], [TYP-34]
#[test]
fn a_waiting_handler_for_one_type_argument_leaves_the_other_plain() {
    // Only `BoxCell[i32]` waits. `T.Item` is `String` here, so `read_item` stays ordinary.
    let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console

effect BoxCell[T] { fn read() -> T }

trait Reader {
  type Item
  fn read_item(self) -> Self.Item does BoxCell[Self.Item]
}

type StrReader = {}

impl Reader for StrReader {
  type Item = String
  fn read_item(self) -> String does BoxCell[String] { BoxCell.read() }
}

fn read_with_int[T: Reader](r: T) -> (i32, T.Item) does (BoxCell[i32], BoxCell[T.Item]) {
  let a: i32 = BoxCell.read()
  (a, r.read_item())
}

fn main() -> Unit does Async, Console {
  let (a, b) = handle {
    handle read_with_int(StrReader {}) { BoxCell[String].read() => resume("plain") }
  } {
    BoxCell[i32].read() => {
      Async.sleep(Duration.millis(1))
      resume(42)
    }
  }
  Console.print_line("${a}:${b}")
}
"#;
    let (code, printed) = build_and_run("system_waiting_type_argument", source);
    assert!(
        code.contains("function $impl_Reader_for_StrReader_read_item("),
        "{code}"
    );
    assert!(!code.contains("read_item$wait"), "{code}");
    assert!(code.contains("$T$Reader.read_item(r, $handlers)"), "{code}");
    assert_eq!(printed, "42:plain\n");
}
