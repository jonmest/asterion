//! `asterion explain`, and the program without a command.

use crate::program;

#[test]
fn explain_prints_the_rule() {
    let output = program::asterion(&["explain", "mode-41"]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success());
    assert!(
        text.starts_with("MODE-41\n\nFunctions as arguments"),
        "{text}"
    );
}

#[test]
fn explain_rejects_unknown_rules() {
    let output = program::asterion(&["explain", "MODE-999"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("no rule `MODE-999`")
    );
}

#[test]
fn no_command_shows_help() {
    let output = program::asterion(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("explain")
    );
}
