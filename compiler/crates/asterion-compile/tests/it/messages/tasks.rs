//! Tasks that use a handler that goes on after `resume` (EFF-58), and variables that a clause and the code
//! under its `handle` both use through a call (EFF-33).

use std::fmt::Write as _;

use crate::program;

/// An effect, handlers of it that go on after `resume` and that do not, and functions that use it in
/// tasks.
const AROUND: &str = r"import std/async (Async)
import std/time (Duration)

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

pub trait Go { fn go(local self) -> i32 does Ask, Async }
impl Go for fn() -> i32 does (Ask, Async) { fn go(local self) -> i32 does Ask, Async { self() } }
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
        "later { async.map([1, 2], parallel: 2, change: fn(n) Ask.ask(n)) }",
        // Through functions of the program, by name, as a variable, and with other handlers between.
        "later { in_a_task() }",
        "later(in_a_task)",
        "later { twice(fn() Ask.ask(1)) }",
        "later { now { 1 } + twice(fn() Ask.ask(1)).0 }",
        "later { attempt { in_a_task() } }",
        // As an argument, which has its value before the function that gets it begins.
        "later { async.map([1, 2], parallel: 2, change: fn(n) Ask.ask(n)).sum() }",
        "later { [in_a_task()].map(fn(n) n + 1) }",
        "later { let body = fn() in_a_task(); [body(), body()].len() }",
        "later { [async.timeout(Duration.seconds(1)) { waiting() }].len() }",
    ];
    for code in mistakes {
        compare(
            &format!("pub fn f() -> Unit does Async {{ let _ = {code} }}\n"),
            &["1 a task cannot use `Ask` here"],
        );
    }
    compare(
        "pub fn f() -> Unit does Async {\n  let body = fn() in_a_task()\n  let _ = later(body)\n}\n",
        &["2 a task cannot use `Ask` here"],
    );
    // The first of the handlers is the one that counts.
    compare(
        "pub fn f() -> Unit does Async { let _ = now { later { in_a_task() } } }\n",
        &["1 a task cannot use `Ask` here"],
    );
    compare(
        "pub fn f[G: Go](g: local G) -> Unit does Async { let _ = later { g.go() } }\n",
        &["1 a task cannot use `Ask` here"],
    );
    compare(
        "pub fn f(job: Job[Ask]) -> Unit does Async { let _ = later { (job.run)() } }\n",
        &["1 a task cannot use `Ask` here"],
    );
}

// [EFF-58]
#[test]
fn a_handle_in_the_same_function_and_one_in_a_test_are_named() {
    compare(
        "pub fn f() -> i32 does Async {\n  \
           handle in_a_task() {\n    \
             Ask.ask(n) => { let all = resume(n); all + 1 }\n  }\n}\n\n\
         test \"a\" {\n  with async.simulated\n  let _ = later { in_a_task() }\n}\n",
        &[
            "2 a task cannot use `Ask` here",
            "9 a task cannot use `Ask` here",
        ],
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
        "later { twice(fn() 1).0.max(Ask.ask(1)) }",
        "later { [waiting(), waiting()].map(fn(n) n + 1).sum() }",
        // What a closure does counts where it is called.
        "later { let ask = fn() in_a_task(); now { ask() } }",
        "later { twice(fn() later { Ask.ask(1) }.0).0 + Ask.ask(3) }",
        "later { async.simulated { in_a_task() } }",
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
        &["3 a task cannot use `Ask` here"],
    );
}

// [EFF-58], [EFF-33]
#[test]
fn a_long_chain_of_functions_is_followed_to_its_end() {
    let mut asking = "pub fn f() -> Unit does Async { let _ = later { ask0() } }\n".to_owned();
    let mut noting = String::new();
    for number in 0..100 {
        let next = number + 1;
        let ask = "() -> i32 does (Ask, Async)";
        writeln!(asking, "fn ask{number}{ask} {{ ask{next}() }}").unwrap();
        let noted =
            "[T, E](note: fn(i32) -> Unit does E, body: fn() -> T does (Ask, E)) -> T does E";
        writeln!(
            noting,
            "fn noted{number}{noted} {{ noted{next}(note, body) }}"
        )
        .unwrap();
    }
    asking += "fn ask100() -> i32 does (Ask, Async) { in_a_task() }\n";
    compare(&asking, &["1 a task cannot use `Ask` here"]);

    noting += "fn noted100[T, E](note: fn(i32) -> Unit does E, body: fn() -> T does (Ask, E)) -> T does E { \
               noted(note, body) }\n";
    let user = "fn f() -> i32 does Async { let mut sum = 0; let note = fn(n: i32) { sum += n }; \
                noted0(note) { tasks(); sum = 3 }; sum }\n";
    let problems = program::problems(&program::check(&format!("{NOTING}{noting}{user}")));
    let found = problems
        .iter()
        .filter(|problem| problem.contains("error[EFF-33]"));
    assert_eq!(found.count(), 1, "{problems:?}");
}

