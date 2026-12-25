//! The passes and the check of MIR on a function with very many parts.

use asterion_mir::{Program, Value};
use asterion_mir_verify::Stage;

use crate::mir;

/// `main(flag)`, which has a text in a variable, and reads and joins it `count` times with a branch after
/// each.
fn joining(count: u32) -> Program {
    let mut names = "flag kept* first*".to_owned();
    let mut body = vec![
        mir::declare(1),
        mir::define(2, mir::static_text()),
        mir::set(1, 2),
    ];
    for number in 0..count {
        let (read, joined) = (3 + number * 2, 4 + number * 2);
        names.push_str(" read* joined*");
        body.push(mir::define(read, Value::Copy(mir::l(1))));
        body.push(mir::define(joined, mir::join(read, read)));
        body.push(mir::when(0, vec![], vec![]));
    }
    body.push(mir::ret(1));
    mir::program(vec![mir::function("main", 1, &names, body)])
}

// [ARC-20]
#[test]
fn each_part_of_a_long_function_is_looked_at_once() {
    // If one of the passes or the check looks at the whole function for each part, this takes more than a
    // minute, and the test ends at its limit of time. Otherwise it takes a second.
    let program = joining(60_000);
    let program = asterion_mir_counts::add_counts(program);
    let program = asterion_mir_counts::release_early(program);
    let program = asterion_mir_counts::remove_copies(program);
    let program = asterion_mir_counts::remove_borrowed_counts(program);
    let program = asterion_mir_counts::reuse_in_place(program);
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted);
    assert!(mistakes.is_empty(), "{}", mir::lines(&mistakes));
}
