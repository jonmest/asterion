//! `asterion explain`, `asterion --version`, and the program without a command.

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
fn explain_shows_a_wrong_and_a_right_program_first() {
    let output = program::asterion(&["explain", "EFF-06"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let start = "EFF-06\n\nThe Type Does Not Say What the Function Does\nWrong:\n\n```ml\n";
    assert!(text.starts_with(start), "{text}");
    let (example, rule) = text.split_once("\n\nThe rule:\n").unwrap();
    assert!(
        example.contains("does Console, Fail[ParseError] {"),
        "{text}"
    );
    assert!(rule.contains("SHALL NOT"), "{text}");
    assert!(!text.contains("<!--"), "{text}");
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

// [ARC-30]
#[test]
fn the_version_says_what_asterion_was_built_from() {
    let output = program::asterion(&["--version"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let start = concat!("asterion ", env!("CARGO_PKG_VERSION"), " (");
    assert!(output.status.success());
    assert!(text.starts_with(start) && text.ends_with(")\n"), "{text}");
}
