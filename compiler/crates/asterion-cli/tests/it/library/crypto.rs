//! `std/crypto` from outside: which target has it, and that slow work lets other tasks run.

use std::path::Path;
use std::process::Command;

use crate::files::folder;

const WAITING_PASSWORD: &str = r#"import std/async with Async
import std/time with Duration
import std/console with Console
import std/crypto/passwords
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
    let hash = passwords.hash("correct horse")
    assert(passwords.matches("correct horse", Some(hash)))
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
    folder::write(&folder.join("src/main.ast"), WAITING_PASSWORD);
    assert_eq!(printed_natively(&folder), "true\n");
}

const SLOW_MATCH: &str = r#"import std/async with Async
import std/time with Clock
import std/console with Console
import std/crypto/passwords
import std/random with Random
fn main() -> Unit does Async, Clock, Console, Random {
  let hash = passwords.hash("correct horse")
  let a = Clock.now().to_unix_millis()
  assert(!passwords.matches("correct horse", None))
  let b = Clock.now().to_unix_millis()
  assert(passwords.matches("correct horse", Some(hash)))
  let c = Clock.now().to_unix_millis()
  Console.print_line("${b - a >= 10 && c - b >= 10}")
}
"#;

// [PRG-30]
#[test]
fn an_unknown_name_takes_as_long_as_a_real_one() {
    let folder = folder::empty("system_slow_match");
    folder::write(&folder.join("src/main.ast"), SLOW_MATCH);
    assert_eq!(printed_natively(&folder), "true\n");
}

const CANCELLED: &str = r#"import std/async with Async
import std/time with Clock, Duration
import std/crypto/passwords
import std/random with Random
fn main() -> Unit does Async, Clock, Console, Random {
  let timed = fn() {
    let start = Clock.now()
    let _ = passwords.hash("tea")
    Clock.now().since(start).to_millis()
  }
  let alone = timed()
  async.scope(fn(scope) {
    for _ in 0..1000 {
      scope.start(fn() {
        let _ = async.timeout(Duration.millis(1), fn() passwords.hash("tea"))
      })
    }
  })
  let after = timed()
  print_line("${after < 200 + alone * 6}")
}
"#;

// [PRG-30]
#[test]
fn a_cancelled_hash_leaves_the_queue() {
    let folder = folder::empty("system_password_cancelled");
    folder::write(&folder.join("src/main.ast"), CANCELLED);
    assert_eq!(printed_natively(&folder), "true\n");
}

/// What the program in `folder` prints on the native target, which alone has `std/crypto`.
fn printed_natively(folder: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .output()
        .unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!((output.status.code(), errors.as_str()), (Some(0), ""));
    String::from_utf8(output.stdout).unwrap()
}

const HIDING: &str = r#"import std/crypto with Key
import std/crypto/encoding
import std/random with Random
fn main() -> Unit does Random, Console {
  print_line(encoding.hex(Key.new().seal([])))
}
test "a digest" { assert(crypto.digest(Sha256, []).len() == 32) }
"#;

// [PRG-36]
#[test]
fn cryptography_is_refused_for_the_browser() {
    let folder = folder::empty("system_crypto_javascript");
    folder::write(&folder.join("src/main.ast"), HIDING);
    for command in ["build", "run", "test"] {
        let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args([command, "--target", "browser", folder.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{command}");
        let errors = String::from_utf8(output.stderr).unwrap();
        let expected = "error[PKG-03]: `std/crypto` works only in native programs";
        assert!(errors.starts_with(expected), "{command}: {errors}");
    }
    assert_eq!(printed_natively(&folder).trim().len(), 2 * (1 + 12 + 16));
}
