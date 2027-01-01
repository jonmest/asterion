//! Runs programs whose tasks run on all processor cores many times natively, and checks that each
//! run prints what JavaScript prints, with the lines in any order, and ends the same (EFF-32). The
//! runtime library marks every object (`ASTERION_CHECK_OBJECTS=2`), so a count that two threads
//! changed at once shows up as an object that was freed too early or is left alive. Needs the
//! runtime library next to `asterion`: `just runtime`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::program;

/// How many times each program runs natively.
const RUNS: usize = 25;

/// The folder of the program `name`, below `parallel`.
fn folder(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/it/parallel")
        .join(name)
}

/// Builds the program into a folder of its own, and gives back the executable.
fn build(name: &str) -> PathBuf {
    let copy = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("parallel-{name}"));
    fs::remove_dir_all(&copy).ok();
    fs::create_dir_all(&copy).unwrap();
    fs::copy(folder(name).join("main.ast"), copy.join("main.ast")).unwrap();
    let built = program::asterion(&["build", "--target", "native", copy.to_str().unwrap()]);
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{errors}");
    copy.join("dist/main")
}

/// The lines of standard output, sorted, and the exit code.
fn seen(output: &Output) -> (Vec<String>, Option<i32>) {
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    lines.sort();
    (lines, output.status.code())
}

/// Runs the program on JavaScript once and natively `RUNS` times, and fails with the first run
/// that differs.
fn same_in_every_run(name: &str) {
    same_in_runs(name, RUNS);
}

