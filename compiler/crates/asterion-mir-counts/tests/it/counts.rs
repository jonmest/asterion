//! The counts that the pass adds, on small functions written by hand. Each test also checks that
//! the check of MIR finds nothing in the result.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Function, Program, Statement, Value};

use crate::mir;

// [ARC-14]
#[test]
fn a_value_is_let_go_of_on_both_branches_and_handed_over_on_one() {
    let main = mir::function(
        "main",
        1,
        "flag s* joined* pair*",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(2, mir::join(1, 1)),
            mir::when(
                0,
                vec![
                    mir::define(
                        3,
                        Value::New {
                            tag: 0,
                            fields: vec![mir::l(2), mir::l(2)],
                        },
                    ),
                    mir::ret(3),
                ],
                vec![],
            ),
            mir::ret(2),
        ],
    );
    assert_eq!(
        mir::counted(mir::program(vec![main]), 0),
        "\
main(l0)
  locals: l0 flag (number), l1 s (object), l2 joined (object), l3 pair (object)
0  l1 = static s0
1  l2 = runtime ast_text_join(l1, l1)
2  drop l1
3  if l0 {
4    dup l2
5    l3 = new 0 {l2, l2}
6    return l3
   } else {
   }
7  return l2
"
    );
}

// [ARC-14]
#[test]
fn break_and_continue_let_go_of_what_the_round_of_a_loop_made() {
    let main = mir::function(
        "main",
        1,
        "n s* t* done u* zero",
        vec![
            mir::define(1, mir::static_text()),
            mir::repeat(
                1,
                vec![
                    mir::define(2, mir::join(1, 1)),
                    mir::define(3, Value::Not(mir::l(0))),
                    mir::when(3, vec![mir::leave(1)], vec![]),
                    mir::define(4, mir::join(2, 2)),
                    mir::when(3, vec![mir::again(1)], vec![]),
                ],
            ),
            mir::define(5, Value::Number(0)),
            mir::ret(5),
        ],
    );
    assert_eq!(
        mir::counted(mir::program(vec![main]), 0),
        "\
main(l0)
  locals: l0 n (number), l1 s (object), l2 t (object), l3 done (number), l4 u (object), l5 zero (number)
 0  l1 = static s0
 1  loop '1 {
 2    l2 = runtime ast_text_join(l1, l1)
 3    l3 = not l0
 4    if l3 {
 5      drop l2
 6      drop l1
 7      break '1
      } else {
      }
 8    l4 = runtime ast_text_join(l2, l2)
 9    drop l4
10    drop l2
11    if l3 {
12      continue '1
      } else {
      }
    }
13  l5 = number 0
14  return l5
"
    );
}

/// The program of the test below.
fn early_return() -> Program {
    let main = mir::function(
        "main",
        1,
        "flag s* t* matched* one* two*",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(2, mir::join(1, 1)),
            mir::declare(3),
            mir::labeled(
                1,
                vec![
                    mir::labeled(
                        2,
                        vec![
                            mir::when(0, vec![], vec![mir::leave(2)]),
                            mir::define(4, mir::join(2, 2)),
                            mir::set(3, 4),
                            mir::leave(1),
                        ],
                    ),
                    mir::define(5, mir::join(2, 1)),
                    mir::ret(5),
                ],
            ),
            mir::ret(3),
        ],
    );
    mir::program(vec![main])
}

// [ARC-14]
#[test]
fn an_early_return_lets_go_of_everything_except_a_result_without_a_value() {
    let program = early_return();
    assert_eq!(
        mir::counted(program, 0),
        "\
main(l0)
  locals: l0 flag (number), l1 s (object), l2 t (object), l3 matched (object), l4 one (object), l5 two (object)
 0  l1 = static s0
 1  l2 = runtime ast_text_join(l1, l1)
 2  declare l3
 3  block '1 {
 4    block '2 {
 5      if l0 {
 6        drop l1
        } else {
 7        break '2
        }
 8      l4 = runtime ast_text_join(l2, l2)
 9      drop l2
10      set l3 = l4
11      break '1
      }
12    l5 = runtime ast_text_join(l2, l1)
13    drop l2
14    drop l1
15    return l5
    }
