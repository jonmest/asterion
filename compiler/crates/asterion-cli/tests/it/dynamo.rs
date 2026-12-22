//! A program that uses `DynamoDB` (PRG-32) against a real server: `amazon/dynamodb-local`, or AWS.
//! What the client sends and how it reads the answers is tested in `tests/conformance/`, without a
//! server.

use std::env;
use std::path::Path;
use std::process::Command;

/// Runs only when `ASTERION_TEST_DYNAMODB` holds the address of a `DynamoDB`, in which it makes the
/// table `asterion_test_visits`. The keys and the region are those of the environment, and any
/// others do for one for tests.
// [PRG-32]
#[test]
fn a_program_works_with_a_real_server_if_there_is_one() {
    let Some(address) = env::var_os("ASTERION_TEST_DYNAMODB") else {
        return;
    };
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/dynamo/real/main.ast");
    for target in ["javascript", "native"] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
        command.args(["run", "--target", target]).arg(&folder);
        for (name, other) in [
            ("AWS_REGION", "eu-north-1"),
            ("AWS_ACCESS_KEY_ID", "test"),
            ("AWS_SECRET_ACCESS_KEY", "test"),
        ] {
            command.env(name, env::var_os(name).unwrap_or(other.into()));
        }
        let output = command
            .env("AWS_ENDPOINT_URL_DYNAMODB", &address)
            .env_remove("ASTERION_RUNTIME")
            .output()
            .unwrap();
        let problem = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{target}: {problem}");
        let printed = String::from_utf8_lossy(&output.stdout);
        assert_eq!(printed, include_str!("dynamo/real/printed.txt"), "{target}");
    }
}
