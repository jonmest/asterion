use std::process::{Command, Output};

fn asterion(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(arguments)
        .output()
        .unwrap()
}

#[test]
fn explain_prints_the_rule() {
    let output = asterion(&["explain", "mode-09"]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success());
    assert!(
        text.starts_with("MODE-09\n\nUsing a `unique` binding"),
        "{text}"
    );
}

#[test]
fn explain_rejects_unknown_rules() {
    let output = asterion(&["explain", "MODE-999"]);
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
    let output = asterion(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("explain")
    );
}
