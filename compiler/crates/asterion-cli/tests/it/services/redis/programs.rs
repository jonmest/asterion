//! What `std/database/redis` does (PRG-250 to PRG-259), on the native target. `checks/main.ast` and the
//! ten programs in `programs` run with the server in memory, and `trouble.ast` with one of the tests that
//! says nothing, closes connections, or sends something wrong.
//!
//! With `ASTERION_TEST_REDIS`, the address of a real server such as `redis://127.0.0.1:6379`, whose
//! databases 1 to 3 are emptied, the first two run with it as well, and thousands of random commands are
//! compared with the server in memory. `just check-redis` starts servers for them, and the last lines of
//! `just test` say whether these tests ran. Needs the start programs next to `asterion`: `just runtime`.

use std::env;
use std::path::Path;
use std::process::{Command, Output};

use super::server::Server;
use crate::files::folder;

/// Runs a program of the folder `redis`.
fn run(program: &str, arguments: &[&str]) -> Output {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/redis");
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args([
            "run",
            "--target",
            "native",
            folder.join(program).to_str().unwrap(),
        ])
        .args(arguments)
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap()
}

/// What a program prints.
fn printed(program: &str, arguments: &[&str]) -> String {
    let output = run(program, arguments);
    let failure = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{failure}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The address of a database of a real server, if there is one. Each test has a database of its own,
/// because they run at the same time and empty it. `redis.in_test` takes the first ones that are free, from 1 on, so
/// the other tests have the last ones. `just test` prints whether there is a server.
fn real_server(database: usize) -> Option<String> {
    let url = env::var_os("ASTERION_TEST_REDIS").map(|url| url.into_string().unwrap());
    let line = if url.is_some() {
        "the tests with a real Redis ran"
    } else {
        "the tests with a real Redis were skipped: `ASTERION_TEST_REDIS` has no address; \
         `just check-redis` starts servers for them"
    };
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("redis-tests.txt");
    folder::write(&file, &format!("{line}\n"));
    url.map(|url| format!("{url}/{database}"))
}

// [PRG-258]
#[test]
fn everything_works_with_a_server_in_memory() {
    assert_eq!(printed("checks", &["memory"]), include_str!("checks.txt"));
}

// [PRG-258]
#[test]
fn each_test_has_a_database_of_its_own_if_there_is_a_server() {
    let Some(server) = real_server(0) else { return };
    let (is_right, said) = tested(Some(&server));
    assert!(is_right && said.contains("5 of 5 tests passed"), "{said}");
}

// [PRG-258]
#[test]
fn a_test_that_has_no_redis_says_how_to_start_one() {
    let (is_right, said) = tested(None);
    assert!(!is_right && said.contains("0 of 5 tests passed"), "{said}");
    for line in [
        "docker run --rm --detach --publish 127.0.0.1:6380:6379 redis:8-alpine redis-server",
        "export TEST_REDIS_URL='redis://127.0.0.1:6380'",
    ] {
        assert!(said.contains(line), "{said}");
    }
}

/// Runs the tests in `own` with this address in `TEST_REDIS_URL`: whether they passed, and what was said.
fn tested(url: Option<&str>) -> (bool, String) {
    let tests = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/it/services/redis/own/names_test.ast"
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    command.args(["test", tests]).env_remove("ASTERION_RUNTIME");
    match url {
        Some(url) => command.env("TEST_REDIS_URL", url),
        None => command.env_remove("TEST_REDIS_URL"),
    };
    let output = command.output().unwrap();
    let said = [output.stdout, output.stderr].concat();
    (
        output.status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

// [PRG-250]
#[test]
fn a_real_redis_does_the_same_as_the_one_in_memory() {
    if let Some(server) = real_server(13) {
        assert_eq!(printed("checks", &[&server]), include_str!("checks.txt"));
    }
}

// [PRG-256]
#[test]
fn an_entry_that_goes_while_somebody_works_on_it_is_done_with_a_real_redis() {
    if let Some(server) = real_server(12) {
        assert_eq!(printed("removed.ast", &[&server]), "[\"first\"]\n");
    }
}

// [PRG-250]
#[test]
fn ten_programs_work_with_a_server_in_memory() {
    assert_eq!(
        printed("programs", &["memory"]),
        include_str!("programs.txt")
    );
}

// [PRG-250]
#[test]
fn ten_programs_work_with_a_real_redis() {
    if let Some(server) = real_server(14) {
        assert_eq!(
            printed("programs", &[&server]),
            include_str!("programs.txt")
        );
    }
}

/// Compares 100 programs with random commands from this seed on. All of them together would take longer than a test may,
/// because nearly all of the time is waiting for the server.
fn compare_random_commands(database: usize, first: &str) {
    if let Some(server) = real_server(database) {
        assert_eq!(
            printed("random.ast", &[&server, first, "100"]),
            "100 programs, 0 differ\n"
        );
    }
}

// [PRG-258]
#[test]
fn random_commands_do_the_same_in_a_real_redis_and_in_memory() {
    compare_random_commands(15, "1");
}

// [PRG-258]
#[test]
fn more_random_commands_do_the_same_in_a_real_redis_and_in_memory() {
    compare_random_commands(11, "101");
}

// [PRG-252]
#[test]
fn a_failure_says_what_is_known_when_the_connection_is_bad() {
    Server::during(|server| {
        server.is_visited_by_one();
        assert_eq!(
            printed("trouble.ast", &[&server.url()]),
            include_str!("trouble.txt")
        );

        // What changes something is sent once, whatever happened to it.
        let commands = server.commands();
        let sent = |text: &str| commands.iter().filter(|command| *command == text).count();
        let once = ["incr cut", "incr mute", "incr once"].map(sent);
        assert_eq!((once, sent("get once")), ([1, 1, 1], 2));
    });
}

// [PRG-259], [EFF-33]
#[test]
fn questions_that_somebody_looks_at_run_at_the_same_time() {
    Server::during(|server| {
        assert_eq!(
            printed("observed.ast", &[&server.url()]),
            "at the same time\n"
        );
    });
}
