//! A program that gets too few addresses for the memory that it hands out itself. It runs on, but its objects are not
//! checked then without a word. Needs the runtime library next to `asterion`: `just runtime`.

use std::process::Command;

use crate::commands;
use crate::files::folder;

/// Runs a program that may use 8 GiB of addresses.
fn with_few_addresses(name: &str, checked: Option<&str>) -> commands::Outcome {
    let folder = folder::empty(&format!("few_addresses_{name}"));
    folder::write(
        &folder.join("main.ast"),
        "fn main() { print_line([1, 2].debug()) }\n",
    );
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native", "main.ast"])
        .current_dir(&folder)
        .output();
    let built = commands::outcome(&built.unwrap());
    assert_eq!(built.code, Some(0), "{}", built.errors);
    let mut run = Command::new("sh");
    run.args(["-c", "ulimit -v 8388608 && exec dist/main"])
        .current_dir(&folder)
        .env_remove("ASTERION_CHECK_OBJECTS");
    if let Some(checked) = checked {
        run.env("ASTERION_CHECK_OBJECTS", checked);
    }
    commands::outcome(&run.output().unwrap())
}

// [ARC-19]
#[test]
fn a_program_without_enough_addresses_runs_but_says_that_it_cannot_check_its_objects() {
    for (name, unchecked) in [("unset", None), ("off", Some("0"))] {
        let ran = with_few_addresses(name, unchecked);
        assert_eq!(
            (ran.code, &*ran.output, &*ran.errors),
            (Some(0), "[1, 2]\n", "")
        );
    }
    for checked in ["1", "2"] {
        let ran = with_few_addresses(checked, Some(checked));
        assert_eq!((ran.code, &*ran.output), (Some(101), ""));
        assert!(
            ran.errors
                .starts_with("error: `ASTERION_CHECK_OBJECTS` is set, but"),
            "{}",
            ran.errors
        );
    }
}
