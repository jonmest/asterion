//! The checks that find wrong reference counts on the native target (ARC-19). The compiler leaves
//! out one release, or adds one, on purpose (`ASTERION_COUNT_SLIP`, which only a debug build of
//! `asterion` reads), and each check has to find it: the check of MIR in the compiler, and the
//! runtime library, which counts the objects that are alive and, with `ASTERION_CHECK_OBJECTS=2`,
//! marks every object. The program `joined` makes text on the heap and lets go of it. Needs the
//! runtime library next to `asterion`: `just runtime`.

use std::path::Path;
use std::process::{Command, Output};

use crate::commands;

/// Runs a program of the folder `counts` natively, with these variables in the environment.
fn run(program: &str, variables: &[(&str, &str)]) -> Output {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/it/counts")
        .join(program);
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", file.to_str().unwrap()])
        .env_remove("ASTERION_CHECK_MIR")
        .env_remove("ASTERION_CHECK_OBJECTS")
        .env_remove("ASTERION_COUNT_SLIP")
        .envs(variables.iter().copied())
        .output()
        .unwrap()
}

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

// [ARC-19]
#[test]
fn a_release_that_is_left_out_is_found_before_and_after_the_program_runs() {
    let slip = ("ASTERION_COUNT_SLIP", "leave-out-release");
    let checked = run("joined", &[slip]);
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
    let ran = run("joined", &unchecked);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hello world\n");
    assert_eq!(errors(&ran), "objects still alive: 1 of 3\n");
    assert_eq!(ran.status.code(), Some(3));
}

// [ARC-19]
#[test]
fn checking_the_objects_at_the_end_also_says_how_many_were_made() {
    let ran = run("joined", &[("ASTERION_CHECK_OBJECTS", "1")]);
    assert_eq!(ran.status.code(), Some(0), "{}", errors(&ran));
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "hello world\n");
    assert!(
        errors(&ran).starts_with("objects made: "),
        "{}",
        errors(&ran)
    );
}

// [ARC-19]
#[test]
fn a_release_too_many_is_found_before_the_program_runs_and_when_the_object_is_freed() {
    let slip = ("ASTERION_COUNT_SLIP", "add-release");
    let checked = run("joined", &[slip]);
    assert_eq!(checked.status.code(), Some(1), "{}", errors(&checked));
    let found = errors(&checked);
    assert!(
        found.contains("it lets go of a reference that it does not own, so a count is one too low"),
        "{found}"
    );
    let unchecked = [
        slip,
        ("ASTERION_CHECK_MIR", "0"),
        ("ASTERION_CHECK_OBJECTS", "2"),
    ];
    let ran = run("joined", &unchecked);
    // The first release is that of a part, right after the whole text was made.
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "");
    assert_eq!(
        errors(&ran),
        "panic: the compiler made a mistake: the reference count of an object changed after it \
         was freed, so a count was one too low before\n"
    );
    assert_eq!(ran.status.code(), Some(101));
}

// [ARC-14]
#[test]
fn a_return_from_a_match_arm_lets_go_of_nothing_that_has_no_value_yet() {
    let ran = run("early_return", &[("ASTERION_CHECK_OBJECTS", "2")]);
    assert_eq!(errors(&ran), "");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "early\nab!\n");
    assert_eq!(ran.status.code(), Some(0));
}

// [ARC-14]
#[test]
fn closures_that_change_a_variable_share_its_cell_and_each_new_value_lets_go_of_the_old() {
    let ran = run("shared", &[("ASTERION_CHECK_OBJECTS", "2")]);
    assert_eq!(errors(&ran), "");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "abc!\n");
    assert_eq!(ran.status.code(), Some(0));
}

// [ARC-14]
#[test]
fn a_break_out_of_a_handle_lets_go_of_no_result_that_this_round_did_not_set() {
    let ran = run("handle_break", &[("ASTERION_CHECK_OBJECTS", "2")]);
    assert_eq!(errors(&ran), "");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "log: failed after 2\n"
    );
    assert_eq!(ran.status.code(), Some(0));
}

