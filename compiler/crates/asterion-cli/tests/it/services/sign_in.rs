//! What `std/web/oauth` and `std/web/sessions` do (PRG-71, PRG-72, and PRG-270 to PRG-284), on the native target.
//! `sign_in/programs` has ten programs as people write them, with a test in each, and `sign_in/checks` does the same
//! with the provider for tests and with a real one.
//!
//! The second needs `ASTERION_TEST_KEYCLOAK`, the address of a Keycloak with the realm of `sign_in/realm.json`.
//! `just check-sign-in` starts one, and the last lines of `just test` say whether these tests ran. Needs the start
//! programs next to `asterion`: `just runtime`.

use std::env;
use std::path::Path;
use std::process::Command;

use crate::files::folder;

/// What `asterion` prints when it does this with a program of the folder `sign_in`.
fn printed(command: &str, program: &str, arguments: &[&str]) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/sign_in");
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args([command, "--target", "native"])
        .arg(folder.join(program))
        .args(arguments)
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let failure = String::from_utf8_lossy(&output.stderr);
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{text}{failure}");
    text
}

/// The address of a real Keycloak, if there is one. `just test` prints whether there is.
fn keycloak() -> Option<String> {
    let url = env::var_os("ASTERION_TEST_KEYCLOAK").map(|url| url.into_string().unwrap());
    let line = if url.is_some() {
        "the tests with a real Keycloak ran"
    } else {
        "the tests with a real Keycloak were skipped: `ASTERION_TEST_KEYCLOAK` has no address; \
         `just check-sign-in` starts one"
    };
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sign-in-tests.txt");
    folder::write(&file, &format!("{line}\n"));
    url
}

// [PRG-71], [PRG-72], [PRG-274], [PRG-275], [PRG-283]
#[test]
fn ten_programs_with_sessions_and_accounts_work() {
    let text = printed("test", "programs", &[]);
    assert!(text.ends_with("10 of 10 tests passed\n"), "{text}");
}

// [PRG-284]
#[test]
fn a_provider_for_tests_does_what_the_checks_say() {
    let text = printed("run", "checks", &["memory"]);
    assert_eq!(text, include_str!("sign_in/checks.txt"));
}

/// What both parts of the checks print: that about people who sign in, whose last line comes at the end, and that
/// about programs.
fn parts_of_checks() -> (String, &'static str) {
    let all = include_str!("sign_in/checks.txt");
    let (people, rest) = all.split_at(all.find("five tasks renew").unwrap());
    let (programs, last) = rest.split_at(rest.find("on another machine").unwrap());
    (format!("{people}{last}"), programs)
}

// [PRG-284]
#[test]
fn a_real_keycloak_signs_people_in_as_the_provider_for_tests_does() {
    if let Some(url) = keycloak() {
        let text = printed("run", "checks", &[&url, "people"]);
        assert_eq!(text, parts_of_checks().0);
    }
}

// [PRG-284]
#[test]
fn a_real_keycloak_gives_programs_the_tokens_of_the_provider_for_tests() {
    if let Some(url) = keycloak() {
        let text = printed("run", "checks", &[&url, "programs"]);
        assert_eq!(text, parts_of_checks().1);
    }
}

// [PRG-277]
#[test]
fn a_real_keycloak_can_change_its_key_while_tokens_are_in_use() {
    if let Some(url) = keycloak() {
        let text = printed("run", "checks", &[&url, "keys"]);
        assert_eq!(
            text,
            "with the old key true true, and with the new one true\n"
        );
    }
}

// [PRG-271], [PRG-277], [PRG-281], [EFF-33]
#[test]
fn tasks_that_wait_for_a_provider_or_a_store_do_not_wait_for_each_other() {
    let text = printed("run", "slow.ast", &[]);
    let expected = [
        "a session for each in Redis: true",
        "the same token for all: true, asked 1 times",
        "another one for each: true, asked 6 times",
        "requests with it: true, asked 6 times",
        "",
    ];
    assert_eq!(text, expected.join("\n"));
}
