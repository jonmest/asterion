//! Programs that use Postgres (PRG-28), on the native target. A server of the tests speaks the
//! protocol, so they need no Postgres. More tests run only when `ASTERION_TEST_POSTGRES` holds the
//! address of a real one, in which they make and remove the schema `asterion_test`. The last lines of
//! `just test` say whether they did. `just check-postgres` starts servers for them.
//! Needs the start programs next to `asterion`: `just runtime`.

use std::env;
use std::path::Path;
use std::process::{Command, Output};

use super::server::Server;
use crate::files::folder;

/// Runs `asterion` with these arguments, and `url` as the address of the database.
fn asterion(arguments: &[&str], url: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(arguments)
        .env("DATABASE_URL", url)
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap()
}

/// A program next to this file.
pub(super) fn program(name: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/postgres");
    folder.join(name).to_str().unwrap().to_owned()
}

pub(super) fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What a program prints on the native target.
pub(super) fn printed(name: &str, url: &str) -> String {
    let output = asterion(&["run", "--target", "native", &program(name)], url);
    assert!(output.status.success(), "{}", text(&output.stderr));
    text(&output.stdout)
}

/// What `scripted/main.ast` prints.
fn expected_output() -> String {
    let duplicate = "Violated { constraint: Unique, name: \"orders_customer_key\", \
                     table: \"orders\", message: \"duplicate key\" }";
    let expected = [
        "[Order { id: 7, customer: \"Ada\", note: None }]",
        "BadColumn { column: \"id\", problem: \"`String` cannot be read from `int4`\" }",
        "1",
        duplicate,
        "1",
        duplicate,
        "1",
        duplicate,
        "TimedOut(\"a statement took longer than 500ms\")",
        "1",
    ];
    format!("{}\n", expected.join("\n"))
}

/// What `scripted/main.ast` asks until its statement that takes too long.
fn expected_statements() -> Vec<String> {
    let select = "select * from orders where customer = $1";
    let insert = "insert into orders (customer) values ($1)";
    vec![
        "connection".to_owned(),
        format!("{select} ['; drop table orders; --]"),
        format!("{select} [Ada]"),
        format!("{insert} [Ada]"),
        format!("{insert} [twice]"),
        "begin".to_owned(),
        format!("{insert} [Ada]"),
        "commit".to_owned(),
        "begin".to_owned(),
        "savepoint s1".to_owned(),
        format!("{insert} [twice]"),
        "rollback to savepoint s1; release savepoint s1".to_owned(),
        format!("{insert} [Bob]"),
        "commit".to_owned(),
        "begin".to_owned(),
        format!("{insert} [twice]"),
        "rollback".to_owned(),
        "select sleep".to_owned(),
    ]
}

// [PRG-28]
#[test]
fn a_program_asks_a_server_and_takes_back_what_failed() {
    Server::during(|server| {
        assert_eq!(
            printed("scripted/main.ast", &server.url()),
            expected_output()
        );
        let mut asked = server.asked();
        let expected = expected_statements();
        let mut last = asked.split_off(expected.len());
        assert_eq!(asked, expected);
        // The server hears of the stop and of the next connection at about the same time.
        last.sort();
        let insert = "insert into orders (customer) values ($1) [Eve]";
        assert_eq!(last, ["connection", insert, "stop"]);
    });
}

// [PRG-28]
#[test]
fn a_connection_that_cannot_be_made_says_why_without_the_password() {
    let run = |url: &str| {
        let output = asterion(
            &["run", "--target", "native", &program("scripted/main.ast")],
            url,
        );
        assert!(!output.status.success());
        text(&output.stderr)
    };
    let refused = run("postgres://ada:secret@127.0.0.1:1/shop?sslmode=disable");
    assert!(
        refused.contains("no connection to the database: "),
        "{refused}"
    );
    assert!(refused.contains("refused"), "{refused}");
    let wrong = run("postgres://ada:secret@127.0.0.1:port/shop");
    assert!(
        wrong.contains("the port in the address is not a number"),
        "{wrong}"
    );
    assert!(!refused.contains("secret") && !wrong.contains("secret"));
}

/// A program with one connection, which a slow statement uses while a second task waits for it.
const COUNTING: &str = r#"import std/async (Async)
import std/time (Duration)
import std/database (Database, DatabaseError, sql)
import std/database/postgres
import std/system/env (Env)
import std/observe/inspect (Inspect)
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning)
  let url = Env.variable("DATABASE_URL")?
  postgres.connect(url, connections: 1, within: Duration.millis(500), body: fn() {
    print_line(Inspect.usage().databases.debug())
    async.scope(fn(scope) {
      for _ in 0..2 {
        scope.spawn(fn() { let _ = Database.execute(sql"select sleep") })
      }
      Async.sleep(Duration.millis(200))
      print_line(Inspect.usage().databases.debug())
      for line in Inspect.tasks().split("\n") {
        if line.contains("database") { print_line(line) }
      }
    })
  })?
}
"#;

