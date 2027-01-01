//! Compares the count of each function with the one that is kept.

use std::env;
use std::fs;
use std::path::Path;

use asterion_abi::RuntimeFunction;

use super::list::{Line, List};
use super::usual;

/// The file with the numbers.
const FILE: &str = "border.txt";

fn kept() -> List {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    List::parse(&fs::read_to_string(path).unwrap())
}

// [GRD-15]
#[test]
fn each_function_has_a_line_and_a_kind() {
    if is_writing() {
        return;
    }
    let list = kept();
    let mut without: Vec<&str> = RuntimeFunction::ALL.iter().map(|one| one.name()).collect();
    for line in list.lines() {
        let place = without.iter().position(|name| *name == line.name);
        let place = place.unwrap_or_else(|| {
            panic!(
                "{FILE} has a line for `{}`, which is twice there or does not exist",
                line.name
            )
        });
        without.swap_remove(place);
    }
    assert!(
        without.is_empty(),
        "these functions have no line in {FILE}. Put each one under its kind: {without:?}"
    );
    for line in list.lines() {
        let is_called =
            usual::function(&line.name).is_some_and(|one| usual::arguments(one).is_some());
        assert_eq!(
            line.count.is_some(),
            is_called,
            "{}: a function has a number in {FILE} if `usual.rs` has arguments for it",
            line.name
        );
    }
}

/// Whether the numbers of today are to be written.
fn is_writing() -> bool {
    env::var_os("ASTERION_BORDER_WRITE").is_some()
}

/// Whether a count is another one than the kept one. A new version of Rust chooses other instructions here and there,
/// and that is no news.
fn differs(line: &Line, count: u64) -> bool {
    let kept = line.count.unwrap_or(0);
    kept.abs_diff(count) > (kept / 20).max(3)
}

// [GRD-15]
#[test]
#[cfg_attr(
    any(debug_assertions, not(target_arch = "x86_64")),
    ignore = "`just border` counts in the optimized runtime library, on x86-64"
)]
fn no_call_takes_more_instructions_than_before() {
    let mut list = kept();
    let mut news = Vec::new();
    for line in list.lines_mut() {
        let Some(function) = usual::function(&line.name) else {
            continue;
        };
        let Some(count) = usual::count(function) else {
            continue;
        };
        if differs(line, count) {
            let before = line.count.map_or("-".to_owned(), |count| count.to_string());
            news.push(format!("{}: {before} -> {count}", line.name));
            line.count = Some(count);
        }
    }
    if is_writing() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
        fs::write(path, list.text()).unwrap();
        return;
    }
    assert!(
        news.is_empty(),
        "these calls take another number of instructions than {FILE} says:\n{}\n`just border-write` writes the new \
         numbers. One that is higher needs a reason that a person accepts (GRD-15).",
        news.join("\n")
    );
}
