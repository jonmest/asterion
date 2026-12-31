//! The counts and the check of MIR around calls that can be stopped, cells, and parameters.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Block, Class, Compared, Comparison, Function, Program, Statement, Value};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

/// `make`: gives back new text.
fn make() -> Function {
    mir::function(
        "make",
        1,
        "handlers s* t*",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(2, mir::join(1, 1)),
            mir::ret(2),
        ],
    )
}

/// After `l3 = call f1(l0)`: passes a stop signal on with `then`.
fn stopped(then: Vec<Statement>) -> Statement {
    Statement::Stopped {
        value: mir::l(4),
        signal: mir::l(5),
        then: Block(then),
    }
}

/// `Unwind` of what `stopped` gave.
fn unwind() -> Statement {
    Statement::Unwind {
        value: mir::l(4),
        signal: mir::l(5),
    }
}

/// `main`: makes text, calls `make`, which can be stopped, and gives back what it made.
fn calls_make(then: Vec<Statement>) -> Program {
    let main = mir::function(
        "main",
        1,
        "handlers s* t* made* stopped signal",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(2, mir::join(1, 1)),
            mir::define(3, mir::call(1, &[0])),
            stopped(then),
            mir::ret(3),
        ],
    );
    mir::program(vec![main, make()])
}

// [ARC-14]
#[test]
fn a_call_that_was_stopped_has_no_value_to_let_go_of_on_the_way_out() {
    assert_eq!(
        mir::counted(calls_make(vec![unwind()]), 0),
        "\
main(l0)
  locals: l0 handlers (number), l1 s (object), l2 t (object), l3 made (object), l4 stopped (number), l5 signal (number)
0  l1 = static s0
1  l2 = runtime ast_text_join(l1, l1)
2  drop l2
3  drop l1
4  l3 = call f1(l0)
5  if stopped l4 l5 {
6    unwind l4 l5
   }
7  return l3
"
    );
}

// [ARC-14]
#[test]
fn a_check_for_a_stop_signal_is_about_the_last_call_that_gives_one() {
    let main = mir::function(
        "main",
        1,
        "handlers s* made* stopped signal length",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(2, mir::call(1, &[0])),
            mir::define(5, Value::Length(mir::l(1))),
            Statement::Stopped {
                value: mir::l(3),
                signal: mir::l(4),
                then: Block(vec![Statement::Unwind {
                    value: mir::l(3),
                    signal: mir::l(4),
                }]),
            },
            mir::ret(2),
        ],
    );
    assert_eq!(
        mir::counted(mir::program(vec![main, make()]), 0),
        "\
main(l0)
  locals: l0 handlers (number), l1 s (object), l2 made (object), l3 stopped (number), l4 signal (number), l5 length (number)
0  l1 = static s0
1  l2 = call f1(l0)
2  l5 = length l1
3  drop l1
4  if stopped l3 l4 {
5    unwind l3 l4
   }
6  return l2
"
    );
}

// [ARC-19]
#[test]
fn the_local_of_a_call_that_was_stopped_holds_nothing_to_let_go_of() {
    let mut program = asterion_mir_counts::add_counts(calls_make(vec![unwind()]), Cores::ONE);
    let main = program.functions.first_mut().unwrap();
    let Some(Statement::Stopped { then, .. }) = main.body.0.get_mut(5) else {
        panic!("no `Stopped` at statement 5");
    };
    then.0.insert(0, mir::release(3));
    assert_eq!(
        mir::lines(&asterion_mir_verify::verify(
            &program,
            Stage::Counted,
            Cores::ONE
        )),
        "in f0 `main`, local l3 `made`, statement 6: it lets go of a value that it does not have yet, which would crash the program"
    );
}

// [ARC-19]
#[test]
fn a_check_for_a_stop_signal_comes_right_after_a_call() {
    let main = mir::function(
        "main",
        0,
        "s* stopped signal",
        vec![
            mir::define(0, mir::static_text()),
            Statement::Stopped {
                value: mir::l(1),
                signal: mir::l(2),
                then: Block(vec![Statement::Unwind {
                    value: mir::l(1),
                    signal: mir::l(2),
                }]),
            },
            mir::ret(0),
        ],
    );
    let program = mir::program(vec![main]);
    assert_eq!(
        mir::lines(&asterion_mir_verify::verify(
            &program,
            Stage::Lowered,
            Cores::ONE
        )),
        "in f0 `main`, statement 1: it checks for a stop signal that no call before it gave"
    );
}

