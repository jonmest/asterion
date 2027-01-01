//! What a program that answers requests costs more than another one (PRG-100): each call can end only its request there,
//! so it has a check. The small functions of the library and of the program come to their calls all the same. Needs the
//! runtime library next to `asterion`: `just runtime`.

use std::process::Command;

use crate::commands;

const PROGRAM: &str = r#"import std/net/http (Route)
import std/observe/log

trait Sized { fn size(self) -> i64 }

type Box = { side: i64 }

impl Sized for Box { fn size(self) -> i64 { self.side * self.side } }

type Shape = Dot | Line(i64) | Square(i64)

fn half(n: i64) -> Option[i64] { if n % 2 == 0 { Some(n / 2) } else { None } }

fn length(shape: Shape) -> i64 {
  match shape {
    Dot => 0
    Line(n) => n
    Square(n) => n * 4
  }
}

fn checked(n: i64) -> i64 { if n == 77 { panic("no ${n}") } else { n } }

fn form_and_then(n: i64) -> i64 { half(n).and_then(half).unwrap_or(1) }

fn form_map(n: i64) -> i64 { half(n).map(fn(m) m + n).unwrap_or(1) }

fn form_match(n: i64) -> i64 { length(if n > 5 { Square(n) } else { Line(n) }) }

fn form_trait(n: i64) -> i64 { Box { side: n }.size() }

fn form_panic(n: i64) -> i64 { checked(n) + checked(n + 1) }

fn form_defer(n: i64) -> i64 does Console {
  defer print_line("after ${n}")
  checked(n)
}

fn form_loop(n: i64) -> i64 {
  let mut sum: i64 = 0
  for item in [n, 2, 3] { sum += checked(item) }
  sum
}

fn main() {
  let all = fn(n: i64) {
    [
      form_and_then(n), form_map(n), form_match(n), form_trait(n), form_panic(n), form_defer(n), form_loop(n),
    ]
  }
  SERVES
  print_line("${all(8).debug()} ${all(3).debug()}")
}
"#;

const SERVES: &str = r#"with log.to_standard_error
  let routes = [Route.get("/:n", fn(request) http.text(all(request.param("n")?).debug()))]
  with url = http.served(fn() http.serve("127.0.0.1:0", routes)?)?
  print_line(http.get("${url}/4")?.read_text()?)"#;

/// The names of the functions of the program that are left as functions of their own, and are called.
fn called(mir: &str) -> Vec<&str> {
    let names = [
        "half",
        "and_then",
        "map",
        "unwrap_or",
        "length",
        "size",
        "checked",
    ];
    let is_there = |name: &&str| {
        mir.lines().any(|line| {
            let name = format!(" {name}(");
            line.starts_with('f') && line.contains(&name) && !line.contains(" as a value")
        })
    };
    names.into_iter().filter(|name| is_there(name)).collect()
}

fn mir_of(name: &str, serves: &str) -> String {
    let folder = commands::package(name, &PROGRAM.replace("SERVES", serves));
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .envs([("ASTERION_DEBUG_MIR", "1"), ("ASTERION_CHECK_OBJECTS", "1")])
        .output();
    let outcome = commands::outcome(&ran.unwrap());
    assert_eq!(outcome.code, Some(0), "{}", outcome.errors);
    let last = "[2, 12, 32, 64, 17, 8, 13] [1, 1, 3, 9, 7, 3, 8]\n";
    assert!(outcome.output.ends_with(last), "{}", outcome.output);
    outcome.errors
}

// [ARC-11], [PRG-100]
#[test]
fn small_functions_come_to_their_calls_in_a_program_that_answers_requests() {
    let alone = mir_of("served_alone", "");
    let served = mir_of("served_served", SERVES);
    assert_eq!(called(&alone), Vec::<&str>::new());
    assert_eq!(called(&served), Vec::<&str>::new());
}
