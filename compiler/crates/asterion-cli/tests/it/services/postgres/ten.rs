//! Ten things that services do with a database, as programs against a real server: orders that take
//! from a stock, messages that come again, transfers, large files in and out, workers with a queue,
//! searches with conditions that come and go, and what the log and the measurements say about it.

use std::path::Path;
use std::process::{Command, Output};

use super::programs::{printed, program, real_server, text};

const PRINTED: &str = "\
[{\"id\":2,\"text\":\"cups\"},{\"id\":1,\"text\":\"tea\"}]
look: ; first: first; second: second
1000000 rows, less than 60 MB more: true
slow statement: [rows=1, sql=\"select pg_sleep(0.2), $1::text\"]
select false false
insert true true
transaction false true
database_failures_total{statement=\"insert\",failure=\"Violated\"} 1.0
database_statement_duration_seconds_count{statement=\"select\"} 1
database_transaction_duration_seconds_count 1
database_wait_duration_seconds_count 2
";

// [PRG-28], [PRG-215], [PRG-218], [PRG-223], [PRG-224]
#[test]
fn a_service_listens_reads_a_large_table_and_is_watched_if_there_is_a_server() {
    let Some(url) = real_server() else {
        return;
    };
    assert_eq!(printed("ten/main.ast", &url), PRINTED);
}

// [PRG-215], [PRG-216], [PRG-217], [PRG-219], [PRG-220], [PRG-221], [PRG-222], [PRG-224], [PRG-271]
#[test]
fn each_test_of_a_service_has_a_database_of_its_own_if_there_is_a_server() {
    let Some(url) = real_server() else {
        return;
    };
    let output = tested(Some(&url));
    let said = text(&output.stdout) + &text(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(said.contains("13 of 13 tests passed"), "{said}");
}

// [PRG-224]
#[test]
fn the_example_that_keeps_events_passes_all_tests_if_there_is_a_server() {
    let Some(url) = real_server() else {
        return;
    };
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/app_registry");
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("test")
        .arg(example)
        .env_remove("ASTERION_RUNTIME")
        .env("TEST_POSTGRES_URL", url)
        .output()
        .unwrap();
    let said = text(&output.stdout) + &text(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(
        said.contains("ok logs_test: logs in Postgres answer like the core"),
        "{said}"
    );
}

// [PRG-224]
#[test]
fn a_test_that_has_no_server_says_how_to_start_one() {
    let output = tested(None);
    let said = text(&output.stdout) + &text(&output.stderr);
    assert!(!output.status.success());
    assert!(said.contains("0 of 13 tests passed"), "{said}");
    for line in [
        "docker run --rm --detach --publish 127.0.0.1:5433:5432 --env POSTGRES_PASSWORD=test ",
        "export TEST_POSTGRES_URL='postgres://postgres:test@127.0.0.1:5433/postgres?sslmode=disable'",
    ] {
        assert!(said.contains(line), "{said}");
    }
}

/// Runs the tests of `ten/tests.ast` with this address in `TEST_POSTGRES_URL`.
fn tested(url: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    command.args(["test", &program("ten/tests.ast")]);
    command.env_remove("ASTERION_RUNTIME");
    if let Some(url) = url {
        command.env("TEST_POSTGRES_URL", url);
    } else {
        command.env_remove("TEST_POSTGRES_URL");
    }
    command.output().unwrap()
}
