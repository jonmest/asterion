//! What nobody reads is not made, and what somebody reads is not forgotten (ARC-11, ARC-19).
//!
//! The analysis looks at the whole program. If it took a value for one that nobody reads though somebody does, the code
//! would read an object where there is zero. So a debug build can be told to make this mistake with each value in turn,
//! and the check of MIR has to refuse the program, or the program has to do the same as before. Needs the runtime library
//! next to `asterion`: `just runtime`.

use std::path::Path;
use std::process::Command;
use std::thread;

use crate::commands::{self, Outcome};

fn run(program: &str, slip: &str) -> Outcome {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/it/counts/lent")
        .join(program);
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", file.to_str().unwrap()])
        .env_remove("ASTERION_CHECK_MIR")
        .env("ASTERION_COUNT_SLIP", slip)
        .env("ASTERION_DEBUG_MIR", "1")
        .output();
    commands::outcome(&ran.unwrap())
}

/// What happened to a program with a value forgotten.
#[derive(Debug, PartialEq, Eq)]
enum Forgotten {
    /// There is no such value, or it changes nothing.
    Nothing,
    /// The check of MIR refused the program.
    Refused,
    /// It does the same as before: only a part of its callers passes zero, or none.
    Same,
    /// Nobody noticed that it does something else.
    Wrong,
}

/// Forgets the first `count` values of a program, one in each run.
fn forget_each(program: &str, count: usize) -> Vec<Forgotten> {
    let right = run(program, "none");
    assert_eq!(right.code, Some(0), "{}", right.errors);
    let forget = |number: usize| {
        let ran = run(program, &format!("unread-{number}"));
        if ran
            .errors
            .contains("the compiler made a mistake: the check of MIR")
        {
            Forgotten::Refused
        } else if ran.errors == right.errors {
            Forgotten::Nothing
        } else if (ran.code, &ran.output) == (right.code, &right.output) {
            Forgotten::Same
        } else {
            Forgotten::Wrong
        }
    };
    let numbers: Vec<usize> = (0..count).collect();
    let forget = &forget;
    let all = numbers.chunks(16).flat_map(|numbers| {
        thread::scope(|scope| {
            let running: Vec<_> = (numbers.iter())
                .map(|number| scope.spawn(move || forget(*number)))
                .collect();
            running
                .into_iter()
                .map(|one| one.join().unwrap())
                .collect::<Vec<Forgotten>>()
        })
    });
    all.collect()
}

// [ARC-19]
#[test]
fn a_value_that_is_forgotten_does_no_harm_or_is_found_by_the_check_of_mir() {
    for (program, values, refused) in [("shared.ast", 96, 5), ("handlers.ast", 16, 0)] {
        let all = forget_each(program, values);
        let count = |kind| all.iter().filter(|one| **one == kind).count();
        assert_eq!(count(Forgotten::Wrong), 0, "{program}: {all:?}");
        assert!(count(Forgotten::Refused) >= refused, "{program}: {all:?}");
        assert!(count(Forgotten::Same) > 0, "{program}: {all:?}");
    }
}