/// The same with another number of native runs, for a program that waits.
fn same_in_runs(name: &str, runs: usize) {
    let expected =
        program::asterion(&["run", "--target", "browser", folder(name).to_str().unwrap()]);
    let expected = seen(&expected);
    let executable = build(name);
    for run in 0..runs {
        let output = Command::new(&executable)
            .env("ASTERION_CHECK_OBJECTS", "2")
            .output()
            .unwrap();
        assert_eq!(
            seen(&output),
            expected,
            "run {run} of {name}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

// [EFF-32]
#[test]
fn tasks_that_pass_values_on_all_cores_do_what_javascript_does() {
    same_in_every_run("messages");
}

// [EXP-48]
#[test]
fn a_task_that_runs_out_of_stack_on_another_thread_panics() {
    same_in_every_run("deep");
}

/// The calls that a panic about a full stack lists, however its message explains it.
fn calls_of_full_stack(errors: &str) -> &str {
    let (message, calls) = errors.split_once('\n').unwrap_or_default();
    assert!(
        message.starts_with("panic: the program ran out of stack"),
        "{errors}"
    );
    calls
}

/// JavaScript finds keys by their order, which needs no stack, so this is only about the native target.
// [EXP-48], [TYP-91]
#[test]
fn a_key_that_is_too_deep_for_the_stack_of_its_task_panics() {
    let output = Command::new(build("deep_keys"))
        .env("ASTERION_CHECK_OBJECTS", "2")
        .output()
        .unwrap();
    let printed = vec!["compared: true".to_owned()];
    assert_eq!(seen(&output), (printed, Some(101)));
    let errors = String::from_utf8_lossy(&output.stderr);
    let calls = "  main.ast:4 in Chain._hash\n  ... the same call many more times\n  main.ast:6 in \
                 Named._hash\n  main.ast:21 in a function in main\n";
    assert!(calls_of_full_stack(&errors).starts_with(calls), "{errors}");
}

/// The lock of the output must be free then. JavaScript has another number of calls until its stack is full.
// [EFF-35], [EXP-48]
#[test]
fn other_tasks_print_after_one_ran_out_of_stack_while_it_printed() {
    let executable = build("prints_until_full");
    for check in ["0", "2"] {
        let output = Command::new(&executable)
            .env("ASTERION_CHECK_OBJECTS", check)
            .output()
            .unwrap();
        let (mut lines, code) = seen(&output);
        lines.retain(|line| line != "deep");
        let cleaned: Vec<_> = (0..10).map(|n| format!("cleaned {n}")).collect();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!((lines, code), (cleaned, Some(101)), "{errors}");
        let calls = calls_of_full_stack(&errors);
        assert!(calls.starts_with("  main.ast:7 in deeper\n"), "{errors}");
    }
}

// [EFF-33]
#[test]
fn clauses_that_tasks_on_all_cores_share_take_turns() {
    same_in_every_run("turns");
}

// [EFF-33]
#[test]
fn a_task_that_takes_turns_without_a_pause_keeps_out_no_other_one() {
    let executable = build("turns_for_everybody");
    for run in 0..RUNS {
        let output = Command::new(&executable)
            .env("ASTERION_CHECK_OBJECTS", "2")
            // The first task never lets go of its thread, so the others need one.
            .env("TOKIO_WORKER_THREADS", "4")
            .output()
            .unwrap();
        let expected = (vec!["everybody had a turn".to_owned()], Some(0));
        assert_eq!(seen(&output), expected, "run {run}");
    }
}

/// Nobody can have the handler when the code of the `handle` begins. A clause then starts tasks that have it, because it
/// got the scope, and they run its other clause before the first one ends.
// [EFF-33]
#[test]
fn a_clause_that_starts_tasks_with_its_own_handler_keeps_its_turn() {
    same_in_every_run("turns_during_a_clause");
    let executable = build("turns_during_a_clause");
    for run in 0..RUNS {
        let output = Command::new(&executable)
            .env("TOKIO_WORKER_THREADS", "2")
            .output()
            .unwrap();
        let expected = (vec!["35100 of 35100".to_owned()], Some(0));
        assert_eq!(seen(&output), expected, "run {run}");
    }
}

// [EFF-33]
#[test]
fn the_turn_of_a_clause_holds_in_functions_and_ends_while_they_wait() {
    same_in_every_run("turns_in_functions");
}

// [EFF-33]
#[test]
fn a_clause_that_calls_a_function_behind_a_trait_has_a_turn() {
    same_in_every_run("turns_in_traits");
}

/// The task of a clause waits, or a scope or a simulation runs on its fiber. JavaScript has no files, so this knows what
/// comes out.
// [EFF-33]
#[test]
fn a_turn_goes_with_its_task_wherever_that_is_put_aside() {
    let executable = build("turns_put_aside");
    let notes = [0, 8000, 0, 0, 0, 0].into_iter().enumerate();
    let expected: Vec<String> = notes
        .map(|(way, notes)| format!("{way}: 10000 {notes}"))
        .collect();
    for _ in 0..RUNS {
        let mut run = Command::new(&executable);
        let output = run.env("ASTERION_CHECK_OBJECTS", "2").output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(seen(&output), (expected.clone(), Some(0)), "{errors}");
    }
}

// [EFF-33]
#[test]
fn clauses_that_wait_at_the_same_time_take_as_long_as_one() {
    same_in_runs("turns_while_waiting", 1);
}

// [PRG-123]
#[test]
fn tasks_on_all_cores_write_into_one_writer_and_no_byte_is_lost() {
    same_in_every_run("one_writer");
}

// [EFF-32]
#[test]
fn tasks_on_all_cores_share_the_handlers_that_a_clause_uses() {
    same_in_every_run("layers");
}

// [EFF-35]
#[test]
fn tasks_that_fail_at_once_on_all_cores_let_go_of_the_failures_that_do_not_go_on() {
    same_in_every_run("failures");
}

// [EFF-36]
#[test]
fn tasks_that_are_cancelled_while_they_start_to_wait_on_channels_stop() {
    same_in_every_run("cancels");
}

// [EFF-36]
#[test]
fn tasks_that_are_cancelled_while_they_open_a_scope_or_a_time_limit_stop() {
    same_in_every_run("opening");
}

// [EFF-36]
#[test]
fn tasks_that_are_cancelled_when_they_get_the_turn_of_a_handler_stop_after_it() {
    same_in_every_run("turns_and_cancels");
}

// [EFF-36]
#[test]
fn tasks_that_wait_for_each_other_when_all_are_cancelled_only_stop() {
    same_in_every_run("waits_and_cancels");
}

// [EFF-36], [EFF-47]
#[test]
fn an_answer_that_comes_with_a_cancel_does_not_end_a_wait_of_deferred_code() {
    let executable = build("answers_and_cancels");
    for run in 0..5 {
        let output = Command::new(&executable).output().unwrap();
        let expected = (vec!["one at a time".to_owned()], Some(0));
        assert_eq!(seen(&output), expected, "run {run}");
    }
}

// [EFF-36]
#[test]
fn tasks_that_start_while_a_failure_on_another_core_cancels_their_scope_are_cancelled() {
    same_in_every_run("starts");
}

// [EFF-46]
#[test]
fn bodies_of_scopes_and_time_limits_end_in_every_way_as_on_javascript() {
    same_in_every_run("bodies");
}

// [EFF-35], [EFF-47]
#[test]
fn a_panic_lets_the_tasks_of_every_scope_around_it_run_their_deferred_code() {
    same_in_every_run("panics");
}

// [EFF-33], [EFF-35]
#[test]
fn a_panic_in_a_clause_gives_its_turn_to_the_tasks_that_wait_for_it() {
    same_in_every_run("panics_in_a_turn");
}

// [EFF-35], [EXP-48]
#[test]
fn other_tasks_run_their_deferred_code_after_one_ran_out_of_stack() {
    same_in_every_run("panics_of_stack");
}

// [EFF-33], [EXP-07]
#[test]
fn arrays_that_tasks_share_change_in_place_and_copies_of_them_stay() {
    same_in_every_run("changes");
}

// [PRG-153], [PRG-154], [EFF-47]
#[test]
fn caches_rates_and_locks_with_places_lose_no_change_of_tasks_on_all_cores() {
    same_in_every_run("shared");
}

// [EFF-33]
#[test]
fn only_a_handle_whose_code_can_run_tasks_has_a_turn() {
    let copy = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("parallel-alone");
    fs::remove_dir_all(&copy).ok();
    fs::create_dir_all(&copy).unwrap();
    fs::copy(folder("alone").join("main.ast"), copy.join("main.ast")).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native", copy.to_str().unwrap()])
        .env("ASTERION_DEBUG_MIR", "1")
        .output()
        .unwrap();
    assert!(built.status.success());
    let printed = String::from_utf8_lossy(&built.stdout) + String::from_utf8_lossy(&built.stderr);
    assert_eq!(printed.matches("ast_turn_new").count(), 1, "{printed}");
}