// [PRG-55], [PRG-57]
#[test]
fn a_program_sees_how_much_of_its_connections_it_uses() {
    Server::during(|server| {
        let folder = folder::empty("postgres_counting");
        folder::write(&folder.join("src/main.ast"), COUNTING);
        let url = server.url();
        let path = folder.to_str().unwrap();
        let output = asterion(&["run", "--target", "native", path], &url);
        let errors = text(&output.stderr);
        assert!(output.status.success(), "{errors}");
        let address = url.split(['@', '?']).nth(1).unwrap();
        let numbers = |busy, waiting| {
            format!(
                "[DatabaseUsage {{ address: \"{address}\", connections: 1, busy: {busy}, \
                 waiting: {waiting}, most: 1 }}]\n"
            )
        };
        let printed = text(&output.stdout);
        let rest = printed.strip_prefix(&format!("{}{}", numbers(0, 0), numbers(1, 1)));
        let rest = rest.unwrap_or_else(|| panic!("{printed}"));
        assert!(
            rest.starts_with("tasks 1 and 2 wait for the database, for "),
            "{rest}"
        );
    });
}

/// The executable of a program.
fn built(name: &str, source: &str) -> Vec<u8> {
    let folder = folder::empty(name);
    let file = folder.join("src/main.ast");
    folder::write(&file, source);
    let output = asterion(
        &["build", "--target", "native", folder.to_str().unwrap()],
        "",
    );
    assert!(output.status.success(), "{}", text(&output.stderr));
    folder::read(&folder.join("dist/main"))
}

// [PRG-28]
#[test]
fn only_a_program_that_connects_gets_the_start_program_with_the_client() {
    let start = Path::new(env!("CARGO_BIN_EXE_asterion"));
    let start = |name: &str| folder::read(&start.with_file_name(name));
    let client = built("postgres_client", include_str!("scripted/main.ast"));
    assert!(client.starts_with(&start("asterion-start")));
    let answered = "import std/database (Database, sql)\nimport std/database/driver\n\n\
                    fn main() -> Unit does Console {\n  \
                    let done = driver.answered(fn(_) driver.changed(1)) {\n    \
                    Database.execute(sql\"delete from orders\")\n  }\n  \
                    Console.print_line(done.debug())\n}\n";
    assert!(built("postgres_answered", answered).starts_with(&start("asterion-start-plain")));
}

// [PRG-28]
#[test]
fn a_program_that_connects_cannot_become_javascript() {
    let expected = "error[PKG-03]: `std/database/postgres` works only in native programs";
    for command in ["build", "run"] {
        let output = asterion(
            &[
                command,
                "--target",
                "browser",
                &program("scripted/main.ast"),
            ],
            "",
        );
        assert!(!output.status.success());
        assert!(text(&output.stderr).contains(expected), "{output:?}");
    }
}

// [PRG-28]
#[test]
fn a_program_works_with_a_real_server_if_there_is_one() {
    let Some(url) = real_server() else {
        return;
    };
    let mark = if url.contains('?') { '&' } else { '?' };
    let url = format!("{url}{mark}options=-csearch_path%3Dasterion_test");
    assert_eq!(
        printed("real/main.ast", &url),
        include_str!("real/printed.txt")
    );
}

// [PRG-28]
#[test]
fn dates_go_to_a_real_server_and_back_if_there_is_one() {
    let Some(url) = real_server() else {
        return;
    };
    assert_eq!(
        printed("real/dates.ast", &url),
        include_str!("real/dates.txt")
    );
}

// [PRG-216] [PRG-126]
#[test]
fn arrays_of_any_type_come_back_from_a_real_server_if_there_is_one() {
    let Some(url) = real_server() else {
        return;
    };
    assert_eq!(
        printed("real/arrays.ast", &url),
        include_str!("real/arrays.txt")
    );
}

/// Prints what the log has of connections to a server, first with an address that says that nobody checks who answers.
const UNCHECKED: &str = r#"import std/database (Database, sql)
import std/database/postgres
import std/observe/log
import std/system/env (Env)

fn main() {
  let url = Env.variable("DATABASE_URL")?
  for url in [url.replace("sslmode=disable", "sslmode=no-verify"), url] {
    let (_, entries) = log.collected {
      with postgres.connect(url)?
      let _: i32 = Database.query_one(sql"select 1")?
    }?
    print_line(entries.map(fn(entry) "${entry.level} ${entry.message} ${Debug.debug(entry.fields[1])}").debug())
  }
}
"#;

// [PRG-128], [PRG-299]
#[test]
fn a_server_that_nobody_checks_is_in_the_log_if_there_is_a_real_one() {
    let Some(url) = real_server() else {
        return;
    };
    assert!(url.contains("sslmode=disable"), "{url}");
    let said = "warning postgres: nobody checks who answers as the server \
                reason=\\\"its address says `sslmode=no-verify`\\\"";
    assert_eq!(
        ran("postgres_unchecked", UNCHECKED, &url),
        format!("[\"{said}\"]\n[]\n")
    );
}