16  return l3
"
    );
}

/// The program of the test below.
fn first_of_pair() -> Program {
    let first = mir::function(
        "first",
        1,
        "pair* tag zero fits left* matched* right*",
        vec![
            mir::declare(5),
            mir::labeled(
                1,
                vec![
                    mir::labeled(
                        2,
                        vec![
                            mir::define(1, Value::Tag(mir::l(0))),
                            mir::define(2, Value::Number(0)),
                            mir::define(
                                3,
                                Value::Compare {
                                    operator: asterion_mir::Comparison::Equal,
                                    compared: asterion_mir::Compared::Word,
                                    left: mir::l(1),
                                    right: mir::l(2),
                                },
                            ),
                            mir::when(3, vec![], vec![mir::leave(2)]),
                            mir::define(4, Value::Field(mir::l(0), 0)),
                            mir::set(5, 4),
                            mir::leave(1),
                        ],
                    ),
                    mir::define(6, Value::Field(mir::l(0), 1)),
                    mir::set(5, 6),
                    mir::leave(1),
                ],
            ),
            mir::ret(5),
        ],
    );
    mir::program(vec![first])
}

// [ARC-14]
#[test]
fn the_parts_that_match_arms_bind_get_references_of_their_own() {
    let program = first_of_pair();
    assert_eq!(
        mir::counted(program, 0),
        "\
first(l0)
  locals: l0 pair (object), l1 tag (number), l2 zero (number), l3 fits (number), l4 left (object), l5 matched (object), l6 right (object)
 0  declare l5
 1  block '1 {
 2    block '2 {
 3      l1 = tag l0
 4      l2 = number 0
 5      l3 = compare equal word l1 l2
 6      if l3 {
        } else {
 7        break '2
        }
 8      l4 = field l0.0
 9      dup l4
10      set l5 = l4
11      break '1
      }
12    l6 = field l0.1
13    dup l6
14    set l5 = l6
15    break '1
    }
16  return l5
"
    );
}

// [ARC-14]
#[test]
fn a_closure_owns_what_it_captures_and_borrows_it_when_it_runs() {
    let main = mir::function(
        "main",
        0,
        "s* t* closure* result*",
        vec![
            mir::define(0, mir::static_text()),
            mir::define(1, mir::join(0, 0)),
            mir::define(
                2,
                Value::Closure(asterion_mir::FunctionId(1), vec![mir::l(1)]),
            ),
            mir::define(3, Value::CallClosure(mir::l(2), vec![mir::l(0)])),
            mir::ret(3),
        ],
    );
    let closure = mir::function(
        "closure",
        2,
        "closure* x* t* result*",
        vec![
            mir::define(2, Value::Field(mir::l(0), 1)),
            mir::define(3, mir::join(2, 1)),
            mir::ret(3),
        ],
    );
    let program = mir::program(vec![main, closure]);
    assert_eq!(
        mir::counted(program.clone(), 0),
        "\
main()
  locals: l0 s (object), l1 t (object), l2 closure (object), l3 result (object)
0  l0 = static s0
1  l1 = runtime ast_text_join(l0, l0)
2  l2 = closure f1 {l1}
3  l3 = call closure l2(l0)
4  drop l2
5  drop l0
6  return l3
"
    );
    assert_eq!(
        mir::counted(program, 1),
        "\
closure(l0, l1)
  locals: l0 closure (object), l1 x (object), l2 t (object), l3 result (object)
0  l2 = field l0.1
1  l3 = runtime ast_text_join(l2, l1)
2  return l3
"
    );
}

