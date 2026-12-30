//! Panics that `catch_panic` catches on the native target (MOD-30): the code that panicked lets go
//! of everything it held on the way out, so no object is left alive and the memory does not grow.
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;
use std::{env, fs, process, thread};

/// Runs the tests of a program natively, with these variables.
fn test(program: &Path, variables: &[(&str, &str)]) -> Output {
    tested(program, variables).wait_with_output().unwrap()
}

fn tested(program: &Path, variables: &[(&str, &str)]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["test", "--target", "native", program.to_str().unwrap()])
        .env_remove("ASTERION_CHECK_MIR")
        .env_remove("ASTERION_CHECK_OBJECTS")
        .env_remove("ASTERION_COUNT_SLIP")
        .envs(variables.iter().copied())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn program(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/it/counts")
        .join(name)
        .join(format!("{name}.ast"))
}

/// A program with another number of rounds, in a file of its own.
fn with_rounds(name: &str, rounds: u32) -> PathBuf {
    let source = fs::read_to_string(program(name)).unwrap();
    let changed = source.replace("let rounds = 1000", &format!("let rounds = {rounds}"));
    let file = env::temp_dir().join(format!("{name}-{}-{rounds}.ast", process::id()));
    fs::write(&file, changed).unwrap();
    file
}

/// Runs the tests of a program and gives back the largest resident size, in kB, that the program
/// reached, from its `VmHWM`, read every few milliseconds. `asterion` becomes the program, which runs
/// from memory, is called `asterion-native`, and starts a process for each test; the size of
/// `asterion` before that does not count.
fn peak(program: &Path) -> (Output, u64) {
    let mut child = tested(program, &[("ASTERION_CHECK_OBJECTS", "1")]);
    let mut largest = 0;
    while child.try_wait().unwrap().is_none() {
        for process in descendants(child.id()).into_iter().chain([child.id()]) {
            let program = fs::read_link(format!("/proc/{process}/exe")).unwrap_or_default();
            if !program.to_string_lossy().contains("asterion-native") {
                continue;
            }
            let status = fs::read_to_string(format!("/proc/{process}/status")).unwrap_or_default();
            let line = status.lines().find(|line| line.starts_with("VmHWM:"));
            let size = line.and_then(|line| line.split_whitespace().nth(1));
            largest = largest.max(size.and_then(|size| size.parse().ok()).unwrap_or(0));
        }
        thread::sleep(Duration::from_millis(2));
    }
    (child.wait_with_output().unwrap(), largest)
}

/// The processes that a process started, and the ones that they started, from any of its threads.
fn descendants(process: u32) -> Vec<u32> {
    let threads = fs::read_dir(format!("/proc/{process}/task"))
        .into_iter()
        .flatten();
    let mut all = Vec::new();
    for thread in threads.flatten() {
        let children = fs::read_to_string(thread.path().join("children")).unwrap_or_default();
        for child in children
            .split_whitespace()
            .filter_map(|child| child.parse().ok())
        {
            all.push(child);
            all.extend(descendants(child));
        }
    }
    all
}

// [MOD-30]
#[test]
fn a_panic_that_is_caught_lets_go_of_what_each_level_held() {
    let unwound = program("unwound");
    for check in ["1", "2"] {
        let ran = test(&unwound, &[("ASTERION_CHECK_OBJECTS", check)]);
        assert_eq!(errors(&ran), "");
        assert_eq!(ran.status.code(), Some(0), "{}", errors(&ran));
    }
}

// [ARC-19]
#[test]
fn a_release_that_is_left_out_on_the_way_out_of_a_panic_is_found() {
    let unwound = program("unwound");
    let slip = ("ASTERION_COUNT_SLIP", "leave-out-release-on-panic");
    let checked = test(&unwound, &[slip]);
    assert_eq!(checked.status.code(), Some(1), "{}", errors(&checked));
    let found = errors(&checked);
    assert!(found.contains("in f"), "{found}");
    assert!(
        found.contains("the function ends here while it still owns 1 reference"),
        "{found}"
    );
    let unchecked = [
        slip,
        ("ASTERION_CHECK_MIR", "0"),
        ("ASTERION_CHECK_OBJECTS", "1"),
    ];
    let ran = test(&unwound, &unchecked);
    let output = String::from_utf8_lossy(&ran.stdout);
    // The object that is left holds two others.
    assert!(output.contains("objects still alive: 3 of"), "{output}");
    assert_eq!(ran.status.code(), Some(1));
}

/// A loop that catches panics from deep inside of code that holds texts, arrays, closures, a
/// `handle` with state, a `handle` whose code runs on a fiber, and tasks in a scope. Every round
/// lets go of all of it, so no object is left, and the memory does not grow with the rounds: it
/// grows for the first few thousand rounds as the allocator settles, as it does in a loop without
/// any panic, and then stays.
// [MOD-30]
#[test]
fn a_loop_that_catches_many_panics_leaves_no_object_and_needs_no_more_memory() {
    let fewer = with_rounds("many", 10_000);
    let more = with_rounds("many", 40_000);
    let (few, few_peak) = peak(&fewer);
    let (many, many_peak) = peak(&more);
    for ran in [&few, &many] {
        assert_eq!(errors(ran), "");
        assert_eq!(ran.status.code(), Some(0), "{}", errors(ran));
    }
    // The program itself needs a few megabytes, so a smaller size means it was not seen.
    assert!(
        few_peak > 2000 && many_peak > 2000,
        "{few_peak} kB, {many_peak} kB"
    );
    assert!(
        many_peak <= few_peak + few_peak / 4,
        "{few_peak} kB after 10000 rounds, {many_peak} kB after 40000"
    );
    let marked = test(&fewer, &[("ASTERION_CHECK_OBJECTS", "2")]);
    assert_eq!(marked.status.code(), Some(0), "{}", errors(&marked));
    remove(&[fewer, more]);
}

/// The scope of a service lives as long as the program, and each request makes channels in it. A test
/// keeps the last 262144 objects that were freed, so it needs as much memory after the fewer rounds as
/// after the others, unless the scope has a list of all channels.
// [EFF-23]
#[test]
fn a_scope_that_goes_on_forgets_the_channels_that_are_over() {
    let fewer = with_rounds("channels", 200_000);
    let more = with_rounds("channels", 800_000);
    let (few, few_peak) = peak(&fewer);
    let (many, many_peak) = peak(&more);
    for ran in [&few, &many] {
        assert_eq!(ran.status.code(), Some(0), "{}", errors(ran));
    }
    assert!(few_peak > 2000, "{few_peak} kB");
    assert!(
        many_peak <= few_peak + few_peak / 4,
        "{few_peak} kB after 200000 rounds, {many_peak} kB after 800000"
    );
    remove(&[fewer, more]);
}

/// The same for the runtime in JavaScript, which has to know itself when a channel is over. Node gets
/// 100 MB, and this many channels need four times as much.
// [EFF-23]
#[test]
fn a_scope_that_goes_on_forgets_the_channels_that_are_over_on_javascript() {
    let program = with_rounds("drained", 300_000);
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["test", "--target", "browser", program.to_str().unwrap()])
        .env("NODE_OPTIONS", "--max-old-space-size=100")
        .output()
        .unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", errors(&ran));
    remove(&[program]);
}

fn remove(files: &[PathBuf]) {
    for file in files {
        fs::remove_file(file).unwrap();
    }
}

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