/// The address of a real server, if there is one. `just test` prints the answer.
pub(super) fn real_server() -> Option<String> {
    let url = env::var_os("ASTERION_TEST_POSTGRES").map(|url| url.into_string().unwrap());
    let line = if url.is_some() {
        "the tests with a real Postgres ran"
    } else {
        "the tests with a real Postgres were skipped: `ASTERION_TEST_POSTGRES` has no address; \
         `just check-postgres` starts servers for them"
    };
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("postgres-tests.txt");
    folder::write(&file, &format!("{line}\n"));
    url
}

/// Runs a program next to this file with `url`, and gives what it printed.
pub(super) fn ran(name: &str, source: &str, url: &str) -> String {
    let place = folder::empty(name);
    let file = place.join("src/main.ast");
    folder::write(&file, source);
    let output = asterion(&["run", "--target", "native", place.to_str().unwrap()], url);
    assert!(output.status.success(), "{}", text(&output.stderr));
    text(&output.stdout)
}

const CONNECTING: &str = "import std/system/env (Env, EnvError)\n\
                          import std/database (DatabaseError, sql)\n\
                          import std/database/postgres (Postgres, PostgresPool)\n\
                          import std/time (duration)\n\n";

// [PRG-28]
#[test]
fn an_inner_transaction_ends_when_the_outer_one_was_finished_first() {
    Server::during(|server| {
        let body = r#"

fn main() -> Unit does Postgres, Env, Console, Fail[EnvError], Fail[DatabaseError] {
  let url = Env.variable("DATABASE_URL")?
  let pool = Postgres.open(url, 10, duration"5s", duration"30s")?
  let outer = Postgres.begin(pool, None, Standard, false)?
  let inner = Postgres.begin(pool, Some(outer), Standard, false)?
  Postgres.finish(outer)
  match Postgres.run_query(pool, Some(inner), sql"insert into orders (customer) values (${"Ada"})") {
    Ok(_) => Console.print_line("unexpected")
    Err(error) => Console.print_line("${error}")
  }
  Postgres.finish(inner)
  Postgres.close(pool)
}
"#;
        let source = format!("{CONNECTING}{body}");
        let printed = ran("postgres_inner_ended", &source, &server.url());
        assert_eq!(
            printed,
            "the transaction around this one has ended (25P01)\n"
        );
    });
}

// [PRG-127]
#[test]
fn a_transaction_does_not_begin_with_a_statement() {
    Server::during(|server| {
        let body = r#"

fn main() -> Unit does Postgres, Env, Console, Fail[EnvError], Fail[DatabaseError] {
  let url = Env.variable("DATABASE_URL")?
  let pool = Postgres.open(url, 10, duration"5s", duration"30s")?
  match Postgres.run_query(pool, None, sql"begin") {
    Ok(_) => Console.print_line("unexpected")
    Err(error) => Console.print_line("${error}")
  }
  Postgres.close(pool)
}
"#;
        let source = format!("{CONNECTING}{body}");
        let printed = ran("postgres_raw_begin", &source, &server.url());
        let expected = "`begin` is not sent as a statement: `database.transaction` begins a \
                        transaction, keeps it, and takes it back (0A000)\n";
        assert_eq!(printed, expected);
        assert_eq!(server.asked(), ["connection"]);
    });
}

// [PRG-28]
#[test]
fn a_forgotten_transaction_is_taken_back_when_its_last_value_goes() {
    Server::during(|server| {
        let body = r#"import std/async (Async)

fn lose(pool: PostgresPool) -> Unit does Postgres, Fail[DatabaseError] {
  let outer = Postgres.begin(pool, None, Standard, false)?
  Postgres.finish(outer)
  let forgotten = Postgres.begin(pool, None, Standard, false)?
  let _ = forgotten
}

fn main() -> Unit does Postgres, Async, Env, Console, Fail[EnvError], Fail[DatabaseError] {
  let url = Env.variable("DATABASE_URL")?
  let pool = Postgres.open(url, 10, duration"5s", duration"30s")?
  let _ = lose(pool)
  Async.sleep(duration"100ms")
  Postgres.close(pool)
}
"#;
        let source = format!("{CONNECTING}{body}");
        let printed = ran("postgres_forgotten", &source, &server.url());
        assert_eq!(printed, "");
        let asked = server.asked();
        assert!(asked.iter().any(|asked| asked == "rollback"), "{asked:?}");
    });
}

// [PRG-28]
#[test]
fn a_rejected_statement_does_not_show_its_detail_in_the_text() {
    Server::during(|server| {
        let body = r#"

fn main() -> Unit does Postgres, Env, Console, Fail[EnvError], Fail[DatabaseError] {
  let url = Env.variable("DATABASE_URL")?
  let pool = Postgres.open(url, 10, duration"5s", duration"30s")?
  match Postgres.run_query(pool, None, sql"insert into orders (customer) values (${"rejected"})") {
    Ok(_) => Console.print_line("unexpected")
    Err(error) => Console.print_line("${error}")
  }
  Postgres.close(pool)
}
"#;
        let source = format!("{CONNECTING}{body}");
        let printed = ran("postgres_rejected", &source, &server.url());
        assert_eq!(printed, "refused (P0001)\n");
    });
}