/// How many blocks the code generator gives to Cranelift for a program of the folder `counts`.
/// The program runs with every object checked, and its way out through the stop of a `handle`
/// frees what it owns.
fn blocks(program: &str) -> usize {
    let output = run(
        program,
        &[
            ("ASTERION_DEBUG_SIZE", "1"),
            ("ASTERION_CHECK_OBJECTS", "2"),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", errors(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "0");
    let shown = errors(&output);
    let line = shown
        .lines()
        .find_map(|line| line.strip_prefix("native code: "))
        .unwrap();
    line.split(' ').next().unwrap().parse().unwrap()
}

// [ARC-19]
#[test]
fn native_code_for_early_exits_grows_with_exits_plus_values_not_their_product() {
    // With fewer exits and values, `work` is below the limit for putting functions in place. It comes into `main` then,
    // and most of it is computed away there.
    let (few_few, many_few) = (blocks("exits_8_owning_2"), blocks("exits_12_owning_2"));
    let (few_many, many_many) = (blocks("exits_8_owning_8"), blocks("exits_12_owning_8"));
    // Four more exits and six more owned values: if each release on an exit were four blocks of
    // its own, the last program would have 4 * 4 * 6 = 96 blocks more than the sum of the two
    // changes. With one call for each release, the changes just add up.
    assert!(many_few > few_few && few_many > few_few);
    assert_eq!(many_many + few_few, many_few + few_many);
    // An exit takes four blocks, and an owned value eight. More than that is code that each of them has twice.
    assert!(many_few - few_few <= 4 * 4, "{few_few} and {many_few}");
    assert!(few_many - few_few <= 6 * 8, "{few_few} and {few_many}");
}

/// The functions of MIR that nothing refers to: a header `f7 name(...)` whose `f7` appears
/// nowhere else in the printed MIR.
fn unused_functions(mir: &str) -> Vec<String> {
    let words: Vec<&str> = mir
        .split(|character: char| !character.is_ascii_alphanumeric())
        .collect();
    let headers = mir.lines().filter_map(|line| {
        let name = line.split(' ').next()?;
        let digits = name.strip_prefix('f')?;
        let is_header = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
        is_header.then_some(name)
    });
    headers
        .filter(|name| words.iter().filter(|word| *word == name).count() < 2)
        .map(str::to_owned)
        .collect()
}

// [EFF-12]
#[test]
fn native_a_handle_whose_code_never_ends_leaves_no_function_that_nothing_uses() {
    let output = run("never_ends", &[("ASTERION_DEBUG_MIR", "1")]);
    assert_eq!(output.status.code(), Some(0), "{}", errors(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "err");
    assert_eq!(unused_functions(&errors(&output)), Vec::<String>::new());
}

/// How many bytes the objects have that `growing` makes for `n` steps of one of its cases.
fn bytes(program: &Path, case: &str, n: u32) -> u64 {
    let ran = Command::new(program)
        .args([case, &n.to_string()])
        .env("ASTERION_CHECK_OBJECTS", "1")
        .output()
        .unwrap();
    let errors = errors(&ran);
    let made = errors
        .lines()
        .find(|line| line.starts_with("objects made: "));
    let bytes = made.and_then(|line| line.split(" with ").nth(1)?.strip_suffix(" bytes"));
    bytes
        .unwrap_or_else(|| panic!("{case}: {errors}"))
        .parse()
        .unwrap()
}

// [EXP-07]
#[test]
fn the_library_does_not_copy_all_that_it_has_at_each_step() {
    let folder = commands::package("growing", include_str!("growing/main.ast"));
    let program = commands::built(&folder, "growing");
    let names = Command::new(&program).output().unwrap().stdout;
    let names = String::from_utf8(names).unwrap();
    let mut grown = Vec::new();
    for case in names.split_whitespace() {
        let (few, many) = (bytes(&program, case, 500), bytes(&program, case, 4000));
        // Eight times as many steps take 64 times as much if each copies everything. What is kept in a tree takes
        // a little more than eight times as much.
        if many > few * 16 {
            grown.push(format!("{case}: {few} bytes for 500, {many} for 4000"));
        }
    }
    assert!(names.split_whitespace().count() > 15, "{names}");
    assert_eq!(grown, Vec::<String>::new());
}
