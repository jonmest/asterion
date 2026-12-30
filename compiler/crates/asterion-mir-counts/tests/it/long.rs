//! The passes and the check of MIR on a function with very many parts.

use asterion_mir::{Program, Value};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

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

/// `main(flag)`, which chooses one of `count` texts, as a `match` with as many arms does: each arm is a
/// block that the ones before it leave, and what it finds leaves the block around all of them.
fn choosing(count: u32) -> Program {
    let mut names = "flag chosen*".to_owned();
    let mut arms = Vec::new();
    for number in 0..count {
        let (text, found) = (2 + number * 2, 3 + number * 2);
        names.push_str(" text* found*");
        let arm = vec![
            mir::define(text, mir::static_text()),
            mir::when(0, vec![], vec![mir::leave(number + 1)]),
            mir::define(found, mir::join(text, text)),
            mir::set(1, found),
            mir::leave(0),
        ];
        arms.push(mir::labeled(number + 1, arm));
    }
    arms.push(mir::ret(0));
    let body = vec![mir::declare(1), mir::labeled(0, arms), mir::ret(1)];
    mir::program(vec![mir::function("main", 1, &names, body)])
}

/// Does everything between the lowering and the machine code.
fn run_all(program: Program) {
    let program = asterion_mir_counts::add_counts(program, Cores::ONE);
    let program = asterion_mir_counts::release_early(program, Cores::ONE);
    let program = asterion_mir_counts::remove_copies(program, Cores::ONE);
    let program = asterion_mir_counts::remove_borrowed_counts(program, Cores::ONE);
    let program = asterion_mir_counts::reuse_in_place(program, Cores::ONE);
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted, Cores::ONE);
    assert!(mistakes.is_empty(), "{}", mir::lines(&mistakes));
}

// If one of the passes or the check looks at the whole function for each part, these take more than a
// minute, and end at the limit of time of a test. Otherwise they take a second or two.

// [ARC-20]
#[test]
fn each_part_of_a_long_function_is_looked_at_once() {
    run_all(joining(60_000));
}

// [ARC-20]
#[test]
fn each_arm_of_a_long_match_is_looked_at_once() {
    run_all(choosing(40_000));
}
