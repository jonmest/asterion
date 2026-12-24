//! Passwords in the addresses of other services, which are in no message, log, trace, or number.

use std::fs;
use std::process::Command;

use crate::files::folder;

// [PRG-17], [PRG-125], [PRG-174], [PRG-192], [PRG-253]
#[test]
fn a_password_in_an_address_is_in_nothing_that_a_program_shows() {
    let folder = folder::empty("web_passwords");
    let program = include_str!("passwords/main.ast");
    fs::write(folder.join("src/main.ast"), program).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", folder.to_str().unwrap()])
        .output()
        .unwrap();
    let log = String::from_utf8(output.stderr).unwrap();
    let printed = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success(), "{printed}{log}");

    let count = |start: &str| {
        let lines = printed.lines();
        lines.filter(|line| line.starts_with(start)).count()
    };
    // Six addresses of each kind, and two kinds for HTTP and for Redis.
    let kinds = [
        "http: ",
        "call: ",
        "answer: ",
        "postgres: ",
        "redis: ",
        "connection: ",
        "storage: ",
        "dynamo: ",
        "proxy ",
        "spans: ",
    ];
    assert_eq!(kinds.map(count), [12, 12, 24, 6, 12, 1, 6, 6, 6, 1]);
    assert!(printed.contains("url.full=http://127.0.0.1:1/shop"));
    // Each request has one entry with the reason, treated or not.
    let has_reason =
        |line: &&str| line.contains(r#""status":503"#) || line.contains(r#""status":500"#);
    let reasons = log.lines().filter(has_reason);
    assert_eq!(
        reasons
            .filter(|line| line.contains(r#""failure":"#))
            .count(),
        24
    );

    for (place, text) in [("printed", &printed), ("in the log", &log)] {
        let shown = text.lines().find(|line| line.contains("secret"));
        assert_eq!(shown, None, "{place}");
    }
}
