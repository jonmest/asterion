//! The command line itself: no command, a mistyped one, and `asterion --version`.

use crate::program;

#[test]
fn no_command_shows_help() {
    let output = program::asterion(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Usage: asterion")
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

// [ARC-22]
#[test]
fn a_wrong_value_of_an_option_sends_no_command_to_the_terminal() {
    for arguments in [
        ["build", "--target", "\u{1b}[31mred"],
        ["test", "--seed", "\u{1b}[31mred"],
        ["check", "--color", "\u{1b}[31mred"],
    ] {
        let output = program::asterion(&arguments);
        let text = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(text.contains("\\u{1b}[31mred"), "{text}");
        assert!(!text.contains('\u{1b}'), "{text}");
    }
}

// [CMD-09]
#[test]
fn a_mistyped_command_does_nothing_and_says_what_was_meant() {
    let output = program::asterion(&["tset"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "error: there is no command `tset`: did you mean `test`?\n\
         `asterion --help` shows what there is\n"
    );
}
