//! The counts that the pass adds, on small functions written by hand. Each test also checks that
//! the check of MIR finds nothing in the result.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Function, Program, Value};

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
 2  if l0 {
 3    dup l2
 4    dup l2
 5    l3 = new 0 {l2, l2}
 6    dup l3
 7    drop l3
 8    drop l2
 9    drop l1
10    return l3
    } else {
    }
11  dup l2
12  drop l2
13  drop l1
14  return l2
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
 6      break '1
      } else {
      }
 7    l4 = runtime ast_text_join(l2, l2)
 8    if l3 {
 9      drop l4
10      drop l2
11      continue '1
      } else {
      }
12    drop l4
13    drop l2
    }
14  l5 = number 0
15  drop l1
16  return l5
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
        } else {
 6        break '2
        }
 7      l4 = runtime ast_text_join(l2, l2)
 8      dup l4
 9      set l3 = l4
10      drop l4
11      break '1
      }
12    l5 = runtime ast_text_join(l2, l1)
13    dup l5
14    drop l5
15    drop l2
16    drop l1
17    return l5
    }
18  dup l3
19  drop l3
20  drop l2
21  drop l1
22  return l3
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
10      dup l4
11      set l5 = l4
12      drop l4
13      break '1
      }
14    l6 = field l0.1
15    dup l6
16    dup l6
17    set l5 = l6
18    drop l6
19    break '1
    }
20  dup l5
21  drop l5
22  return l5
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
        3,
        "closure* handlers x* t* result*",
        vec![
            mir::define(3, Value::Field(mir::l(0), 1)),
            mir::define(4, mir::join(3, 2)),
            mir::ret(4),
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
 2  dup l1
 3  l2 = closure f1 {l1}
 4  l3 = call closure l2(l0)
 5  dup l3
 6  drop l3
 7  drop l2
 8  drop l1
 9  drop l0
10  return l3
"
    );
    assert_eq!(mir::counted(program, 1), "\
closure(l0, l1, l2)
  locals: l0 closure (object), l1 handlers (number), l2 x (object), l3 t (object), l4 result (object)
0  l3 = field l0.1
1  dup l3
2  l4 = runtime ast_text_join(l3, l2)
3  dup l4
4  drop l4
5  drop l3
6  return l4
");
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
2  l2 = call f1(l1)
3  l3 = call f2(l1)
4  dup l2
5  drop l2
6  drop l1
7  drop l0
8  return l2
"
    );
    assert_eq!(
        mir::counted(program.clone(), 1),
        "\
keep(l0)
  locals: l0 x (object), l1 box (object)
0  dup l0
1  l1 = new 0 {l0}
2  dup l1
3  drop l1
4  return l1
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
 1  l2 = copy l1
 2  dup l2
 3  if l0 {
 4    l3 = runtime ast_text_join(l2, l2)
 5    dup l3
 6    drop l2
 7    set l2 = l3
 8    drop l3
    } else {
    }
 9  dup l2
10  drop l2
11  drop l1
12  return l2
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
 5      dup l3
 6      set l2 = l3
 7      drop l3
 8      break '1
      } else {
      }
 9    l4 = call f1(l1)
10    break '1
    }
11  dup l2
12  drop l2
13  drop l1
14  return l2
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
 5        dup l2
 6        set l1 = l2
 7        drop l2
 8        break '1
        } else {
        }
 9      if l0 {
10        break '2
        } else {
        }
      }
11    l3 = static s0
12    dup l3
13    set l1 = l3
14    drop l3
    }
15  dup l1
16  drop l1
17  return l1
"
    );
}