/// The program of the test below.
fn keep_and_look() -> Program {
    let main = mir::function(
        "main",
        0,
        "s* t* kept* length",
        vec![
            mir::define(0, mir::static_text()),
            mir::define(1, mir::join(0, 0)),
            mir::define(2, mir::call(1, &[1])),
            mir::define(3, mir::call(2, &[1])),
            mir::ret(2),
        ],
    );
    let keep = mir::function(
        "keep",
        1,
        "x* box*",
        vec![
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::ret(1),
        ],
    );
    let look = mir::function(
        "look",
        1,
        "x* length",
        vec![mir::define(1, Value::Length(mir::l(0))), mir::ret(1)],
    );
    mir::program(vec![main, keep, look])
}

// [ARC-14]
#[test]
fn a_function_that_keeps_an_argument_adds_a_reference_and_one_that_looks_does_not() {
    let program = keep_and_look();
    assert_eq!(
        mir::counted(program.clone(), 0),
        "\
main()
  locals: l0 s (object), l1 t (object), l2 kept (object), l3 length (number)
0  l0 = static s0
1  l1 = runtime ast_text_join(l0, l0)
2  drop l0
3  dup l1
4  l2 = call f1(take l1)
5  l3 = call f2(l1)
6  drop l1
7  return l2
"
    );
    assert_eq!(
        mir::counted(program.clone(), 1),
        "\
keep(take l0)
  locals: l0 x (object), l1 box (object)
0  l1 = new 0 {l0}
1  return l1
"
    );
    assert_eq!(
        mir::counted(program, 2),
        "\
look(l0)
  locals: l0 x (object), l1 length (number)
0  l1 = length l0
1  return l1
"
    );
}

// [ARC-14]
#[test]
fn set_lets_go_of_the_old_value_of_a_variable() {
    let main = mir::function(
        "main",
        1,
        "flag s* v* t*",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(2, Value::Copy(mir::l(1))),
            mir::when(
                0,
                vec![mir::define(3, mir::join(2, 2)), mir::set(2, 3)],
                vec![],
            ),
            mir::ret(2),
        ],
    );
    assert_eq!(
        mir::counted(mir::program(vec![main]), 0),
        "\
main(l0)
  locals: l0 flag (number), l1 s (object), l2 v (object), l3 t (object)
0  l1 = static s0
1  declare l2
2  set l2 = l1
3  if l0 {
4    l3 = runtime ast_text_join(l2, l2)
5    drop l2
6    set l2 = l3
   } else {
   }
7  return l2
"
    );
}

/// A function that never returns: it panics.
fn fail() -> Function {
    mir::function(
        "fail",
        1,
        "message* never unit",
        vec![
            mir::define(1, Value::Runtime(RuntimeFunction::Panic, vec![mir::l(0)])),
            mir::define(2, Value::Number(0)),
            mir::ret(2),
        ],
    )
}

// [ARC-14]
#[test]
fn nothing_is_let_go_of_after_a_call_that_never_comes_back() {
    let main = mir::function(
        "main",
        1,
        "flag s* matched* t* never",
        vec![
            mir::define(1, mir::static_text()),
            mir::declare(2),
            mir::labeled(
                1,
                vec![
                    mir::when(
                        0,
                        vec![
                            mir::define(3, mir::join(1, 1)),
                            mir::set(2, 3),
                            mir::leave(1),
                        ],
                        vec![],
                    ),
                    mir::define(4, mir::call(1, &[1])),
                    mir::leave(1),
                ],
            ),
            mir::ret(2),
        ],
    );
    assert_eq!(
        mir::counted(mir::program(vec![main, fail()]), 0),
        "\
main(l0)
  locals: l0 flag (number), l1 s (object), l2 matched (object), l3 t (object), l4 never (number)
 0  l1 = static s0
 1  declare l2
 2  block '1 {
 3    if l0 {
 4      l3 = runtime ast_text_join(l1, l1)
 5      drop l1
 6      set l2 = l3
 7      break '1
      } else {
      }
 8    l4 = call f1(l1)
 9    break '1
    }
10  return l2
"
    );
}

