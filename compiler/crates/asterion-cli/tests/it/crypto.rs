//! `std/crypto` from outside: which target has it, and that slow work lets other tasks run.

use std::path::Path;
use std::process::Command;

use crate::files::folder;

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
    assert(password.matches("correct horse", Some(hash)))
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
import std/clock with Clock
import std/console with Console
import std/crypto/password
import std/random with Random
fn main() -> Unit does Async, Clock, Console, Random {
  let hash = password.hash("correct horse")
  let a = Clock.now().unix_millis()
  assert(!password.matches("correct horse", None))
  let b = Clock.now().unix_millis()
  assert(password.matches("correct horse", Some(hash)))
  let c = Clock.now().unix_millis()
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
import std/clock with Clock, Duration
import std/crypto/password
import std/random with Random
fn main() -> Unit does Async, Clock, Console, Random {
  let timed = fn() {
    let start = Clock.now()
    let _ = password.hash("tea")
    Clock.now().since(start).to_millis()
  }
  let alone = timed()
  async.scope(fn(scope) {
    for _ in 0..1000 {
      scope.start(fn() {
        let _ = async.timeout(Duration.millis(1), fn() password.hash("tea"))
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

const HIDING: &str = r#"import std/crypto
import std/random with Random
fn main() -> Unit does Random, Console {
  print_line(crypto.hex(crypto.seal(crypto.new_key(), [])))
}
test "a digest" { assert(crypto.sha256([]).len() == 32) }
"#;

// [PRG-36]
#[test]
fn a_program_with_cryptography_cannot_become_javascript() {
    let folder = folder::empty("system_crypto_javascript");
    folder::write(&folder.join("src/main.ast"), HIDING);
    for command in ["build", "run", "test"] {
        let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args([command, "--target", "javascript", folder.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{command}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            "error: this program uses cryptography of `std/crypto`, which only the native target \
             has: use `--target native`\n",
            "{command}"
        );
    }
    assert_eq!(printed_natively(&folder).trim().len(), 2 * (1 + 12 + 16));
}
