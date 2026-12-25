//! Tasks that use a handler that goes on after `resume` (EFF-58).

use crate::program;

/// An effect, handlers of it that go on after `resume` and that do not, and functions that use it in
/// tasks.
const AROUND: &str = r"import std/async with Async
import std/time with Duration

pub effect Ask { fn ask(n: i32) -> i32 }

fn later[T, E](body: fn() -> T does (Ask, E)) -> (T, Array[i32]) does E {
  handle (body(), []) {
    Ask.ask(n) => {
      let (value, all) = resume(n * 2)
      (value, all.push(n))
    }
  }
}

fn now[T, E](body: fn() -> T does (Ask, E)) -> T does E {
  handle body() { Ask.ask(n) => resume(n * 2) }
}

fn in_a_task() -> i32 does (Ask, Async) { async.scope(fn(s) s.spawn(fn() Ask.ask(1)).wait()) }

fn waiting() -> i32 does (Ask, Async) {
  Async.sleep(Duration.millis(1))
  Ask.ask(1)
}

fn twice[T, E](body: kept fn() -> T does (Async, E)) -> (T, T) does (Async, E) { async.both(body, body) }

pub type Job[E] = { run: fn() -> i32 does (Async, E) }
";

/// Compiles functions after [`AROUND`], and compares where tasks cannot reach a handler: the line of
/// `code`, and the words before the first comma.
fn compare(code: &str, wanted: &[&str]) {
    let program = format!("{AROUND}{code}");
    let before = AROUND.lines().count();
    // Whoever only looks at the problems sees the same.
    for compilation in [program::compile(&program), program::check(&program)] {
        let problems = program::problems(&compilation);
        let said = problems.iter().map(|problem| {
            let (place, message) = problem.split_once(" error[EFF-58] ").expect(problem);
            let line = place.rsplit(':').next().unwrap().parse::<usize>().unwrap();
            format!("{} {}", line - before, message.split(',').next().unwrap())
        });
        assert_eq!(said.collect::<Vec<_>>(), wanted, "{code}");
    }
}

// [EFF-58]
#[test]
fn a_task_under_a_handler_that_goes_on_is_an_error() {
    let mistakes = [
        "later { async.scope(fn(s) s.spawn(fn() Ask.ask(1)).wait()) }",
        // The block of a scope is in a task too, and so is one with a limit of time.
        "later { async.scope(fn(_) Ask.ask(1)) }",
        "later { async.timeout(Duration.seconds(1)) { Ask.ask(1) } }",
        "later { async.map([1, 2], at_once: 2, change: fn(n) Ask.ask(n)) }",
        // Through functions of the program, by name, as a variable, and with other handlers between.
        "later { in_a_task() }",
        "later(in_a_task)",
        "later { twice(fn() Ask.ask(1)) }",
        "later { now { 1 } + twice(fn() Ask.ask(1)).0 }",
        "later { attempt { in_a_task() } }",
    ];
    for code in mistakes {
        compare(
            &format!("pub fn f() -> Unit does Async {{ let _ = {code} }}\n"),
            &["1 a task uses `Ask` here"],
        );
    }
    compare(
        "pub fn f() -> Unit does Async {\n  let body = fn() in_a_task()\n  let _ = later(body)\n}\n",
        &["2 a task uses `Ask` here"],
    );
    // The first of the handlers is the one that counts.
    compare(
        "pub fn f() -> Unit does Async { let _ = now { later { in_a_task() } } }\n",
        &["1 a task uses `Ask` here"],
    );
    compare(
        "pub fn f(job: Job[Ask]) -> Unit does Async { let _ = later { (job.run)() } }\n",
        &["1 a task uses `Ask` here"],
    );
}

// [EFF-58]
#[test]
fn a_handle_in_the_same_function_and_one_in_a_test_are_named() {
    compare(
        "pub fn f() -> i32 does Async {\n  \
           handle in_a_task() {\n    \
             Ask.ask(n) => { let all = resume(n); all + 1 }\n  }\n}\n\n\
         test \"a\" {\n  with async.simulate\n  let _ = later { in_a_task() }\n}\n",
        &["2 a task uses `Ask` here", "9 a task uses `Ask` here"],
    );
}

// [EFF-58]
#[test]
fn whoever_only_waits_or_runs_the_tasks_itself_can_use_the_handler() {
    for code in [
        "later { waiting() }",
        "later(waiting)",
        "now { in_a_task() }",
        "later { now { in_a_task() } + Ask.ask(2) }",
        // The tasks do not use the effect, or handle it themselves.
        "later { Ask.ask(1) + twice(fn() 1).0 }",
        "later { twice(fn() later { Ask.ask(1) }.0).0 + Ask.ask(3) }",
        "later { async.simulate { in_a_task() } }",
        "async.scope(fn(s) s.spawn(fn() later { waiting() }).wait())",
    ] {
        compare(
            &format!("pub fn f() -> Unit does Async {{ let _ = {code} }}\n"),
            &[],
        );
    }
    // It is known only where it is called, what the body does.
    compare(
        "pub fn f[T](body: fn() -> T does (Ask, Async)) -> Unit does Async { let _ = later(body) }\n\n\
         pub fn g() -> Unit does Async { f(waiting) }\n",
        &[],
    );
    compare(
        "pub fn f[T](body: fn() -> T does (Ask, Async)) -> Unit does Async { let _ = later(body) }\n\n\
         pub fn g() -> Unit does Async { f(in_a_task) }\n",
        &["3 a task uses `Ask` here"],
    );
}
