//! The ways out of a panic inside `catch_panic` (MOD-30): in a program that calls it, every value
//! that can panic is checked, and the check lets go of what the function owns.

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_mir::{Block, Class, LabelId, Operator, Program, Statement, Unfit, Value};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

/// `main` calls `catch_panic` with a closure of `work`, which holds text, calls `look`, adds, and
/// panics with its text if its second parameter is 1.
fn catching() -> Program {
    let main = mir::function(
        "main",
        0,
        "closure* handlers objects caught*",
        vec![
            mir::define(0, Value::Closure(asterion_mir::FunctionId(1), Vec::new())),
            mir::define(1, Value::Number(0)),
            mir::define(2, Value::Number(1)),
            mir::define(
                3,
                Value::Runtime(
                    RuntimeFunction::CatchPanic,
                    vec![mir::l(0), mir::l(1), mir::l(2)],
                ),
            ),
            mir::ret(3),
        ],
    );
    let work = mir::function(
        "work",
        2,
        "closure* flag s* t* looked one sum",
        vec![
            mir::define(2, mir::static_text()),
            mir::define(3, mir::join(2, 2)),
            mir::define(4, mir::call(2, &[1])),
            mir::define(5, Value::Number(1)),
            mir::define(
                6,
                Value::Arithmetic {
                    operator: Operator::Add,
                    number: NumberType::I32,
                    left: mir::l(4),
                    right: mir::l(5),
                    unfit: Unfit::Panics(None),
                },
            ),
            mir::when(1, vec![Statement::Panic(mir::l(3), None)], vec![]),
            mir::ret(6),
        ],
    );
    let look = mir::function("look", 1, "n", vec![mir::ret(0)]);
    mir::program(vec![main, work, look])
}

// [MOD-30]
#[test]
fn every_way_out_of_a_panic_lets_go_of_what_the_function_owns() {
    assert_eq!(
        mir::counted(catching(), 1),
        "\
work(l0, l1)
  locals: l0 closure (object), l1 flag (number), l2 s (object), l3 t (object), l4 looked (number), l5 one (number), l6 sum (number), l7 panicked (number), l8 signal (number), l9 panicked (number), l10 signal (number)
 0  l2 = static s0
 1  l3 = runtime ast_text_join(l2, l2)
 2  drop l2
 3  l4 = call f2(l1)
 4  if stopped l7 l8 {
 5    drop l3
 6    unwind l7 l8
    }
 7  l5 = number 1
 8  l6 = add i32 l4 l5
 9  if stopped l9 l10 {
10    drop l3
11    unwind l9 l10
    }
12  if l1 {
13    panic l3
    } else {
14    drop l3
    }
15  return l6
"
    );
}

// [MOD-30]
#[test]
fn a_program_that_never_catches_a_panic_needs_no_checks() {
    let mut program = catching();
    if let Some(main) = program.functions.get_mut(0) {
        main.body.0.truncate(0);
        main.body.0.push(mir::define(1, Value::Number(0)));
        main.body.0.push(mir::ret(1));
    }
    assert_eq!(
        mir::counted(program, 1),
        "\
work(l0, l1)
  locals: l0 closure (object), l1 flag (number), l2 s (object), l3 t (object), l4 looked (number), l5 one (number), l6 sum (number)
0  l2 = static s0
1  l3 = runtime ast_text_join(l2, l2)
2  drop l2
3  l4 = call f2(l1)
4  l5 = number 1
5  l6 = add i32 l4 l5
6  if l1 {
7    panic l3
   } else {
8    drop l3
   }
9  return l6
"
    );
}

// [ARC-19]
#[test]
fn a_value_that_can_panic_without_a_check_is_a_mistake_where_panics_are_caught() {
    let mut program = asterion_mir_counts::add_counts(catching(), Cores::ONE);
    if let Some(work) = program.functions.get_mut(1) {
        let first = work
            .body
            .0
            .iter()
            .position(|statement| matches!(statement, Statement::Stopped { .. }));
        if let Some(first) = first {
            work.body.0.remove(first);
        }
    }
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted, Cores::ONE);
    assert_eq!(
        mir::lines(&mistakes),
        "in f1 `work`, statement 3: no `Stopped` checks the stop signal that this value can give"
    );
}

