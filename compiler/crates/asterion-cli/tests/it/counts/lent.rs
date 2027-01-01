//! A function reads a value while code that it runs gives the variable with the value another one (ARC-14, MODE-20).
//!
//! `a = sorted(a, fn(n) { a = a.push(0); n })` freed the array while `sorted` still read it: the variable is in a
//! cell that the closure shares, and the call only borrowed what is in it. The programs here do this with arrays,
//! texts, maps, records, fields, and elements, through closures, clauses, deferred code, loops, and tasks. Needs the
//! runtime library next to `asterion`: `just runtime`.

use std::path::Path;
use std::process::{Command, Output};

use crate::commands;

/// How many references at most a program of these needs because of a cell.
const MOST: usize = 200;

/// Runs a program of the folder `lent` with these variables in the environment.
fn run(program: &str, target: &str, variables: &[(&str, &str)]) -> Output {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/it/counts/lent")
        .join(program);
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", target, file.to_str().unwrap()])
        .env_remove("ASTERION_CHECK_MIR")
        .env_remove("ASTERION_COUNT_SLIP")
        .envs(variables.iter().copied())
        .output()
        .unwrap()
}

/// What a program writes on both targets. The native one writes over the memory that it frees.
fn written(program: &str) -> String {
    let native = commands::outcome(&run(program, "native", &[("ASTERION_CHECK_OBJECTS", "2")]));
    assert_eq!(native.code, Some(0), "{}", native.errors);
    let browser = commands::outcome(&run(program, "browser", &[]));
    assert_eq!(native.output, browser.output, "{program}");
    native.output
}

// [ARC-14], [MODE-20]
#[test]
fn a_value_stays_while_a_function_reads_it_and_its_closure_changes_the_variable() {
    assert_eq!(
        written("sort_by.ast"),
        "no closure around: [1, 2, 3]\nresult elsewhere: [1, 2, 3]\na new array: [1, 2, 3]\n"
    );
    assert_eq!(written("own_copy.ast"), "own copy of sort_by: [1, 2, 3]\n");
}

// [ARC-14], [MODE-20], [EFF-04], [EXP-35]
#[test]
fn every_kind_of_value_stays_whatever_code_changes_the_variable() {
    assert_eq!(written("shared.ast"), include_str!("lent/shared.txt"));
}

// [ARC-14], [EFF-33]
#[test]
fn a_value_stays_while_a_clause_waits_that_tasks_share() {
    assert_eq!(written("tasks.ast"), "12 3\n5\n1\n7\n");
}

/// The clause of `Ask` starts a fiber for its own `handle`, and gives it the handlers that it has itself. After the clause
/// came to its call, the function lets go of the clause, and nobody else had these handlers.
// [ARC-14], [EFF-12]
#[test]
fn the_handlers_of_a_clause_stay_while_a_handle_in_it_goes_on() {
    assert_eq!(
        written("handlers.ast"),
        "20: notes 4, noted 8, rest 18, rest 19\n"
    );
}

/// A map lends what it gives, and each value here is needed for longer than it is in the map.
// [ARC-14], [TYP-91]
#[test]
fn a_value_stays_when_its_map_changes_or_goes() {
    assert_eq!(written("given.ast"), include_str!("lent/given.txt"));
}

/// The scope is the only one that has the handlers, and its tasks and what they call only borrow them.
// [ARC-14], [EFF-21], [EFF-36]
#[test]
fn the_handlers_of_a_scope_stay_until_its_last_task_has_ended() {
    let line = "7 21 no more 2478: 420 true true 264\n";
    assert_eq!(written("scopes.ast"), line.repeat(5));
}

// [TYP-91], [ARC-14]
#[test]
fn a_map_is_as_it_was_for_everybody_else_whatever_the_function_of_update_does() {
    assert_eq!(written("updated.ast"), include_str!("lent/updated.txt"));
}

/// The map is in a field, in an element, or in a variable that a closure or a clause shares.
// [TYP-91], [ARC-14]
#[test]
fn a_map_in_a_state_is_as_it_was_for_everybody_else_whatever_the_function_of_update_does() {
    assert_eq!(written("groups.ast"), include_str!("lent/groups.txt"));
}

/// Somebody else has the old value, or a position is another one the second time.
// [EXP-07], [ARC-14]
#[test]
fn a_step_on_a_field_or_an_element_changes_nothing_that_somebody_else_has() {
    assert_eq!(written("steps.ast"), include_str!("lent/steps.txt"));
}

// [EXP-07], [ARC-19]
#[test]
fn a_match_after_the_change_reads_the_variable_beside_the_empty_place() {
    assert_eq!(written("arms.ast"), include_str!("lent/arms.txt"));
}

/// The counts leave out one reference at a time that a value needs because a cell can change, or because what it is a
/// part of goes away. The check has to refuse each of these programs without running it.
// [ARC-19], [MODE-20]
#[test]
fn the_check_of_mir_finds_each_reference_that_is_left_out() {
    let build = |slip: &str| {
        let variables = [("ASTERION_COUNT_SLIP", slip), ("ASTERION_DEBUG_MIR", "1")];
        commands::outcome(&run("shared.ast", "native", &variables)).errors
    };
    let right = build("none");
    let mut found = 0;
    for number in 0..MOST {
        let errors = build(&format!("borrow-{number}"));
        if errors == right {
            break;
        }
        assert!(
            errors.contains("the compiler made a mistake: the check of MIR"),
            "the check does not see that reference {number} is left out"
        );
        found += 1;
    }
    assert!(found > 20 && found < MOST, "{found}");
}
