//! Where `Drop`s go once a value is not used any more, on small functions written by hand. Each
//! test also checks that the check of MIR finds nothing in the result.

use asterion_mir::{Block, Function, Program, Statement, Value};
use asterion_span::Cores;

use crate::mir;

/// How many `Drop`s a function has, in all its blocks.
fn drops(Block(statements): &Block) -> usize {
    statements
        .iter()
        .map(|statement| match statement {
            Statement::Drop(_) => 1,
            Statement::If {
                then, otherwise, ..
            } => drops(then) + drops(otherwise),
            Statement::Switch { cases, .. } => cases.iter().map(drops).sum(),
            Statement::Loop(_, body) | Statement::Labeled(_, body) => drops(body),
            Statement::Stopped { then, .. } => drops(then),
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(_)
            | Statement::Dup(_) => 0,
        })
        .sum()
}

/// `checked(n)`: makes `n` texts, and after each one leaves the function if its first parameter is
/// set, as a function does at every place where it can stop.
fn checked(count: u32) -> Program {
    let names = ["flag".to_owned()]
        .into_iter()
        .chain((1..=count + 1).map(|number| format!("s{number}*")))
        .collect::<Vec<String>>()
        .join(" ");
    let mut body = Vec::new();
    for number in 1..=count {
        body.push(mir::define(number, mir::static_text()));
        body.push(mir::when(0, vec![mir::ret(number)], vec![]));
    }
    body.push(mir::define(count + 1, mir::static_text()));
    body.push(mir::ret(count + 1));
    mir::program(vec![mir::function("main", 1, &names, body)])
}

// [ARC-14]
#[test]
fn a_value_is_let_go_of_after_its_last_use() {
    let main = mir::function(
        "main",
        1,
        "flag s* joined* last*",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(2, mir::join(1, 1)),
            mir::when(0, vec![mir::ret(2)], vec![]),
            mir::define(3, mir::static_text()),
            mir::ret(3),
        ],
    );
    let function = mir::released(mir::program(vec![main]), 0);
    assert_eq!(
        function.to_string(),
        "\
main(l0)
  locals: l0 flag (number), l1 s (object), l2 joined (object), l3 last (object)
 0  l1 = static s0
 1  l2 = runtime ast_text_join(l1, l1)
 2  drop l1
 3  if l0 {
 4    dup l2
 5    drop l2
 6    return l2
    } else {
    }
 7  drop l2
 8  l3 = static s0
 9  dup l3
10  drop l3
11  return l3
"
    );
}

// [ARC-14]
#[test]
fn a_value_that_a_block_gives_is_let_go_of_after_its_last_use_too() {
    let main = mir::function(
        "main",
        1,
        "flag given* made* joined* last*",
        vec![
            mir::declare(1),
            mir::labeled(
                1,
                vec![
                    mir::define(2, mir::static_text()),
                    mir::set(1, 2),
                    mir::leave(1),
                ],
            ),
            mir::define(3, mir::join(1, 1)),
            mir::when(0, vec![mir::ret(3)], vec![]),
            mir::define(4, mir::static_text()),
            mir::ret(4),
        ],
    );
    let text = mir::released(mir::program(vec![main]), 0).to_string();
    let joined = text.find("ast_text_join").unwrap();
    let way_out = text.find("if l0").unwrap();
    let drops: Vec<usize> = text.match_indices("drop l1\n").map(|(at, _)| at).collect();
    assert!(
        matches!(drops[..], [drop] if joined < drop && drop < way_out),
        "{text}"
    );
}

// [ARC-14]
#[test]
fn the_drops_at_the_ways_out_grow_with_the_length_of_the_function_not_its_square() {
    let eight = drops(&mir::released(checked(8), 0).body);
    let sixteen = drops(&mir::released(checked(16), 0).body);
    assert!(
        sixteen <= 2 * eight + 2,
        "8 checks have {eight} drops, 16 have {sixteen}"
    );
    let plain = |count| {
        let program = asterion_mir_counts::add_counts(checked(count), Cores::ONE);
        drops(&program.functions.first().unwrap().body)
    };
    assert!(
        plain(16) > 3 * plain(8),
        "without the pass, the drops grow with the square"
    );
}

// [ARC-14]
#[test]
fn a_value_is_let_go_of_early_also_before_code_that_never_runs() {
    let main = mir::function(
        "main",
        1,
        "flag s* joined* later* never*",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(2, mir::join(1, 1)),
            mir::define(3, mir::static_text()),
            mir::ret(0),
            mir::define(4, mir::static_text()),
            mir::ret(4),
        ],
    );
    let text = mir::released(mir::program(vec![main]), 0).to_string();
    let joined = text.find("ast_text_join").unwrap();
    let drop = text.find("drop l1").unwrap();
    let later = text.find("l3 = static").unwrap();
    assert!(joined < drop && drop < later, "{text}");
}

/// `main`: a local that is read from an array gets its own reference right after.
#[test]
fn the_array_is_kept_until_the_element_has_its_own_reference() {
    let main = mir::function(
        "main",
        1,
        "flag array* index element*",
        vec![
            mir::define(1, Value::Array(vec![])),
            mir::define(2, Value::Number(0)),
            mir::define(3, Value::Element(mir::l(1), mir::l(2))),
            mir::ret(3),
        ],
    );
    let function: Function = mir::released(mir::program(vec![main]), 0);
    let text = function.to_string();
    let element = text.find("element").unwrap();
    let dup = text.find("dup l3").unwrap();
    let drop = text.find("drop l1").unwrap();
    assert!(element < dup && dup < drop, "{text}");
}

// [ARC-14], [EXP-07]
#[test]
fn a_value_is_let_go_of_before_branches_that_all_go_on_elsewhere() {
    // The array that a change made is in the variable of the loop as well. If it kept a reference until the
    // branches go on with the next round, the change in one of them would copy it.
    let main = mir::function(
        "main",
        1,
        "flag all* first* made* again*",
        vec![
            mir::declare(1),
            mir::define(2, mir::static_text()),
            mir::set(1, 2),
            mir::repeat(
                0,
                vec![
                    mir::define(3, mir::join(1, 1)),
                    mir::set(1, 3),
                    mir::when(
                        0,
                        vec![mir::again(0)],
                        vec![
                            mir::define(4, mir::join(1, 1)),
                            mir::set(1, 4),
                            mir::again(0),
                        ],
                    ),
                    mir::ret(1),
                ],
            ),
        ],
    );
    let function = mir::released(mir::program(vec![main]), 0);
    assert_eq!(
        function.to_string(),
        "\
main(l0)
  locals: l0 flag (number), l1 all (object), l2 first (object), l3 made (object), l4 again (object)
 0  declare l1
 1  l2 = static s0
 2  dup l2
 3  set l1 = l2
 4  loop '0 {
 5    l3 = runtime ast_text_join(l1, l1)
 6    dup l3
 7    drop l1
 8    set l1 = l3
 9    drop l3
10    if l0 {
11      continue '0
      } else {
12      l4 = runtime ast_text_join(l1, l1)
13      dup l4
14      drop l1
15      set l1 = l4
16      drop l4
17      continue '0
      }
18    dup l1
19    return l1
    }
"
    );
}