// [ARC-14]
#[test]
fn a_cell_takes_over_its_new_value_and_reads_borrow_it() {
    let main = mir::function(
        "main",
        0,
        "s* cell^ t* read* length",
        vec![
            mir::define(0, mir::static_text()),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::define(2, mir::join(0, 0)),
            Statement::SetField {
                object: mir::l(1),
                field: 0,
                value: mir::l(2),
            },
            mir::define(3, Value::Field(mir::l(1), 0)),
            mir::define(4, Value::Length(mir::l(3))),
            mir::ret(4),
        ],
    );
    assert_eq!(
        mir::counted(mir::program(vec![main]), 0),
        "\
main()
  locals: l0 s (object), l1 cell (cell), l2 t (object), l3 read (object), l4 length (number)
0  l0 = static s0
1  dup l0
2  l1 = new 0 {l0}
3  l2 = runtime ast_text_join(l0, l0)
4  drop l0
5  set l1.0 = l2
6  l3 = field l1.0
7  l4 = length l3
8  drop l1
9  return l4
"
    );
}

// [ARC-14]
#[test]
fn a_parameter_is_borrowed_again_after_it_hands_over_a_reference_of_its_own() {
    let one = |field: u32| Value::New {
        tag: 0,
        fields: vec![mir::l(field)],
    };
    let main = mir::function(
        "main",
        1,
        "p* first* second*",
        vec![mir::define(1, one(0)), mir::define(2, one(0)), mir::ret(2)],
    );
    assert_eq!(
        mir::counted(mir::program(vec![main]), 0),
        "\
main(take l0)
  locals: l0 p (object), l1 first (object), l2 second (object)
0  dup l0
1  l1 = new 0 {l0}
2  drop l1
3  l2 = new 0 {l0}
4  return l2
"
    );
}

// [ARC-19]
#[test]
fn a_copy_without_counts_never_gives_its_object_to_a_local_with_counts() {
    let main = mir::function(
        "main",
        0,
        "s* lent kept*",
        vec![
            mir::define(0, mir::static_text()),
            mir::define(1, Value::Copy(mir::l(0))),
            mir::declare(2),
            mir::set(2, 1),
            mir::ret(2),
        ],
    );
    let program = mir::program(vec![main]);
    assert_eq!(
        mir::lines(&asterion_mir_verify::verify(
            &program,
            Stage::Lowered,
            Cores::ONE
        )),
        "in f0 `main`, local l1 `lent`, statement 3: it stands for an object without a reference of its own, and gives it to a local that needs one"
    );
}

// [ARC-19]
#[test]
fn a_local_that_holds_objects_never_gets_a_number() {
    let main = mir::function(
        "main",
        0,
        "shown*",
        vec![mir::define(0, Value::Number(0)), mir::ret(0)],
    );
    let program = mir::program(vec![main]);
    assert_eq!(
        mir::lines(&asterion_mir_verify::verify(
            &program,
            Stage::Lowered,
            Cores::ONE
        )),
        "in f0 `main`, local l0 `shown`, statement 0: it gets a number but holds objects, so letting go of it would crash the program"
    );
}

// [ARC-19], [EFF-13]
#[test]
fn the_value_of_a_stop_goes_on_exactly_once() {
    let found = |then: Vec<Statement>| {
        let mut program = calls_make(then);
        let locals = &mut program.functions.first_mut().unwrap().locals;
        let number = locals.last().unwrap().clone();
        locals.extend([number.clone(), number.clone(), number]);
        let counted = asterion_mir_counts::add_counts(program, Cores::ONE);
        mir::lines(&asterion_mir_verify::verify(
            &counted,
            Stage::Counted,
            Cores::ONE,
        ))
    };
    let replaced = |function: RuntimeFunction| {
        let stop = vec![mir::l(4), mir::l(5)];
        Statement::Let(mir::l(6), Value::Runtime(function, stop))
    };
    assert_eq!(found(vec![unwind()]), "");
    let twice = found(vec![replaced(RuntimeFunction::StopReplaced), unwind()]);
    assert!(twice.contains("passes it on a second time"), "{twice}");
    // A `break` out of a `handle` carries no object, which its token says.
    let same = Value::Compare {
        operator: Comparison::Equal,
        compared: Compared::Word,
        left: mir::l(5),
        right: mir::l(6),
    };
    let left_with = |class: Class| {
        let leaves = Statement::If {
            condition: mir::l(7),
            then: Block(vec![mir::ret(0)]),
            otherwise: Block(vec![unwind()]),
        };
        let token = mir::define(6, Value::Token(class));
        found(vec![token, mir::define(7, same.clone()), leaves])
    };
    assert_eq!(left_with(Class::Number), "");
    assert!(left_with(Class::Object).contains("to nobody here"));
    // It is the result of a `return` inside of a `handle`.
    assert_eq!(found(vec![mir::ret(4)]), "");
    let lost = found(vec![mir::ret(0)]);
    assert!(lost.contains("which is passed on to nobody here"), "{lost}");
    // This one takes the value only if it is stopped itself.
    let left = Statement::Stopped {
        value: mir::l(7),
        signal: mir::l(8),
        then: Block(vec![Statement::Unwind {
            value: mir::l(7),
            signal: mir::l(8),
        }]),
    };
    assert_eq!(
        found(vec![replaced(RuntimeFunction::DeferLeave), left, unwind()]),
        ""
    );
}