// [EFF-58], [ARC-20]
#[test]
fn closures_that_use_each_other_twice_are_looked_at_once() {
    let mut code = "pub fn f() -> Unit does Async {\n  let call0 = fn() Ask.ask(1)\n".to_owned();
    for number in 1..40 {
        let before = number - 1;
        let twice = format!("now {{ call{before}() }} + now {{ call{before}() }}");
        writeln!(code, "  let call{number} = fn() {twice} + call{before}()").unwrap();
    }
    code += "  let _ = later { async.both(call39, call39) }\n}\n";
    compare(&code, &["42 a task cannot use `Ask` here"]);
}

/// Functions that call one argument in a clause, and another one under its `handle`.
const NOTING: &str = r"import std/async (Async)
import std/time (Duration)

pub effect Ask { fn ask(n: i32) -> i32 }

fn noted[T, E](note: fn(i32) -> Unit does E, body: fn() -> T does (Ask, E)) -> T does E {
  handle body() { Ask.ask(n) => { note(n); resume(n) } }
}

fn through[T, E](body: fn() -> T does (Ask, E), note: fn(i32) -> Unit does E) -> T does E {
  let noting = fn(n: i32) note(n)
  noted(noting, fn() body())
}

fn twice[E](note: fn(i32) -> Unit does E) -> Unit does Async, E {
  handle { Async.sleep(Duration.millis(Ask.ask(1).to_i64())); note(2) } {
    Ask.ask(n) => { note(n); resume(n) }
  }
}

pub trait Notes { fn with_notes[T, E](self, note: fn(i32) -> Unit does E, body: fn() -> T does (Ask, E)) -> T does E }
pub type Book = { name: String }
impl Notes for Book {
  fn with_notes[T, E](self, note: fn(i32) -> Unit does E, body: fn() -> T does (Ask, E)) -> T does E {
    noted(note, body)
  }
}

pub trait Note { fn note[E](local self, n: i32, keep: fn(i32) -> Unit does E) -> Unit does E }
impl Note for Book { fn note[E](local self, n: i32, keep: fn(i32) -> Unit does E) -> Unit does E { keep(n) } }

fn with_note[N: Note, T, E](note: local N, keep: fn(i32) -> Unit does E, body: fn() -> T does (Ask, E)) -> T does E {
  handle body() { Ask.ask(n) => { note.note(n, keep); resume(n) } }
}

pub effect Hook { fn run(note: fn(i32) -> Unit, body: fn() -> Unit does (Ask, Async)) -> Unit }

fn hooks[T](body: fn() -> T does (Hook, Async)) -> T does Async {
  handle body() { Hook.run(note, body) => { noted(note) { body() }; resume(()) } }
}

fn simulated[T, E](body: fn() -> T does (Async, E)) -> T does E { async.simulated { body() } }
fn kept[E](body: kept fn() -> i32 does E) -> Job[E] { Job { run: body } }

pub type Job[E] = { run: fn() -> i32 does E }
pub type Once[E] = { run: fn(fn(i32) -> Unit does E) -> Unit does (Async, E) }

pub type Way[E] = { run: fn(fn(i32) -> Unit does E, fn() -> Unit does (Ask, Async, E)) -> Unit does (Async, E) }
fn a_way[E]() -> Way[E] { Way { run: fn(note, body) noted(note, body) } }

fn tasks() -> Unit does Ask, Async { async.scope(fn(s) s.spawn(fn() { let _ = Ask.ask(1) }).wait()) }
fn later() -> Unit does Async { Async.sleep(Duration.millis(1)) }
";

/// Compiles a function that has `mut sum` and `note`, which changes it, after [`NOTING`], and gives back
/// what is said about each line of `code`.
fn said_about_sharing(code: &str) -> Vec<String> {
    let start = "pub fn f(book: Book) -> i32 does Async {\n  let mut sum = 0\n  \
                 let note = fn(n: i32) { sum += n }\n";
    let program = format!("{NOTING}{start}{code}\n  let _ = book\n  sum\n}}\n");
    let before = NOTING.lines().count() + start.lines().count();
    let mut said = Vec::new();
    for compilation in [program::compile(&program), program::check(&program)] {
        let problems = program::problems(&compilation);
        let problems = problems
            .iter()
            .filter(|problem| !problem.contains(" is never used"));
        let problems = problems.map(|problem| {
            let (place, message) = problem.split_once(" error[EFF-33] ").expect(problem);
            let line = place.rsplit(':').next().unwrap().parse::<usize>().unwrap();
            format!("{} {}", line - before, message)
        });
        let problems = problems.collect::<Vec<_>>();
        assert!(said.is_empty() || said == problems, "{code}");
        said = problems;
    }
    said
}

