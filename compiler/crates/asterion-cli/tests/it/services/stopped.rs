//! Programs that are asked to stop while a database works for them (PRG-05, PRG-70, PRG-127): nothing of what they began
//! goes on after them. Needs the start programs next to `asterion`: `just runtime`.

use std::fs;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::thread;
use std::time::Duration;

use super::postgres::server::Server;
use crate::files::conformance::same;

/// Waits for a statement without a scope around it.
const STATEMENT: &str = r#"import std/database (Database, sql)
import std/database/postgres
import std/observe/log
import std/system/env (Env)

fn main() {
  with log.to_standard_error(least: Warning)
  with postgres.database(Env.variable("DATABASE_URL")?)?
  Database.execute(sql"select sleep")?
}
"#;

/// Writes to a file again and again.
const WRITES: &str = r#"import std/async
import std/database (Database, sql)
import std/database/sqlite

fn main() {
  with sqlite.database("work/data.db")?
  Database.execute(sql"create table notes (text text) strict")?
  async.scope(fn(scope) {
    scope.spawn {
      while true { Database.execute(sql"insert into notes values ('one')")? }
    }
  })?
}
"#;

/// Builds a program, and gives the folder of its package.
fn built(name: &str, source: &str) -> PathBuf {
    let place = same::package(name, source);
    let mut build = Command::new(env!("CARGO_BIN_EXE_asterion"));
    let output = build.arg("build").arg(&place).output().unwrap();
    let failure = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{failure}");
    place
}

/// Waits until something is so.
fn until(is_so: impl Fn() -> bool) {
    let mut tries = 0;
    while !is_so() {
        tries += 1;
        assert!(tries < 4000, "it never was so");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Asks a program to stop, and waits for its end.
fn stop(mut program: Child) {
    let id = program.id().to_string();
    let asked = Command::new("kill").args(["-TERM", &id]).status().unwrap();
    assert!(asked.success());
    assert_eq!(program.wait().unwrap().signal(), Some(15));
}

// [PRG-127], [PRG-05]
#[test]
fn a_server_is_told_to_stop_its_statement_before_the_program_is_gone() {
    let place = built("stopped_statement", STATEMENT);
    for _ in 0..5 {
        Server::during(|server| {
            let mut program = Command::new(place.join("dist/stopped_statement"));
            let program = program.env("DATABASE_URL", server.url()).spawn().unwrap();
            until(|| server.asked().iter().any(|asked| asked == "select sleep"));
            stop(program);
            assert_eq!(server.asked().last().unwrap(), "stop");
        });
    }
}

// [PRG-70], [PRG-05]
#[test]
fn everything_is_in_the_file_when_a_program_was_stopped() {
    let place = built("stopped_writes", WRITES);
    let work = place.join("work");
    for _ in 0..10 {
        fs::create_dir_all(&work).unwrap();
        let mut program = Command::new(place.join("dist/stopped_writes"));
        let program = program.current_dir(&place).spawn().unwrap();
        let log = work.join("data.db-wal");
        until(|| fs::metadata(&log).is_ok_and(|log| log.len() > 100_000));
        stop(program);
        let left = fs::read_dir(&work).unwrap();
        let left: Vec<_> = left.map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(left, ["data.db"]);
        fs::remove_dir_all(&work).unwrap();
    }
}
