//! What `std/redis` does (PRG-69). `redis/checks/main.ast` runs with the server in memory, and also
//! with a real one if `ASTERION_TEST_REDIS` holds its address, such as `redis://127.0.0.1:6379/9`,
//! whose database is emptied. Both have to print the same. Needs the start programs next to
//! `asterion`: `just runtime`.

use std::env;
use std::path::Path;
use std::process::Command;

/// What the program prints.
const EXPECTED: &str = include_str!("redis/checks.txt");

/// What the program prints with a server.
fn printed(server: &str) -> String {
    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/redis/checks");
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", program.to_str().unwrap()])
        .arg(server)
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let failure = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{failure}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

// [PRG-69]
#[test]
fn a_program_does_the_same_with_a_server_in_memory() {
    assert_eq!(printed("memory"), EXPECTED);
}

// [PRG-69]
#[test]
fn a_program_does_the_same_with_a_real_server_if_there_is_one() {
    if let Some(server) = env::var_os("ASTERION_TEST_REDIS") {
        assert_eq!(printed(server.to_str().unwrap()), EXPECTED);
    }
}