/// `main`: a loop that sets a declared local only on the way that leaves the loop and the block
/// around it.
fn set_and_leave() -> Program {
    let main = mir::function(
        "main",
        1,
        "flag result* t* s*",
        vec![
            mir::declare(1),
            mir::labeled(
                1,
                vec![
                    mir::repeat(
                        2,
                        vec![
                            mir::when(
                                0,
                                vec![
                                    mir::define(2, mir::static_text()),
                                    mir::set(1, 2),
                                    mir::leave(1),
                                ],
                                vec![],
                            ),
                            mir::when(0, vec![mir::leave(2)], vec![]),
                        ],
                    ),
                    mir::define(3, mir::static_text()),
                    mir::set(1, 3),
                ],
            ),
            mir::ret(1),
        ],
    );
    mir::program(vec![main])
}

// [ARC-14]
#[test]
fn a_set_that_leaves_the_loop_gives_no_value_to_its_next_round() {
    assert_eq!(
        mir::counted(set_and_leave(), 0),
        "\
main(l0)
  locals: l0 flag (number), l1 result (object), l2 t (object), l3 s (object)
 0  declare l1
 1  block '1 {
 2    loop '2 {
 3      if l0 {
 4        l2 = static s0
 5        set l1 = l2
 6        break '1
        } else {
        }
 7      if l0 {
 8        break '2
        } else {
        }
      }
 9    l3 = static s0
10    set l1 = l3
    }
11  return l1
"
    );
}

// [ARC-14], [EXP-07]
#[test]
fn a_try_that_changes_an_array_keeps_the_references_of_both_ways() {
    let main = mir::function(
        "main",
        2,
        "items* item kind tried result* after*",
        vec![
            mir::define(2, Value::Number(0)),
            Statement::TryPush {
                changed: mir::l(3),
                result: mir::l(4),
                array: mir::l(0),
                first: mir::l(1),
                second: None,
                objects: Some(mir::l(2)),
            },
            mir::when(
                3,
                vec![],
                vec![
                    mir::define(
                        5,
                        Value::Runtime(
                            RuntimeFunction::ArrayPushOwned,
                            vec![mir::l(4), mir::l(1), mir::l(2)],
                        ),
                    ),
                    mir::set(4, 5),
                ],
            ),
            mir::ret(4),
        ],
    );
    let text = mir::counted(mir::program(vec![main]), 0);
    assert!(text.starts_with("main(take l0, l1)"), "{text}");
    assert!(
        text.contains("try push l3 l4 <- l0 = l1 objects l2"),
        "{text}"
    );
    assert!(text.contains("ast_array_push_owned(l4, l1, l2)"), "{text}");
    assert!(!text.contains("dup") && !text.contains("drop"), "{text}");
}

// [ARC-14], [EXP-07]
#[test]
fn an_array_that_is_an_element_of_another_gets_a_reference_before_a_try() {
    let main = mir::function(
        "main",
        3,
        "outer* at value inner* one tried result* after*",
        vec![
            mir::define(4, Value::Number(1)),
            mir::define(3, Value::Element(mir::l(0), mir::l(1))),
            Statement::TrySet {
                changed: mir::l(5),
                result: mir::l(6),
                array: mir::l(3),
                position: mir::l(1),
                first: mir::l(2),
                second: None,
            },
            mir::when(5, vec![], vec![]),
            mir::ret(6),
        ],
    );
    let text = mir::counted(mir::program(vec![main]), 0);
    assert!(text.contains("l3 = element l0[l1]"), "{text}");
    let [dup, tried] = ["dup l3", "try set l5 l6 = l3[l1] = l2"].map(|what| text.find(what));
    assert!(dup.is_some() && dup < tried, "{text}");
}