// [EFF-33], [EFF-32]
#[test]
fn a_call_whose_functions_share_a_variable_while_tasks_run_is_an_error() {
    for (code, function) in [
        ("  noted(note) { tasks(); sum = 3 }", "noted"),
        ("  noted(fn(n) { sum += n }) { tasks(); sum = 3 }", "noted"),
        // Two handlers with the same function: each has a turn of its own.
        ("  noted(note) { noted(note) { tasks() } }", "noted"),
        ("  through(fn() { tasks(); note(1) }, note)", "through"),
        ("  book.with_notes(note) { tasks(); sum = 3 }", "with_notes"),
        (
            "  let body = fn() { tasks(); note(3) }; noted(note, body)",
            "noted",
        ),
    ] {
        let said = said_about_sharing(code);
        let wanted = format!("1 two functions that `{function}` gets here use `sum`");
        let [one] = &said[..] else {
            panic!("{code}: {said:?}")
        };
        assert!(one.starts_with(&wanted), "{code}: {said:?}");
    }
    let said = said_about_sharing("  twice(note)");
    let wanted = "1 this function uses `sum`, and `twice` can run it in several tasks";
    assert!(said.len() == 1 && said[0].starts_with(wanted), "{said:?}");
    // Nobody knows what this does with two functions.
    let said =
        said_about_sharing("  let way = a_way(); (way.run)(note, fn() { tasks(); sum = 3 })");
    let wanted = "1 two functions that this call passes use `sum`";
    assert!(said.len() == 1 && said[0].starts_with(wanted), "{said:?}");
    let said = said_about_sharing("  let once = Once { run: twice }; (once.run)(note)");
    let wanted = "1 `twice` runs the function that it gets in several tasks at once";
    assert!(said.len() == 1 && said[0].starts_with(wanted), "{said:?}");
}

// [EFF-59]
#[test]
fn an_operation_takes_no_function_that_changes_a_variable() {
    let user = "pub fn f() -> i32 does Async {\n  let mut sum = 0\n  \
                hooks { Hook.run(fn(n) { sum += n }, fn() { tasks(); sum = 3 }) }\n  sum\n}\n";
    let problems = program::problems(&program::check(&format!("{NOTING}{user}")));
    let found = problems
        .iter()
        .filter(|problem| problem.contains("error[EFF-59]"));
    assert_eq!(found.count(), 2, "{problems:?}");
}

// [EFF-33]
#[test]
fn a_call_whose_functions_share_a_variable_is_fine_without_tasks_beside_each_other() {
    for code in [
        // Only one of the two uses it, or a copy of it.
        "  noted(note) { tasks() }",
        "  let now = sum; noted(note) { tasks(); let _ = now }",
        "  noted(fn(_) ()) { tasks(); sum = 3 }",
        // The code cannot run tasks, or they take turns.
        "  noted(note) { let _ = Ask.ask(1); sum = 3 }",
        "  async.simulated { noted(note) { tasks(); sum = 3 } }",
        "  simulated { noted(note) { tasks(); sum = 3 } }",
        // A copy of a number is no function.
        "  let _ = with_note(book, note) { [1].fold(sum, fn(sum, n) sum + n) }",
        "  noted(note) { async.simulated { later() }; sum = 3 }",
        // The variable belongs to one of them.
        "  noted(note) { let mut sum = 1; tasks(); sum += 1; let _ = sum }",
        "  [1, 2].map(fn(n) { sum += n; n }).fold((), fn(_, n) { sum += n })",
    ] {
        assert_eq!(said_about_sharing(code), Vec::<String>::new(), "{code}");
    }
}

// [EFF-33]
#[test]
fn the_tasks_of_a_test_take_turns() {
    let test = "test \"a\" {\n  let mut sum = 0\n  with simulated\n  with noted(fn(n) sum += n)\n  tasks()\n  \
                sum = 3\n  assert(sum == 3)\n}\n";
    let problems = program::problems(&program::check(&format!("{NOTING}{test}")));
    let errors = problems.iter().filter(|problem| problem.contains("error"));
    assert_eq!(errors.count(), 0, "{problems:?}");
}