// [EFF-33]
#[test]
fn a_clause_gives_back_its_turn_on_the_way_out_of_a_panic() {
    let mut program = catching();
    let clause = mir::function(
        "clause",
        2,
        "closure* turn* taken looked given",
        vec![
            mir::define(
                2,
                Value::Runtime(RuntimeFunction::TurnTake, vec![mir::l(1)]),
            ),
            mir::define(3, mir::call(2, &[2])),
            mir::define(
                4,
                Value::Runtime(RuntimeFunction::TurnGive, vec![mir::l(1)]),
            ),
            mir::ret(3),
        ],
    );
    program.functions.push(clause);
    assert_eq!(
        mir::counted(program, 3),
        "\
clause(l0, l1)
  locals: l0 closure (object), l1 turn (object), l2 taken (number), l3 looked (number), l4 given (number), l5 panicked (number), l6 signal (number), l7 turned (number)
0  l2 = runtime ast_turn_take(l1)
1  l3 = call f2(l2)
2  if stopped l5 l6 {
3    l7 = runtime ast_turn_give(l1)
4    unwind l5 l6
   }
5  l4 = runtime ast_turn_give(l1)
6  return l3
"
    );
}

/// `catching` as a program that answers requests: `main` has the server call the closure.
fn answering() -> Program {
    let mut program = catching();
    for main in program.functions.iter_mut().take(1) {
        for statement in &mut main.body.0 {
            if let Statement::Let(_, Value::Runtime(function, _)) = statement {
                *function = RuntimeFunction::HttpCallHandler;
            }
        }
    }
    program
}

// [PRG-100]
#[test]
fn a_program_that_answers_requests_has_the_same_checks_and_keeps_its_own_ways_out() {
    assert_eq!(mir::counted(answering(), 1), mir::counted(catching(), 1));
    // The lowering made this way out, which does something for each stop, also for a panic.
    let own = mir::function(
        "own",
        1,
        "n called value signal looked",
        vec![
            mir::define(1, mir::call(2, &[0])),
            Statement::Stopped {
                value: mir::l(2),
                signal: mir::l(3),
                then: Block(vec![
                    mir::define(4, Value::Runtime(RuntimeFunction::DeferEnter, Vec::new())),
                    Statement::Unwind {
                        value: mir::l(2),
                        signal: mir::l(3),
                    },
                ]),
            },
            mir::ret(1),
        ],
    );
    let with_own = |mut program: Program| {
        program.functions.push(own.clone());
        mir::counted(program, 3)
    };
    let kept = with_own(answering());
    assert_eq!(
        kept,
        "\
own(l0)
  locals: l0 n (number), l1 called (number), l2 value (number), l3 signal (number), l4 looked (number)
0  l1 = call f2(l0)
1  if stopped l2 l3 {
2    l4 = runtime ast_defer_enter()
3    unwind l2 l3
   }
4  return l1
"
    );
    // A panic that `catch_panic` catches leaves first, without the deferred code.
    assert!(
        with_own(catching()).contains("compare"),
        "{}",
        with_own(catching())
    );
}

/// The program of `catching`, in which the addition of `work` gives a stop signal in place of a panic, and `checks`
/// says whether a jump comes after it.
fn quiet(checks: Vec<Statement>) -> Program {
    let mut program = catching();
    let Some(Block(work)) = program.functions.get_mut(1).map(|work| &mut work.body) else {
        return program;
    };
    let after = work.split_off(5);
    let mut inside = vec![mir::define(4, mir::call(2, &[1]))];
    inside.push(mir::define(
        5,
        Value::Arithmetic {
            operator: Operator::Add,
            number: NumberType::I32,
            left: mir::l(4),
            right: mir::l(4),
            unfit: Unfit::Stops,
        },
    ));
    inside.extend(checks);
    work.truncate(2);
    work.push(Statement::Labeled(LabelId(0), Block(inside)));
    work.extend(after.into_iter().skip(1));
    if let Some(work) = program.functions.get_mut(1) {
        for name in ["nothing", "signal"] {
            let mut local = work.locals.first().unwrap().clone();
            name.clone_into(&mut local.name);
            local.class = Class::Number;
            work.locals.push(local);
        }
        work.body.0.pop();
        work.body.0.push(mir::ret(1));
    }
    program
}

// [ARC-19], [MOD-30]
#[test]
fn a_calculation_that_says_nothing_needs_its_check_and_has_no_message() {
    let jumps = Statement::Stopped {
        value: mir::l(7),
        signal: mir::l(8),
        then: Block(vec![Statement::Break(LabelId(0))]),
    };
    let text = mir::counted(quiet(vec![jumps]), 1);
    let [_, after] = text
        .split_once("quietly add")
        .map(<[&str; 2]>::from)
        .unwrap();
    // A stop of this kind goes nowhere but to the jump, also in a program that catches panics.
    assert!(
        after.contains("break '0") && !after.contains("unwind"),
        "{text}"
    );
    let mistakes = asterion_mir_verify::verify(&quiet(vec![]), Stage::Lowered, Cores::ONE);
    let lines: Vec<String> = mistakes.iter().map(ToString::to_string).collect();
    assert!(
        lines.iter().any(|line| line.contains("signal")),
        "{lines:?}"
    );
}
