//! `asterion completions`.

use std::process::Command;

use crate::program;

/// What bash offers for `line`, after it read what `asterion completions bash` prints.
fn offered(line: &str) -> String {
    let script = r#"
        eval "$("$1" completions bash)"
        read -ra COMP_WORDS <<<"$2"
        if [[ "$2" == *" " ]]; then COMP_WORDS+=(""); fi
        COMP_CWORD=$((${#COMP_WORDS[@]} - 1))
        [[ "$(complete -p "$COMP_WORDS")" =~ -F\ ([^ ]+) ]]
        "${BASH_REMATCH[1]}" "$COMP_WORDS" "${COMP_WORDS[-1]}" "${COMP_WORDS[-2]}"
        echo "${COMPREPLY[*]}"
    "#;
    let asterion = env!("CARGO_BIN_EXE_asterion");
    let output = Command::new("bash")
        .args(["-c", script, "bash", asterion, line])
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

// [CMD-07]
#[test]
fn both_names_are_completed_with_their_commands_and_options() {
    assert_eq!(offered("ast te"), "test");
    assert_eq!(offered("asterion test --cov"), "--coverage");
    assert_eq!(offered("ast completions z"), "zsh");
    assert!(offered("ast ").contains("check run test"));
    // What is not for people is not offered.
    for shell in ["bash", "zsh", "fish"] {
        let output = program::asterion(&["completions", shell]);
        let script = String::from_utf8(output.stdout).unwrap();
        assert!(
            script.contains("coverage") && !script.contains("keep-while-open"),
            "{shell}"
        );
    }
    let other = program::asterion(&["completions", "cmd"]);
    assert_eq!(other.status.code(), Some(2));
}
