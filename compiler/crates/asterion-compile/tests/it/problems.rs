//! Programs that cannot be compiled.

use asterion_compile::{Origin, Package, Source};
use insta::assert_snapshot;

use crate::program;

/// The problems of a program that does not compile.
fn problems(text: &str) -> String {
    let compilation = program::compile(&program::with_derived(text));
    assert!(compilation.program.is_none());
    program::problems(&compilation).join("\n")
}

/// The problems of a program with everything that their messages say below them.
fn problems_with_advice(text: &str) -> String {
    let compilation = program::compile(text);
    let problems = program::problems(&compilation).into_iter();
    let mut shown = Vec::new();
    for (problem, diagnostic) in problems.zip(&compilation.diagnostics) {
        shown.push(problem);
        let report = diagnostic.report();
        shown.extend(report.notes().iter().map(|note| format!("  {note}")));
        let hints = report.hints().iter();
        shown.extend(hints.map(|hint| format!("  help: {}", hint.message)));
    }
    shown.join("\n")
}

// [PRG-77]
#[test]
fn code_that_is_not_written_yet_is_no_error() {
    let compilation = program::compile(include_str!("../cases/unfinished.ast"));
    assert!(compilation.program.is_some());
    assert_snapshot!(program::problems(&compilation).join("\n"));
}

#[test]
fn every_step_reports_its_errors() {
    for (code, rule) in [
        ("fn f( -> Unit {}", "GRM-21"),
        ("fn f() -> Unit { g() }", "MOD-24"),
        ("import a\n", "MOD-08"),
        ("fn f() -> i32 { true }", "TYP-15"),
        ("fn f() -> i32 { 1.5 }", "TYP-17"),
    ] {
        let problems = problems(code);
        assert!(problems.contains(rule), "{code}\n{problems}");
    }
}

#[test]
fn warnings_do_not_stop_the_program() {
    let compilation = program::compile("fn f() -> Unit { let x = 1 }");
    assert_eq!(program::problems(&compilation).len(), 1);
    assert!(compilation.program.is_some());
}

// [PRG-28], [PRG-217], [TYP-24]
#[test]
fn a_row_is_a_record_of_columns_or_a_type_that_one_column_holds() {
    let kinds = "a row is read as a record that is not `opaque`, whose fields are the columns, or \
                 as a type that is read from one column";
    for (code, message) in [
        ("type A = | B(i32) deriving (FromRow)", kinds),
        ("opaque type A = { b: i32 } deriving (FromRow)", kinds),
        (
            "type B = { c: i32 }\ntype A = { b: B } deriving (FromRow)",
            "`B` does not implement `FromColumn`",
        ),
        (
            "opaque type A = i32 deriving (FromRow)",
            "`A` does not implement `FromColumn`",
        ),
        (
            "type A = { b: Array[i32] } deriving (ToRow)",
            "`Array[i32]` does not implement `ToSql`",
        ),
    ] {
        let problems = problems(code);
        assert!(problems.contains(message), "{code}\n{problems}");
    }
}

// [PRG-215]
#[test]
fn text_is_no_query_and_the_message_shows_one() {
    let code = "import std/database (Query)\n\n\
                fn f(name: String) -> Query { \"select '${name}'\" }\n";
    let problems = problems_with_advice(code);
    assert!(
        problems.contains("write `sql` before the text"),
        "{problems}"
    );
}

// [PRG-215]
#[test]
fn an_array_in_a_query_says_what_to_write_for_it() {
    let code = "import std/database (Query, sql)\n\n\
                fn f(ids: Array[i64]) -> Query { sql\"select 1 where 1 in (${ids})\" }\n";
    let problems = problems_with_advice(code);
    for part in [
        "`Array[i64]` does not implement `ToSql`",
        "`Query.list(items)`, as in `where id in (${Query.list(ids)})`",
        "`Query.array(items)`",
    ] {
        assert!(problems.contains(part), "{problems}");
    }
}

// [PRG-28], [TYP-24], [MOD-21]
#[test]
fn only_an_opaque_type_around_another_can_derive_from_column() {
    let one_value = "`FromColumn` reads one value";
    for (code, message) in [
        ("type A = | B(i32) deriving (FromColumn)", one_value),
        ("type A = { b: i32 } deriving (FromColumn)", one_value),
        (
            "opaque type A = { b: i32 } deriving (FromColumn(c))\n\
             fn c(a: A) -> A does Fail[String] { a }",
            one_value,
        ),
        (
            "opaque type A = i32 deriving (FromColumn)",
            "as in `FromColumn(parse)`",
        ),
        (
            "type B = { c: i32 }\nopaque type A = B deriving (FromColumn(c))\n\
             fn c(b: B) -> A does Fail[String] { A(b) }",
            "`B` does not implement `FromColumn`",
        ),
    ] {
        let problems = problems(code);
        assert!(problems.contains(message), "{code}\n{problems}");
    }
}

// [PRG-52], [TYP-24]
#[test]
fn a_type_of_arguments_is_open_and_has_only_parts_that_can_be_read() {
    let opaque = "`Arguments` cannot be derived for an `opaque` type";
    for (code, message) in [
        ("opaque type A = i32 deriving (Arguments)", opaque),
        ("opaque type A = { b: i32 } deriving (Arguments)", opaque),
        (
            "type B = { c: i32 }\ntype A = { b: B } deriving (Arguments)",
            "`B` does not implement `Arguments`",
        ),
        (
            "type A = | B(fn() -> i32) deriving (Arguments)",
            "does not implement `Arguments`",
        ),
        (
            "type A = { b: i32 } deriving (Arguments(parse))",
            "`Arguments` cannot have a function in parentheses",
        ),
    ] {
        let problems = problems(code);
        assert!(problems.contains(message), "{code}\n{problems}");
    }
}

// [MOD-25], [TYP-24]
#[test]
fn a_type_whose_values_are_made_up_is_open_and_has_only_parts_that_can_be() {
    let opaque = "made-up values would not go through the checks of this `opaque` type";
    for (code, message) in [
        ("opaque type A = i32 deriving (Arbitrary)", opaque),
        ("opaque type A = { b: i32 } deriving (Arbitrary)", opaque),
        (
            "type B = { c: i32 }\ntype A = { b: B } deriving (Arbitrary)",
            "`B` does not implement `Arbitrary`",
        ),
        (
            "type A = | B(fn() -> i32) deriving (Arbitrary)",
            "does not implement `Arbitrary`",
        ),
    ] {
        let problems = problems(code);
        assert!(problems.contains(message), "{code}\n{problems}");
    }
}

// [PRG-33]
#[test]
fn a_secret_in_a_text_or_json_does_not_compile() {
    let imports = "import std/core/secret (Secret)\n";
    for (code, message) in [
        (
            "fn f(key: Secret[String]) -> String { \"${key}\" }",
            "`Secret[String]` does not implement `Display`",
        ),
        (
            "import std/encoding (Encode)\ntype A = { key: Secret[String] } deriving (Encode)",
            "`Secret[String]` does not implement `Encode`",
        ),
    ] {
        let problems = problems_with_advice(&format!("{imports}{code}"));
        assert!(problems.contains(message), "{code}\n{problems}");
        assert!(problems.contains("secret.reveal()"), "{code}\n{problems}");
    }
}

// [PRG-33]
#[test]
fn a_type_without_debug_in_a_log_gets_told_what_to_write() {
    let imports = "import std/observe/log (Field, Log)\n";
    let log = "fn f(a: A) -> Unit does Log { log.info(\"a\", [Field.new(\"a\", a)]) }";
    let compilation = program::compile(&format!("{imports}type A = {{ b: i32 }}\n{log}"));
    let problems = program::problems(&compilation).join("\n");
    assert!(
        problems.contains("`A` does not implement `Debug`"),
        "{problems}"
    );
    let labels: Vec<_> = compilation
        .diagnostics
        .iter()
        .flat_map(|diagnostic| diagnostic.report().labels())
        .map(|label| label.message.as_str())
        .collect();
    assert_eq!(labels, ["add `deriving (Debug)` to this type"]);
}

// [EFF-07]
#[test]
fn an_implementation_with_one_effect_twice_is_only_warned_about() {
    let compilation = program::compile(
        "trait Pick { type Out; fn go(self) -> i32 }\n\
         impl[A, B] Pick for fn() -> Unit does (Fail[A], Fail[B]) {\n\
           type Out = A\n\
           fn go(self) -> i32 { 1 }\n\
         }\n\
         fn one() -> Unit does Fail[i32] { () }\n\
         fn main() -> Unit { let _ = one.go() }\n",
    );
    let problems = program::problems(&compilation);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems
            .iter()
            .all(|problem| problem.contains("warning[EFF-03]"))
    );
    assert!(compilation.program.is_some());
}

#[test]
fn problems_are_sorted_by_their_place() {
    let problems = problems(
        "//! file: b\nfn f() -> i32 { true }\nfn g() -> Unit { let x = 1 }\n//! file: a\nfn h() -> Unit { x }",
    );
    let places = problems.lines().map(|line| line.split_once(' ').unwrap().0);
    assert_eq!(
        places.collect::<Vec<_>>(),
        ["a.ast:1", "b.ast:1", "b.ast:2"]
    );
}

// [MOD-18]
#[test]
fn opaque_types_do_not_coerce_across_modules() {
    let into = problems(
        "//! file: id\npub opaque type Id = i32\npub fn make(n: i32) -> Id { Id(n) }\n\
         //! file: main\nimport id\nfn to_id(n: i32) -> id.Id { n }\n",
    );
    assert!(into.contains("error[TYP-15]"), "{into}");
    assert!(into.contains("this should be `Id`, but is `i32`"), "{into}");
    let from = problems(
        "//! file: id\npub opaque type Id = i32\npub fn make(n: i32) -> Id { Id(n) }\n\
         //! file: main\nimport id\nfn from_id(value: id.Id) -> i32 { value }\n",
    );
    assert!(from.contains("error[TYP-15]"), "{from}");
    assert!(from.contains("this should be `i32`, but is `Id`"), "{from}");
}

// [TYP-16]
#[test]
fn top_level_bindings_need_their_types() {
    for (code, rule) in [
        ("fn f(x) -> i32 { x }\n", "TYP-16"),
        ("fn f(x: i32) { x }\n", "TYP-16"),
        ("fn f(x: i32) does () { () }\n", "TYP-16"),
        ("let limit = [10]\n", "TYP-16"),
        ("let limit = 5000000000\n", "TYP-16"),
    ] {
        let found = problems(code);
        assert!(found.contains("error"), "{code}\n{found}");
        assert!(found.contains(rule), "{code}\n{found}");
    }
}

// [PRG-77]
#[test]
fn code_that_is_not_written_yet_says_its_type_and_checking_goes_on() {
    let found = problems("fn f(x: i32) -> String {\n  let _: String = todo()\n  x + 1\n}\n");
    let wanted = "warning[PRG-77] this code is not written yet and should be `String`, and the \
                  program stops here";
    assert!(found.contains(wanted), "{found}");
    assert!(found.contains("error[TYP-15]"), "{found}");
}

// [MODE-30]
#[test]
fn closures_cannot_form_circles() {
    let self_loop = problems("let f: fn() -> i32 = fn() f()\n");
    assert!(self_loop.contains("error[PRG-04]"), "{self_loop}");
    let mutual = problems("let f: fn() -> i32 = fn() g()\nlet g: fn() -> i32 = fn() f()\n");
    assert!(mutual.contains("error[PRG-04]"), "{mutual}");
    let local = problems("fn run() -> Unit {\n  let mut f = fn() 0\n  f = fn() f()\n  ()\n}\n");
    assert!(local.contains("error[MODE-20]"), "{local}");
    // A parameter for a function holds `local` values, so the closure would fit into it.
    let parameter = problems("fn run(mut f: fn() -> i32) -> i32 {\n  f = fn() f()\n  f()\n}\n");
    assert!(parameter.contains("error[MODE-30]"), "{parameter}");
    let two = problems(
        "fn run(mut f: fn() -> i32, mut g: fn() -> i32) -> i32 {\n  \
         f = fn() g()\n  g = fn() f()\n  f()\n}\n",
    );
    assert!(two.contains("error[MODE-30]"), "{two}");
    // A closure that shares no variable can go into one.
    let other = program::compile(
        "fn run(mut f: fn() -> i32, g: fn() -> i32) -> i32 {\n  f = fn() g() + 1\n  f()\n}\n",
    );
    assert_eq!(program::problems(&other), Vec::<String>::new());
    let functions = "fn f(n: i32) -> i32 { if n <= 0 { 0 } else { g(n - 1) } }\n\
                     fn g(n: i32) -> i32 { if n <= 0 { 1 } else { f(n - 1) } }\n";
    let compilation = program::compile(functions);
    assert!(program::problems(&compilation).is_empty());
    assert!(compilation.program.is_some());
}

// [ARC-28]
#[test]
fn errors_in_one_function_do_not_stop_the_others() {
    let both = problems(
        "type Tx = { id: i32 }\n\
         fn bad(tx: local Tx) -> i32 { tx }\n\
         fn other() -> i32 { true }\n",
    );
    let errors = both.lines().filter(|line| line.contains("error[TYP-15]"));
    assert_eq!(errors.count(), 2, "{both}");
    assert!(!both.contains("MODE-05"), "{both}");
    let modes = problems(
        "type Tx = { id: i32 }\n\
         fn saves(tx: local Tx) -> Tx { tx }\n\
         fn other() -> i32 { true }\n",
    );
    assert!(modes.contains("error[MODE-05]"), "{modes}");
    assert!(modes.contains("error[TYP-15]"), "{modes}");
}

// [ARC-21]
#[test]
fn warnings_do_not_stop_the_program_but_errors_do() {
    let warning = program::compile("fn f() -> Unit { let x = 1 }\n");
    let found = program::problems(&warning);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("warning[ARC-21]"), "{found:?}");
    assert!(warning.program.is_some());
    let error = program::compile("fn f() -> Unit { let x: i32 = true }\n");
    assert!(!program::problems(&error).is_empty());
    assert!(error.program.is_none());
}

// [ARC-21]
#[test]
fn a_module_that_gives_only_implementations_is_used_by_its_import() {
    let shapes = "//! file: shapes\npub trait Area { fn area(self) -> i32 }\n\
                  pub type Square = { side: i32 }\n\
                  //! file: areas\nimport shapes (Area, Square)\n";
    let given = "impl Area for Square { fn area(self) -> i32 { self.side * self.side } }\n";
    let main = "//! file: main\nimport areas\nimport shapes (Area, Square)\n\
                fn f(square: Square) -> i32 { square.area() }\n";
    let found =
        |areas: &str| program::problems(&program::compile(&format!("{shapes}{areas}{main}")));
    assert_eq!(found(given), [""; 0]);
    let more = format!("{given}pub fn one() -> i32 {{ 1 }}\n");
    assert_eq!(
        found(&more),
        ["main.ast:1 warning[ARC-21] `areas` is imported but not used"]
    );
}

// [ARC-21]
#[test]
fn an_import_is_not_called_unused_in_a_file_that_is_not_right_yet() {
    let unused = "import std/core/list\nimport std/time\n";
    let found = |main: &str| {
        let other = format!("//! file: other\n{unused}pub fn one() -> i32 {{ 1 }}\n");
        let main = format!("{other}//! file: main\n{unused}import other\n{main}");
        program::problems(&program::compile(&main))
    };
    let warnings = |file: &str| {
        ["list", "time"].map(|name| {
            let line = if name == "list" { 1 } else { 2 };
            format!("{file}.ast:{line} warning[ARC-21] `{name}` is imported but not used")
        })
    };
    let right = "fn main() { print_line(other.one()) }\n";
    assert_eq!(found(right), [warnings("main"), warnings("other")].concat());
    let wrong = found("fn main() { print_line(other.two()) }\n");
    assert_eq!(wrong.len(), 3, "{wrong:?}");
    assert_eq!(wrong[1..], warnings("other"));
}

// [ARC-21]
#[test]
fn unused_parameters_and_variables_that_only_get_values() {
    let compilation = program::compile(
        "import std/foreign (IO)\n\
         fn f(used: i32, unused: i32, _quiet: i32) -> i32 { used }\n\
         fn g() -> i32 {\n  let mut count = 0\n  count = 1\n  let mut read = 0\n  read = read + 1\n  \
         read\n}\n\
         fn h(value: i32) -> i32 { 0 }\n\
         fn apply(f: fn(i32) -> i32) -> i32 { f(1) }\n\
         fn k() -> i32 { apply(h) }\n\
         trait Size { fn size(self, scale: i32) -> i32 }\n\
         impl Size for i32 { fn size(self, scale: i32) -> i32 { self } }\n\
         extern \"js\" from \"./page.js\" { fn now(zone: String) -> i64 does IO }\n",
    );
    let expected = [
        "main.ast:2 warning[ARC-21] `unused` is never used; write `_unused` if that is on purpose",
        "main.ast:4 warning[ARC-21] `count` is assigned but never read",
    ];
    assert_eq!(program::problems(&compilation), expected);
}

// [ARC-21], [EXP-26]
#[test]
fn a_body_after_equals_warns_about_unused_parameters() {
    let compilation = program::compile(
        "fn f(used: i32, unused: i32) -> i32 = used\n\
         fn h(value: i32) -> i32 =\n  value * 2\n",
    );
    let expected = [
        "main.ast:1 warning[ARC-21] `unused` is never used; write `_unused` if that is on purpose",
    ];
    assert_eq!(program::problems(&compilation), expected);
}

// [ARC-21]
#[test]
fn a_function_used_as_a_value_through_its_type_has_no_unused_parameters() {
    let compilation = program::compile(
        "type Point = { x: i32 }\n\
         fn apply(f: fn(Point, i32) -> i32, p: Point) -> i32 { f(p, 1) }\n\
         fn shifted(p: Point, extra: i32) -> i32 { p.x }\n\
         fn called(p: Point, extra: i32) -> i32 { p.x }\n\
         fn k() -> i32 { apply(Point.shifted, Point { x: 1 }) + Point.called(Point { x: 2 }, 3) }\n",
    );
    let expected =
        ["main.ast:4 warning[ARC-21] `extra` is never used; write `_extra` if that is on purpose"];
    assert_eq!(program::problems(&compilation), expected);
}

// [MOD-20]
#[test]
fn system_effects_are_not_in_the_prelude() {
    for code in [
        "fn main() -> Unit does Clock { let _ = Clock.now() }\n",
        "fn main() -> Unit does Random { let _ = Random.bytes(1) }\n",
        "fn main() -> Unit does Env { let _ = Env.arguments() }\n",
        "fn main() -> Unit does Files { Files.remove(\"a\") }\n",
    ] {
        let found = problems(code);
        assert!(found.contains("error[MOD-24]"), "{code}\n{found}");
    }
    // `Console` alone is in the prelude, with `print` and `print_line`.
    let code = "fn main() -> Unit does Console {\n  print_line(\"a\")\n  print_line(1)\n}\n";
    let compilation = program::compile(code);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
}

// [EFF-31]
#[test]
fn tasks_cannot_use_outer_mut_or_local_values() {
    let cases = [
        (
            "import std/async (Async)\n\
             fn run() -> Unit does Async {\n  \
               let mut total = 0\n  \
               async.scope(fn(s) { s.spawn(fn() { total = total + 1 }) })\n\
             }\n",
            "EFF-31",
            "total",
        ),
        (
            "import std/async (Async)\n\
             fn run() -> i32 does Async {\n  \
               let mut total = 0\n  \
               async.scope(fn(s) { let t = s.spawn(fn() total); t.wait() })\n\
             }\n",
            "EFF-31",
            "total",
        ),
        (
            "import std/async (Async)\n\
             fn run() -> i32 does Async {\n  \
               let mut total = 0\n  \
               async.scope(fn(s) { s.spawn(fn() total).wait() })\n\
             }\n",
            "EFF-31",
            "total",
        ),
        (
            "import std/async (Async)\n\
             type Tx = { id: i32 }\n\
             fn run(tx: local Tx) -> Unit does Async {\n  \
               async.scope(fn(s) { s.spawn(fn() { let _ = tx.id }) })\n\
             }\n",
            "EFF-31",
            "tx",
        ),
        (
            "import std/async (Async)\n\
             fn run(work: fn() -> Unit does Async) -> Unit does Async {\n  \
               async.scope(fn(s) { s.spawn(work) })\n\
             }\n",
            "EFF-31",
            "work",
        ),
        (
            "import std/async (Async)\n\
             fn run() -> Unit does Async {\n  \
               async.scope(fn(s) { s.spawn(fn() { s.spawn(fn() ()) }) })\n\
             }\n",
            "EFF-31",
            "s",
        ),
    ];
    for (code, rule, name) in cases {
        let found = problems(code);
        assert!(found.contains(&format!("error[{rule}]")), "{code}\n{found}");
        assert!(found.contains(&format!("`{name}`")), "{code}\n{found}");
        assert!(found.contains("task"), "{code}\n{found}");
    }
}

// [EFF-23]
#[test]
fn channels_cannot_carry_local_values() {
    let cases = [
        (
            "import std/async (Async, Channel)\n\
             fn run() -> Unit does Async {\n  \
               let mut count = 0\n  \
               async.scope(fn(s) {\n    \
                 let jobs: Channel[fn() -> Unit] = s.channel(1)\n    \
                 let _ = jobs.send(fn() { count = count + 1 })\n  \
               })\n\
             }\n",
            "MODE-20",
            "count",
        ),
        (
            "import std/async (Async, Channel)\n\
             type Tx = { id: i32 }\n\
             fn run(tx: local Tx) -> Unit does Async {\n  \
               async.scope(fn(s) {\n    \
                 let txs: Channel[Tx] = s.channel(1)\n    \
                 let _ = txs.send(tx)\n  \
               })\n\
             }\n",
            "MODE-05",
            "tx",
        ),
    ];
    for (code, rule, name) in cases {
        let found = problems(code);
        assert!(found.contains(&format!("error[{rule}]")), "{code}\n{found}");
        assert!(found.contains(&format!("`{name}`")), "{code}\n{found}");
    }
}

// [EFF-21], [EFF-22]
#[test]
fn scopes_cannot_escape_or_use_inner_only_effects() {
    let escaped = problems(
        "import std/async (Async, Scope)\n\
         fn run() -> Scope[()] does Async { async.scope(fn(s) s) }\n",
    );
    assert!(escaped.contains("error[MODE-05]"), "{escaped}");

    let inner_only = problems(
        "import std/async (Async)\n\
         effect Inner { fn ping() -> Unit }\n\
         fn run() -> Unit does Async {\n  \
           async.scope(fn(s) {\n    \
             handle {\n      \
               Inner.ping()\n      \
               s.spawn(fn() Inner.ping())\n    \
             } { Inner.ping() => resume(()) }\n  \
           })\n\
         }\n",
    );
    assert!(inner_only.contains("error[EFF-06]"), "{inner_only}");
    assert!(inner_only.contains("`Inner`"), "{inner_only}");
}

// [EFF-38]
#[test]
fn scope_and_type_row_arguments_are_checked() {
    for code in [
        "import std/async (Async, Scope)\nfn f(_s: local Scope[i32]) -> Unit does Async {}\n",
        "fn f(_x: Option[Fail[i32]]) -> Unit {}\n",
        "import std/async (Async, Scope)\nfn f[T](_x: T, _s: local Scope[T]) -> Unit does Async {}\n",
    ] {
        let found = problems(code);
        assert!(found.contains("error[EFF-38]"), "{code}\n{found}");
    }
    let valid = program::compile(
        "import std/async (Async, Scope)\n\
         effect Log { fn write(msg: String) -> Unit }\n\
         fn helper[E](s: local Scope[(Log, E)]) -> Unit does Async {\n  \
           s.spawn(fn() Log.write(\"ok\"))\n\
         }\n\
         fn only_scope[E](s: local Scope[E]) -> Unit does Async {\n  \
           s.spawn(fn() ())\n\
         }\n\
         fn run() -> Unit does Async, Log {\n  \
           async.scope(fn(s) {\n    \
             helper(s)\n    \
             only_scope(s)\n  \
           })\n\
         }\n",
    );
    assert_eq!(program::problems(&valid), Vec::<String>::new());
}

/// Programs whose only problem is one reserved word used as a name.
fn keyword_cases(cases: &[(&str, &str)]) {
    for &(code, expected) in cases {
        let compilation = program::compile(code);
        assert_eq!(program::problems(&compilation), [expected], "{code}");
    }
}

// [LEX-11]
#[test]
fn a_reserved_word_in_a_value_name_gives_one_message_for_the_declaration_and_its_uses() {
    keyword_cases(&[
        (
            "fn f(a: i32, b: i32) -> i32 = a + b\n\n\
             fn main() -> Unit does Console {\n  \
               let in = 5\n  \
               let _ = in + 1\n  \
               let _ = [in]\n  \
               let _ = in.max(1)\n  \
               let _ = f(3, in)\n\
             }",
            "main.ast:4 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `in_value`",
        ),
        (
            "fn main() -> Unit {\n  let mut in = 0\n  in = in + 1\n  let _ = in\n}",
            "main.ast:2 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `in_value`",
        ),
        (
            "fn f(with: i32) -> i32 { with }\n\nfn main() -> Unit { let _ = f(1) }",
            "main.ast:1 error[LEX-11] `with` is a word of the language and cannot be a name: choose another name, such as `with_value`",
        ),
        (
            "fn for() -> i32 { 1 }\n\nfn main() -> Unit { let _ = for() }",
            "main.ast:1 error[LEX-11] `for` is a word of the language and cannot be a name: choose another name, such as `for_value`",
        ),
        (
            "fn main() -> Unit {\n  let _ = match 1 {\n    in => in\n  }\n}",
            "main.ast:3 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `in_value`",
        ),
        (
            "fn main() -> Unit {\n  let f = fn(in) in\n  let _ = f(1)\n}",
            "main.ast:2 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `in_value`",
        ),
        (
            "fn main() -> Unit {\n  for in in [1, 2] {\n    let _ = in\n  }\n}",
            "main.ast:2 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `in_value`",
        ),
    ]);
}

// [LEX-11]
#[test]
fn a_reserved_word_in_a_type_variant_field_or_module_gives_one_message() {
    keyword_cases(&[
        (
            "type in = i32\n\nfn main() -> Unit {\n  let x: in = 1\n  let _ = x\n}",
            "main.ast:1 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `InValue`",
        ),
        (
            "type in = { value: i32 }\n\nfn main() -> Unit {\n  let x: in = in { value: 1 }\n  let _ = x\n}",
            "main.ast:1 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `InValue`",
        ),
        (
            "type Mode = | mut | Many\n\nfn main() -> Unit {\n  let x: Mode = mut\n  let _ = x\n}",
            "main.ast:1 error[LEX-11] `mut` is a word of the language and cannot be a name: choose another name, such as `MutValue`",
        ),
        (
            "type Mode = mut | Many\n\nfn main() -> Unit {\n  let x: Mode = mut\n  let _ = x\n}",
            "main.ast:1 error[LEX-11] `mut` is a word of the language and cannot be a name: choose another name, such as `MutValue`",
        ),
        (
            "type Mode = | mut | Many\n\nfn f(m: Mode) -> i32 { match m { mut => 1, Many => 2 } }\n\nfn main() -> Unit { let _ = f(mut) }",
            "main.ast:1 error[LEX-11] `mut` is a word of the language and cannot be a name: choose another name, such as `MutValue`",
        ),
        (
            "type T = { else: i32 }\n\nfn main() -> Unit {\n  let value = T { else: 1 }\n  let _ = value.else\n}",
            "main.ast:1 error[LEX-11] `else` is a word of the language and cannot be a name: choose another name, such as `else_value`",
        ),
        (
            "//! file: in\npub fn value() -> i32 = 1\n//! file: main\nimport in\nfn main() -> Unit { let _ = in.value() }",
            "main.ast:1 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `in_value`",
        ),
        (
            "//! file: in\npub type Item = i32\n//! file: main\nimport in\nfn main() -> Unit { let _: in.Item = 1 }",
            "main.ast:1 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `in_value`",
        ),
    ]);
}

// [LEX-11]
#[test]
fn a_keyword_used_as_a_name_without_a_declaration_gives_one_message() {
    let cases = [
        (
            "fn f(x: i32) -> i32 = x\n\nfn main() -> Unit {\n  let _ = f(else)\n}",
            "main.ast:4 error[GRM-21] expected an expression, found `else`",
        ),
        (
            "fn f(x: i32) -> i32 = x\n\nfn main() -> Unit {\n  let _ = f(with)\n}",
            "main.ast:4 error[GRM-21] expected an expression, found `with`",
        ),
        (
            "fn main() -> Unit {\n  let value = 1\n  let _ = value.else\n}",
            "main.ast:3 error[LEX-11] `else` is a word of the language and cannot be a name: choose another name, such as `else_value`",
        ),
        (
            "fn main() -> Unit {\n  let _ = 1 |> for\n}",
            "main.ast:2 error[LEX-11] `for` is a word of the language and cannot be a name: choose another name, such as `for_value`",
        ),
        (
            "fn main() -> Unit {\n  let x: in = 1\n  let _ = x\n}",
            "main.ast:2 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `InValue`",
        ),
    ];
    for (code, expected) in cases {
        let compilation = program::compile(code);
        assert_eq!(program::problems(&compilation), [expected], "{code}");
    }
}

// [LEX-11]
#[test]
fn a_reserved_word_declared_in_a_function_gives_one_message() {
    let code = "fn f(a: i32) -> i32 = a\n\nfn main() -> Unit does Console {\n  let in = 5\n  let x = f(in)\n}";
    let compilation = program::compile(code);
    assert_eq!(
        program::problems(&compilation),
        [
            "main.ast:4 error[LEX-11] `in` is a word of the language and cannot be a name: choose another name, such as `in_value`"
        ]
    );
}

// [TYP-102], [PRG-20], [GRM-06]
#[test]
fn a_field_with_the_name_of_the_tag_is_an_error() {
    let field = "main.ast:2 error[TYP-102] the field `type` already says which variant it is, so \
                 `Added` cannot have a field with that name in JSON; give one of the two another \
                 name";
    let code = |traits: &str| {
        let ty = "type Event = | Added { type: i32 } | Gone";
        format!("{ty}\n  deriving ({traits})\n")
    };
    let problems = |code: &str| program::problems(&program::compile(&program::with_derived(code)));
    for name in ["Encode", "Decode", "Codec"] {
        let found = problems(&code(&format!("{name}(tag: \"type\")")));
        assert_eq!(found, [field], "{name}");
        let other = problems(&code(&format!("{name}(tag: \"kind\")")));
        assert_eq!(other, Vec::<String>::new());
    }
    assert_eq!(problems(&code("Eq, Debug")), Vec::<String>::new());
    let record = "type Event = { type: i32 } deriving (Codec)";
    assert_eq!(problems(record), Vec::<String>::new());
    let effect = "import std/net/remote (Api)\n\
                  effect Log { fn add(type: String) -> i32 } deriving (Remote)\n\
                  fn api() -> Api { Api { path: \"/api/log\", version: \"1\" } }";
    let found = problems(effect);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("no parameter can have this name"));
}

// [TYP-67]
#[test]
fn a_name_for_the_outside_is_one_that_something_uses() {
    let styles = "`\"camelCase\"`, `\"PascalCase\"`, `\"snake_case\"`, `\"kebab-case\"`, or \
                  `\"UPPER_CASE\"`";
    let nothing = "the name after `as` has no effect, because nothing reads or writes this type; \
                   add a trait that does, such as `deriving (Codec)`";
    for (code, message) in [
        ("type A = { b: u8 } deriving (Codec(names: \"aB\"))", styles),
        (
            "opaque type A = u8 deriving (Decode(a, names: \"camelCase\"))\n\
             fn a(b: u8) -> A does Fail[String] { A(b) }",
            "this type has no fields or variants",
        ),
        ("type A = { b as \"c\": u8 } deriving (Eq, Debug)", nothing),
        ("type A = B as \"b\" | C", nothing),
        (
            "type A = { b as \"c\": u8, c: u8 } deriving (Codec)",
            "two fields have the name `c` in JSON and elsewhere",
        ),
        (
            "type A = B as \"new_one\" | NewOne deriving (Codec(names: \"snake_case\"))",
            "two variants have the name `new_one` in JSON and elsewhere",
        ),
        (
            "type A = { b as \"\": u8 } deriving (Codec)",
            "the name after `as` for `b` is empty",
        ),
        (
            "type A = | B { c as \"type\": u8 } | D deriving (Decode(tag: \"type\"))",
            "`B` cannot have a field with that name in JSON",
        ),
    ] {
        let problems = program::problems(&program::compile(&program::with_derived(code)));
        assert_eq!(problems.len(), 1, "{code}\n{problems:?}");
        assert!(problems[0].contains(message), "{code}\n{problems:?}");
    }
    // The name in the code does not matter where there is one for the outside.
    let code = "type A = | B { type as \"kind\": u8 } | C deriving (Codec(tag: \"type\"))";
    assert_eq!(
        program::problems(&program::compile(&program::with_derived(code))),
        Vec::<String>::new()
    );
}

// [TYP-80], [TYP-81], [TYP-82], [EXP-15]
#[test]
fn the_variant_for_all_other_names_is_refused_where_it_cannot_do_what_it_says() {
    let one = "so only the last variant can have it";
    let holds = "has no fields, or only a `String` for the name that was read, as in \
                 `Other(String) as _`";
    for (code, message) in [
        ("type A = Other as _ | B deriving (Decode)", one),
        ("type A = B | C as _ | D as _ deriving (Decode)", one),
        (
            "type A = B | Other as \"other\" (String) as _ deriving (Decode)",
            "so this variant cannot have a name of its own as well; leave one of the two out",
        ),
        (
            "type A = B | Other(i32) as _ deriving (Decode, FromColumn)",
            holds,
        ),
        (
            "type A = B | Other(String, u8) as _ deriving (Codec, ToSql)",
            holds,
        ),
        (
            "type A = B | Other { name: String } as _ deriving (Decode)",
            holds,
        ),
        ("type A[T] = B | Other(T) as _ deriving (Decode)", holds),
        (
            "type A = B | Other(Text) as _ deriving (Decode)",
            "`Text` is not imported here",
        ),
        (
            "type A = B | Other as _ deriving (Codec)",
            "write `Other(String) as _`, which keeps it, or derive only `Decode`",
        ),
        (
            "type A = B | Other as _ deriving (ToSql)",
            "which keeps it, or derive only `FromColumn`",
        ),
        (
            "type A = B { c: u8 } | Other(String) as _ deriving (Codec(tag: \"type\"))",
            "`Other` keeps only the name of what came and not its fields",
        ),
        (
            "type A = B | Other(String) as _ deriving (Codec(tag: \"type\"))",
            "`Other` keeps only the name of what came and not its fields",
        ),
        (
            "type A = B | Other(String) as _ deriving (Arguments)",
            "`Other` accepts every word",
        ),
        (
            "type A = B | Other(String) as _ deriving (Eq, Debug)",
            "nothing reads or writes this type",
        ),
        (
            "type A = B | Other as _ deriving (Decode)\nfn f(a: A) -> u8 { match a { B => 1 } }",
            "this `match` does not cover `Other`",
        ),
    ] {
        let problems = program::problems(&program::compile(&program::with_derived(code)));
        assert_eq!(problems.len(), 1, "{code}\n{problems:?}");
        assert!(problems[0].contains(message), "{code}\n{problems:?}");
    }
}

// [TYP-24], [PRG-28]
#[test]
fn one_value_of_a_database_is_a_type_whose_variants_all_hold_nothing() {
    let refused = |ty: &str, of: &str| {
        let code = program::with_derived(&format!("{ty} deriving ({of})\n"));
        let problems = program::problems(&program::compile(&code));
        assert!(problems.len() <= 1, "{problems:?}");
        problems.first().cloned().unwrap_or_default()
    };
    for (of, takes) in [
        ("FromColumn", "`FromColumn` reads one value"),
        ("ToSql", "`ToSql` writes one value"),
    ] {
        assert_eq!(refused("type A = Open | Closed", of), "");
        for other in ["type A = Open | Paid(i32)", "type A = { id: i32 }"] {
            let problem = refused(other, of);
            assert!(problem.contains(takes), "{other} deriving {of}: {problem}");
        }
    }
}

// [MOD-31]
#[test]
fn a_name_that_another_module_has_names_the_import_to_write() {
    assert_snapshot!(problems_with_advice(
        "//! file: main\n\
         import std/sky (Route)\n\
         import std/net/http/server (serve)\n\
         import std/time (Request, sleep, Shape, print_line, Some, Nowhere)\n\
         import std/encoding (Null, encode)\n\
         import std/encodng (Decode) as j\n\
         import json\n\
         import std/encoding/compress (Gzip)\n\
         fn f() -> Unit {}\n\
         //! file: uses\n\
         import std/net/http (Request)\n\
         fn a(request: Request) -> Route { request }\n\
         fn b() -> Unit { sleep(1) }\n\
         fn c() -> Unit { let _ = [1, 2] |> sum; let _ = sum([1]); let _ = filled(1, 2) }\n\
         fn d() -> Unit { let _ = http.Shape; let _ = http.sleep(1) }\n\
         fn e() -> Unit { let _ = Gzip }\n\
         fn g() -> Unit { count = 1 }\n"
    ));
}

// [EXP-64], [MOD-32]
#[test]
fn a_function_of_the_type_itself_is_named_before_one_of_its_module() {
    let advice = |body: &str| {
        problems_with_advice(&format!(
            "import std/net/http (Request, Response)\n\
             fn read(page: Response, request: Request) -> Unit {{ let _ = {body} }}\n"
        ))
    };
    for (written, wanted) in [
        (
            "page.text()",
            "`text` is called `read_text` here, as in `value.read_text()`",
        ),
        (
            "page.json()",
            "`json` is called `read_json` here, as in `value.read_json()`",
        ),
        ("page.body()", "`body` is a field, so write `value.body`"),
        (
            "request.text()",
            "`text` is called `read_text` here, as in `value.read_text()`",
        ),
        (
            "request.json()",
            "`json` is called `read_json` here, as in `value.read_json()`",
        ),
        ("request.body()", "`body` is a field, so write `value.body`"),
        // Nothing that an answer can do has this name.
        (
            "page.html()",
            "this function is called as `http.html(page)`",
        ),
    ] {
        let told = advice(written);
        assert!(told.contains(wanted), "{written}: {told}");
    }
}

// [EFF-44], [EFF-19], [EFF-06], [EXP-45]
#[test]
fn a_failure_in_a_clause_is_given_to_the_code_that_called_the_operation() {
    // With `?`, one save that failed ended two services: the handler stood around the server.
    let advice = |error: &str, row: &str, code: &str| {
        problems_with_advice(&format!(
            "type Wrong = {{ text: String }}\n\
             effect Store {{ fn put(text: String) -> i32 does Fail[{error}] }}\n\
             fn save() -> i32 does Fail[Wrong] {{ Fail.raise(Wrong {{ text: \"full\" }}) }}\n\
             fn stored[T, E](body: fn() -> T does (Store, E)) -> T does {row}E {{\n  \
               handle body() {{ Store.put(_) => {{ {code} }} }}\n}}\n"
        ))
    };
    let resumed = "the code that called `put` gets the failure with `resume(Err(error))`";
    for row in ["", "Fail[Wrong], "] {
        for code in ["save(); resume(Ok(1))", "let n = save(); resume(Ok(n + 1))"] {
            let told = advice("Wrong", row, code);
            assert!(told.contains(resumed), "{row} {code}: {told}");
            assert!(!told.contains("to pass the failure on"), "{told}");
        }
    }
    let marked = advice("Wrong", "", "let n = save()?; resume(Ok(n))");
    assert!(
        marked.contains(&format!("leave out `?`: {resumed}")),
        "{marked}"
    );
    assert!(!marked.contains("to the effects of"), "{marked}");

    // The operation cannot fail in this way, so the failure has nowhere else to go.
    let other = advice("String", "", "let n = save()?; resume(Ok(n))");
    assert!(!other.contains(resumed), "{other}");
    // The code of `resume` itself is fine.
    let right = advice("Wrong", "", "resume(save())");
    assert!(!right.contains("error"), "{right}");
}

// [MOD-32], [EXP-39], [EXP-40]
#[test]
fn a_type_of_the_library_is_not_told_to_implement_a_trait_of_the_library() {
    let advice = |body: &str| {
        problems_with_advice(&format!(
            "import std/time (Zone)\nimport std/net/http (Response)\n\
             type Own = {{ id: i32 }}\n\
             fn f(zone: Zone, page: Response, own: Own) -> Unit {{ let _ = {body} }}\n"
        ))
    };
    let of_zone = "it has `all`, `clock_at`, `offset_seconds`, `parse`";
    for (written, wanted) in [
        ("Zone.count()", of_zone),
        ("zone.map(fn(x) x)", of_zone),
        ("Some(1).filter_map(fn(x) x)", "`filter` or `map`"),
    ] {
        let told = advice(written);
        assert!(told.contains(wanted), "{written}: {told}");
        assert!(!told.contains("Iter"), "{written}: {told}");
    }
    // Nothing is close, and there are too many functions for a list.
    for written in ["page.find(1)", "(1, 2).map(fn(x) x)", "5.map(fn(x) x)"] {
        let told = advice(written);
        assert!(told.contains("` has no function `"), "{written}: {told}");
        assert!(!told.contains("Iter"), "{written}: {told}");
    }
    // Here the trait is what is missing.
    for (written, wanted) in [
        ("own.map(fn(x) x)", "`Own` does not implement `Iter`"),
        ("page.max(page)", "`Response` does not implement `Ord`"),
    ] {
        let told = advice(written);
        assert!(told.contains(wanted), "{written}: {told}");
    }
}

// [MOD-31], [EXP-40]
#[test]
fn a_function_that_is_missing_is_named_as_it_is_called() {
    let advice = |code: &str| problems_with_advice(code);
    let made = advice("fn f() -> Unit { let _ = parse(\"1\"); let _ = from_array([1]) }\n");
    assert!(made.contains("write `i32.parse(...)`"), "{made}");
    let maps = "write `Map.from_array(...)` or `Set.from_array(...)`";
    assert!(made.contains(maps), "{made}");
    let of_value = advice("fn f() -> i32 { max(1, 2) }\n");
    let on = "`max` is called on a value of `Array`, `Map` or `Set`, or of a type with `Ord`: write `value.max(...)`";
    assert!(of_value.contains(on), "{of_value}");
    // One of the package itself comes first.
    let own = advice(
        "//! file: main\nfn f() -> i32 { max(1, 2) }\n\
         //! file: sizes\npub fn max(a: i32, b: i32) -> i32 { a + b }\n",
    );
    assert!(own.contains("write `import sizes (max)`"), "{own}");
}

// [MOD-31]
#[test]
fn what_follows_from_a_failed_import_is_not_reported() {
    let import = "import std/jsn (Encode, Json, parse)";
    let code = format!(
        "{import}\n\
         import std/zip (Gzip)\n\
         import std/clok\n\
         type A = {{ x: Json }} deriving (Eq)\n\
         type B = {{ x: i32 }}\n\
         impl Encode for B {{ fn encode(self) -> Json {{ Json.Null }} }}\n\
         fn a[T: Encode](b: B, c: T) -> Json {{ let _ = c.encode(); b.encode() }}\n\
         fn c(json: Json) -> i32 {{ match json {{ Json.Null => 1, Object(_) => 2, _ => 3 }} }}\n\
         fn d() -> Json does Encode {{ parse(\"1\").text() }}\n\
         fn e() -> Unit {{ match Gzip.pack(1) {{ Gzip => (), other => other.to_text() }} }}\n\
         fn f() -> clok.Time {{ handle clok.now() {{ clok.Clock.now() => resume(1) }} }}\n"
    );
    let found = program::problems(&program::compile(&code));
    let modules = ["std/jsn", "std/zip", "std/clok"];
    let expected: Vec<_> = (1..)
        .zip(modules)
        .map(|(line, path)| format!("main.ast:{line} error[MOD-08] there is no module `{path}`"))
        .collect();
    assert_eq!(found, expected);
}

// [MOD-31], [EXP-29]
#[test]
fn a_function_in_front_of_a_text_names_its_import() {
    let problems = problems_with_advice("fn f() -> i32 { sql\"select 1\" }\n");
    let expected = "`sql` is in `std/database`: write `import std/database (sql)`";
    assert!(problems.contains(expected), "{problems}");
}

// [MOD-31]
#[test]
fn a_type_or_an_effect_that_failed_is_not_reported_where_it_is_missed() {
    let code = "import std/missing (Clock, Decode, Problem, Route, open)\n\
                import std/database (Database)\nimport std/encoding/json\n\
                type Search = { search: Option[String] } deriving (Decode)\n\
                type Mine = | NoItems | Other\ntype Yours = | NoItems | More\n\
                effect Keep { fn all() -> Array[Problem] }\n\
                pub fn service() -> Array[Route[(Database, Clock)]] { [] }\n\
                fn read(text: String) -> Option[Search] { json.decode(text).ok() }\n\
                fn found(answer: Result[i32, Problem[Mine]]) -> i32 {\n\
                  match answer { Ok(n) => n, Err(Refused(NoItems)) => 1, Err(_) => 2 }\n}\n\
                fn waits(body: fn() -> i32 does Clock) -> i32 { body() }\n\
                fn wrong() -> i32 does Keep {\n\
                  let opened = open(NoItems, fn(request) request.name.trim())\n\
                  let tried = waits { 1 }\n\
                  opened.len() + Keep.all().map(fn(one) one.size).sum()\n}\n";
    let found = program::problems(&program::compile(code));
    let errors: Vec<_> = found
        .iter()
        .filter(|problem| problem.contains(" error["))
        .collect();
    assert_eq!(
        errors,
        ["main.ast:1 error[MOD-08] there is no module `std/missing`"]
    );
}

// [EXP-26]
#[test]
fn an_assignment_after_equals_says_to_use_a_block() {
    assert_snapshot!(problems(
        "type Counter = { count: i32 }\n\
         fn bump(counter: Counter) -> Unit = counter.count = 1\n"
    ));
}

// [MOD-21]
#[test]
fn several_names_after_decode_on_a_type_say_that_only_remote_takes_them() {
    assert_snapshot!(problems(
        "type Thing = { x: i32 }\n  deriving (Decode(a, b))\n"
    ));
}

// [ARC-22], [MOD-24]
#[test]
fn a_name_that_is_not_imported_is_reported_once_in_a_file() {
    assert_snapshot!(problems(
        "//! file: main\n\
         fn first() -> Unit does Async { Async.sleep(Duration.millis(5)) }\n\
         fn second(limit: Duration) -> Unit does Async { Async.sleep(limit) }\n\
         fn third() -> Unit { let _ = json.parse(\"1\") }\n\
         //! file: other\n\
         fn fourth() -> Unit does Async { () }\n"
    ));
}

// [ARC-22], [MOD-24]
#[test]
fn a_record_that_is_not_imported_names_the_module_that_has_it() {
    let compilation = program::compile(
        "//! file: rooms\n\
         pub type Room = { id: i32 }\n\
         pub type Rooms = { all: Array[Room] }\n\
         //! file: main\n\
         import rooms (Rooms)\n\
         fn all() -> Rooms { Rooms { all: [Room { id: 1 }] } }\n\
         fn main() -> Unit { console.log(\"a\") }\n",
    );
    let reports = || {
        compilation
            .diagnostics
            .iter()
            .map(asterion_diag::Diagnostic::report)
    };
    let hints = reports().flat_map(asterion_diag::Report::hints);
    let hints: Vec<&str> = hints.map(|hint| hint.message.as_str()).collect();
    assert_eq!(
        hints,
        [
            "`Room` is in `rooms`: write `import rooms (Rooms, Room)`",
            "write `import std/system/console` at the top of the file",
        ]
    );
    let notes: Vec<_> = reports().flat_map(asterion_diag::Report::notes).collect();
    assert_eq!(notes, ["a line is written with `print_line(...)`"]);
}

/// What a person who knows another language means, or who confuses two things of this one.
// [MOD-24], [TYP-20], [EXP-19], [PRG-02]
#[test]
fn messages_say_what_was_probably_meant() {
    let text = "text with values in it is written without a letter before it, as in \
                `\"${count} apples\"`";
    assert_eq!(notes("f\"${text}\""), [text]);
    let both = "compare with both ends, as in `'a' <= letter && letter <= 'z'`";
    assert_eq!(notes("print_line(('a'..='z').len())"), [both]);
    let call = "this is a function and not its result: add `(...)` to call it; `print_line` needs \
                this for its type parameter `T`";
    assert_eq!(notes("print_line(i32.min)"), [call]);
    let code = "effect State { fn get() -> i32 }\n\
                fn change() -> Unit does State { State.put(3) }\n\
                type Grid = { cells: Array[i32] }\n\
                fn main(grid: Grid) { for cell in grid { print_line(cell) } }\n";
    let compilation = program::compile(code);
    let reports = compilation.diagnostics.iter();
    let found: Vec<_> = reports
        .flat_map(|diagnostic| diagnostic.report().notes().to_vec())
        .collect();
    assert_eq!(
        found,
        [
            "it has `get`",
            "for the arguments of the program, write `Env.arguments()`, with `import \
             std/system/env (Env)`",
            "write an array in it after `in`, or write `impl Iter for Grid` with `start` and \
             `next`, which `asterion doc Iter` shows",
        ]
    );
}

/// The notes of the messages about `line` in `main`.
fn notes(line: &str) -> Vec<String> {
    let code = format!(
        "fn main() -> Unit does Console, Fail[Never] {{\n\
         let items = [1, 2]\nlet text = \"abc\"\n{line}\n}}\n"
    );
    let compilation = program::compile(&code);
    assert!(compilation.program.is_none(), "{line}");
    let reports = compilation.diagnostics.iter();
    reports
        .flat_map(|diagnostic| diagnostic.report().notes().to_vec())
        .collect()
}

// [ARC-22], [EXP-39], [EXP-42], [MOD-24]
#[test]
fn functions_of_other_languages_say_which_one_does_it_here() {
    for (line, advice) in [
        ("exit(1)", "`Fail.raise(...)`, `main` prints the failure"),
        ("for i in range(3) { print_line(i) }", "`for i in 0..n`"),
        ("print_line(len(items))", "`items.len()`"),
        ("print_line(parseInt(text))", "`i32.parse(text)`"),
        ("print_line(str(1))", "\"${value}\""),
        ("items.append(3)", "`value.push(item)`"),
        ("items.for_each(fn(n) print_line(n))", "`for item in items"),
        ("print_line(items.reduce(fn(a, b) a + b))", "`value.fold("),
        ("print_line((0..3).take(1))", "`value.to_array().take("),
        ("print_line(items.indexOf(2))", "`value.position("),
        ("print_line(text.substring(0, 1))", "`text.skip(from)"),
        (
            "print_line(text.index_of(\"b\"))",
            "`text.split_once(part)`",
        ),
        ("print_line(text.to_i32())", "`i32.parse(text)?`"),
        ("print_line(text.toUpperCase())", "`value.to_upper()`"),
        ("print_line(text[0])", "`text.chars()[position]`"),
        ("print_line((1, 2)[0])", "`pair.0`"),
        ("print_line(Map.from_array([(1, 2)])[1])", "`map.get(key)`"),
    ] {
        let notes = notes(line).join("\n");
        assert!(notes.contains(advice), "{line}\n{notes}");
    }
}

// [EXP-04], [EFF-39]
#[test]
fn a_clause_for_one_value_of_an_argument_says_to_use_match() {
    let notes = notes("handle print_line(1) { Console.write(\"1\") => resume(()) }");
    assert!(
        notes.join("\n").contains("and a `match` in the code"),
        "{notes:?}"
    );
}

// [ARC-21]
#[test]
fn a_function_that_nothing_uses_is_a_warning() {
    let found = |text: &str| program::all_problems(&program::compile(text));
    let warning = |line: u32, name: &str| {
        format!(
            "main.ast:{line} warning[ARC-21] the function `{name}` is never used; write `_{name}` \
             if that is on purpose"
        )
    };
    let text = "fn never() -> i32 { inside() }\nfn inside() -> i32 { 1 }\n\
                fn one(n: i32) -> i32 { other(n) }\nfn other(n: i32) -> i32 { one(n) }\n\
                fn alone(n: i32) -> i32 { alone(n) }\nfn _later() -> i32 { 1 }\n\
                fn main() -> Unit does Console { print_line(\"a\") }\n";
    let expected = [warning(1, "never"), warning(3, "one"), warning(5, "alone")];
    assert_eq!(found(text), expected);
    // What is used by a test, by an implementation, by a check of `deriving`, by a value, as a value,
    // or from another module has none.
    let text = "import std/encoding (Decode)\n\
                type Name = { text: String }\n\
                impl Display for Name { fn display(self) -> String { shown(self) } }\n\
                fn shown(name: Name) -> String { name.text }\n\
                fn helper() -> i32 { 1 }\ntest \"it helps\" { assert(helper() == 1) }\n\
                fn first() -> i32 { 1 }\npub let start: i32 = first()\n\
                fn twice(n: i32) -> i32 { n * 2 }\n\
                pub fn all(items: Array[i32]) -> Array[i32] { items.map(twice) }\n\
                fn length(name: Name) -> usize { name.text.char_len() }\n\
                pub fn sized(name: Name) -> usize { name.length() }\n\
                pub opaque type Count = i32 deriving (Decode(counted))\n\
                fn counted(n: i32) -> Count does Fail[String] { Count(n) }\n";
    let found = found(text);
    assert!(
        found
            .iter()
            .all(|problem| !problem.contains("the function `")),
        "{found:?}"
    );
}

// [ARC-21]
#[test]
fn a_function_of_another_package_has_no_warning() {
    let sources = |text: &str| {
        vec![Source {
            path: "lib.ast".to_owned(),
            module: "lib".to_owned(),
            text: text.to_owned(),
            origin: Origin::Source,
        }]
    };
    let packages = vec![
        Package {
            sources: sources("pub fn used() -> i32 { 1 }\n"),
            ..Package::default()
        },
        Package {
            name: Some("other".to_owned()),
            sources: sources("fn unused() -> i32 { 1 }\n"),
            ..Package::default()
        },
    ];
    let compilation = program::compile_packages(packages);
    assert_eq!(program::all_problems(&compilation), [""; 0]);
}

// [PRG-58], [EXP-29]
#[test]
fn a_date_in_the_program_is_checked_and_reading_one_names_the_tag() {
    assert_snapshot!(problems_with_advice(
        "import std/time (Date, date)\n\
         fn good() -> Date { date\"2028-02-29\" }\n\
         fn missing() -> Date { date\"2027-02-29\" }\n\
         fn other() -> Date { date\"31.12.2027\" }\n\
         fn made(year: i32) -> Date { date\"${year}-01-01\" }\n\
         fn read() -> Date { Date.parse(\"2027-01-31\")? }\n\
         fn from_outside(text: String) -> Date { Date.parse(text)? }\n"
    ));
}

// [PRG-14], [EXP-29]
#[test]
fn a_time_in_the_program_is_checked_and_reading_one_names_the_tag() {
    assert_snapshot!(problems_with_advice(
        "import std/time (Time)\n\
         fn good() -> Time { time\"2027-01-31T09:30:00+01:00\" }\n\
         fn missing() -> Time { time\"2027-02-29T00:00:00Z\" }\n\
         fn no_zone() -> Time { time\"2027-01-31T09:30:00\" }\n\
         fn made(hour: i32) -> Time { time\"2027-01-31T${hour}:00:00Z\" }\n\
         fn read() -> Time { Time.parse(\"2027-01-31T09:30:00Z\")? }\n"
    ));
}

// [TYP-23], [MOD-32]
#[test]
fn an_operator_that_a_type_of_the_library_has_not_names_the_function() {
    assert_snapshot!(problems_with_advice(
        "import std/time (Date, Duration, Time)\n\
         fn end(start: Time, length: Duration) -> Time { start + length }\n\
         fn took(start: Time, end: Time) -> Duration { end - start }\n\
         fn half(length: Duration) -> Duration { length / 2 }\n\
         fn nights(from: Date, to: Date) -> i64 { to - from }\n\
         fn shown(time: Time) -> i32 { time.hour() }\n"
    ));
    let own = problems_with_advice(
        "type Time = { minutes: i32 }\nfn shown(time: Time) -> i32 { time.hour() }\n",
    );
    assert!(!own.contains("to_local"), "{own}");
}

// [MOD-24]
#[test]
fn an_import_near_the_top_of_the_library_is_named_first() {
    assert_snapshot!(problems_with_advice(
        "fn wait() -> Duration { duration\"5s\" }\n"
    ));
}

// [MOD-08], [EXP-29]
#[test]
fn a_tag_with_the_name_of_its_module_is_not_imported_on_its_own() {
    assert_snapshot!(problems_with_advice(
        "import std/text/regex (regex)\n\
         fn good() -> Bool { regex\"a\".is_match(\"b\") }\n"
    ));
}

// [MOD-24], [EXP-29]
#[test]
fn the_advice_for_a_missing_tag_is_an_import_that_works() {
    let program = "fn good() -> Bool { regex\"a\".is_match(\"b\") }\n";
    let advice = problems_with_advice(program);
    let import = "import std/text/regex";
    assert!(
        advice.contains(&format!("write `{import}` at the top")),
        "{advice}"
    );
    let repaired = problems_with_advice(&format!("{import}\n{program}"));
    assert_eq!(repaired, "");
}

// [TYP-55], [EXP-29]
#[test]
fn an_exact_number_in_the_program_is_checked_and_reading_one_names_the_tag() {
    assert_snapshot!(problems_with_advice(
        "import std/core/decimal (Decimal)\n\
         fn good() -> Decimal { decimal\"-2.35\" }\n\
         fn wrong() -> Decimal { decimal\"2,35\" }\n\
         fn made(amount: i32) -> Decimal { decimal\"${amount}.50\" }\n\
         fn read() -> Decimal { Decimal.parse(\"2.35\")? }\n\
         fn from_outside(text: String) -> Decimal { Decimal.parse(text)? }\n"
    ));
}

// [MOD-23]
#[test]
fn an_effect_in_a_test_names_what_the_library_has_for_it() {
    handled(&[
        (
            "std/system/files (Files)",
            "Files.remove(\"a\")",
            "`with files.in_memory(contents: [])`",
        ),
        (
            "std/system/paths",
            "print_line(1)",
            "`console.collected { ... }`",
        ),
        (
            "std/system/random",
            "let _ = random.float()",
            "`with random.seeded(7)`",
        ),
        (
            "std/async (Async)",
            "async.check()",
            "`with async.simulated`",
        ),
        (
            "std/time (Clock)",
            "let _ = Clock.now()",
            "`with time.clock_at(time)`",
        ),
        ("std/net/tcp", "let _ = tcp.open(\"a:1\")", "`tcp.answered`"),
        (
            "std/system/env (Env)",
            "let _ = Env.arguments()",
            "`with env.in_memory(",
        ),
        (
            "std/database with Database, sql",
            "let _ = database.execute(sql\"a\")",
            "`with sqlite.in_memory`",
        ),
    ]);
}

// [PRG-299], [PRG-03]
#[test]
fn the_type_of_what_writes_into_the_log_says_so() {
    let imports = "import std/database/postgres\nimport std/net/grpc\n\
                   import std/net/http (HttpServer)\nimport std/net/kafka\nimport std/net/tcp\n";
    for (name, call) in [
        ("serve", "http.serve(\"a:1\", [])?"),
        ("serve", "grpc.serve(\"a:1\", [])?"),
        ("serve", "tcp.serve(\"a:1\", fn(_) ())?"),
        ("client", "with kafka.client(\"a:1\")?; print_line(\"b\")"),
        (
            "database",
            "with postgres.database(\"a\")?; print_line(\"b\")",
        ),
    ] {
        let said = problems_with_advice(&format!("{imports}\nfn main() {{\n  {call}\n}}\n"));
        let wanted = format!("`{name}` can use the effect `Log`, but nothing handles that effect");
        assert!(said.contains(&wanted), "{call}: {said}");
        let line =
            "write `with log.to_standard_error` at the start of `main`, or `with log.ignored`";
        assert!(said.contains(line), "{call}: {said}");

        // Either of the two is enough.
        for handler in ["to_standard_error", "ignored"] {
            let said = problems_with_advice(&format!(
                "{imports}import std/observe/log\n\nfn main() {{\n  with log.{handler}\n  {call}\n}}\n"
            ));
            assert!(!said.contains("Log"), "{call}: {said}");
        }
    }
}

// [MOD-23]
#[test]
fn an_effect_of_a_service_in_a_test_names_what_the_library_has_for_it() {
    handled(&[
        (
            "std/database/redis (Redis)",
            "let _ = redis.increment(\"a\")",
            "`with redis.in_memory`",
        ),
        (
            "std/cloud/storage (Storage)",
            "let _ = storage.remove(\"a\")",
            "`with storage.in_memory`",
        ),
        (
            "std/web/sessions (SessionStore)",
            "let _ = SessionStore.remove_all(\"a\")",
            "`with sessions.in_memory`",
        ),
        (
            "std/net/kafka",
            "let _ = kafka.send(kafka.text(\"a\", \"b\"))",
            "`kafka.collected { ... }`",
        ),
        (
            "std/net/http",
            "let _ = http.stream_answer(\"text/plain\", body: fn(_) ())",
            "`with http.without_server`",
        ),
        (
            "std/net/http (HttpServer)",
            "let _ = http.serve(\"127.0.0.1:0\", [])",
            "`http.answer`",
        ),
        ("std/observe/log", "log.info(\"a\")", "`with log.ignored`"),
        (
            "std/observe/trace",
            "trace.span(\"a\") { () }",
            "`with trace.ignored`",
        ),
        (
            "std/observe/metrics (Metrics)",
            "let _ = Metrics.text()",
            "`with metrics.in_memory`",
        ),
    ]);
}

/// Compares what is said about each effect that a test does not handle: an import, the code, and the advice.
fn handled(cases: &[(&str, &str, &str)]) {
    for (import, code, advice) in cases {
        let source = format!("import {import}\n\ntest \"it works\" {{ {code} }}\n");
        let problems = problems_with_advice(&source);
        assert!(problems.contains("error[MOD-23]"), "{problems}");
        assert!(problems.contains(advice), "{problems}");
    }
}

// [MOD-24], [EXP-40]
#[test]
fn an_operation_that_is_called_like_a_function_of_its_module_names_the_effect() {
    let source = "import std/system/files (FileError, Files)

fn main() -> Unit does Files, Fail[FileError] { files.create_folder(\"new\") }
";
    let problems = problems_with_advice(source);
    let expected = "`create_folder` is an operation of the effect `Files`: write \
                    `Files.create_folder(...)`";
    assert!(problems.contains(expected), "{problems}");
}

// [TYP-25], [TYP-39]
#[test]
fn a_field_without_decode_is_reported_once() {
    let code = "import std/encoding (Decode)\ntype B = { c: i32 }\n\
                type A = { b: B, d: Option[B] } deriving (Decode)\n\
                type D = | E { b: B } | F { b: B } deriving (Decode(tag: \"type\"))";
    let compilation = program::compile(code);
    let found = program::problems(&compilation);
    assert_eq!(found.len(), 4, "{found:?}");
}

// [ARC-02], [GRM-21]
#[test]
fn code_with_a_missing_brace_gives_no_other_message() {
    let brace = "this `{` is never closed with `}`";
    let inside = "a function inside of another one is a closure";
    for (code, message) in [
        // Without the types that do not fit, the arms that are missing, and names that do not exist.
        (
            "fn one(n: i32) -> i32 {\n  if n > 0 {\n    let m = n + 1\n    m * 2\n\n  n\n}\n",
            brace,
        ),
        (
            "fn kind(n: i32) -> String {\n  match n {\n    0 => \"zero\"\n    1 => {\n      \"one\"\n    \
             _ => \"many\"\n  }\n}\n",
            brace,
        ),
        ("type A = {\n  x: i32,\n", brace),
        (
            "type A = { x: i32 }\n\nimpl Display for A {\n  fn display(self) -> String { \"a\" }\n",
            brace,
        ),
        (
            "fn one(n: i32) -> i32 {\n  fn two(m: i32) -> i32 { m }\n  two(n)\n}\n",
            inside,
        ),
    ] {
        // The code after it is checked, and knows what was declared.
        let code =
            format!("{code}\nfn after(n: i32) -> i32 {{ n }}\n\nfn last() -> String {{ 1 }}\n");
        let found = problems(&code);
        let lines: Vec<_> = found.lines().collect();
        assert_eq!(lines.len(), 2, "{code}\n{found}");
        assert!(found.contains(message), "{code}\n{found}");
        assert!(found.contains("TYP-15"), "{code}\n{found}");
    }
}

// [TYP-48], [LEX-23], [ARC-02]
#[test]
fn operators_for_bits_and_references_cause_no_other_message() {
    let code = "fn low(n: u32) -> u32 {\n  let high = (n >> 4) & 15\n  high + ~n\n}\n\n\
                fn all() -> u32 { low(&3) }\n";
    let found = problems(code);
    let lines: Vec<_> = found.lines().collect();
    assert_eq!(lines.len(), 3, "{found}");
    for (code, function) in [
        ("n.shift_right(4).bit_and(15)", "u32"),
        ("n.bit_or(1).bit_xor(n.bit_not()).shift_left(2)", "i64"),
        ("(n + 1).shift_right(2)", "usize"),
    ] {
        let source = format!("pub fn f(n: {function}) -> {function} {{ {code} }}\n");
        assert!(program::compile(&source).program.is_some(), "{source}");
    }
}

// [EXP-05], [EXP-46], [GRM-11], [ARC-02]
#[test]
fn a_form_of_another_language_is_checked_as_what_was_meant() {
    let pair = "fn pair() -> (i32, i32) { (1, 2) }\n\n";
    let double = "fn double(a: Array[i32]) -> Array[i32] { a.map(fn(n) n * 2) }\n\n";
    for code in [
        "let (mut a, mut b) = pair()\n  a += 1\n  b += a\n  b == 1",
        "let mut (a, b) = pair()\n  a += 1\n  b += a\n  b == 1",
        "match Some(1) {\n    Some(mut a) => { a += 1; a == 2 }\n    None => false\n  }",
        "if let Some(n) = Some(3) && n > 2 { n == 3 } else { false }",
        "if true && let Some(n) = Some(3) { n == 3 } else { false }",
        "if let Some(n) = Some(3) && let Some(m) = Some(n) { n == m } else { false }",
        "[1] |> double == [2] && pair().0 == 1",
    ] {
        let source = format!("{pair}{double}pub fn f() -> Bool {{\n  {code}\n}}\n");
        let found = problems(&source);
        assert_eq!(found.lines().count(), 1, "{source}\n{found}");
    }
}

// [EXP-60], [EFF-18]
#[test]
fn a_stream_with_an_unknown_effect_has_no_message_about_its_question_mark() {
    let source = "import std/core/stream (Stream)

fn read(rows: Stream[i32, Fail[Missing]]) -> Unit does Fail[Missing] {
  for _ in rows? {}
}

fn count(rows: Stream[i32, (Missing, Fail[Missing])]) -> Unit {
  for _ in rows? {}
  let _ = rows.next()?
  let _ = made()?
}

fn made() -> i32 does Fail[Missing] { 1 }
";
    let found = problems_with_advice(source);
    assert!(!found.contains("EXP-60"), "{found}");
    assert!(!found.contains("EFF-18"), "{found}");
    assert!(found.contains("MOD-24"), "{found}");
}

// [PRG-04], [PRG-120]
#[test]
fn a_stream_can_be_a_value_outside_of_functions() {
    let source = "import std/core/stream (Stream)

let numbers: Stream[i32, ()] = Stream.from_items([1])

let maybe: Array[(i32, Stream[i32, ()])] = [(1, Stream.from_items([1]))]

let counts: Array[i32] = Stream.from_items([1]).to_array().unwrap_or([])
";
    assert_eq!(problems_with_advice(source), "");
}

// [EXP-19], [TYP-41]
#[test]
fn an_unknown_type_of_the_values_of_a_stream_is_written_in_the_loop() {
    let source = "import std/core/stream (Stream)
import std/encoding (Decode, DecodeError)
import std/encoding/json

type Sale = { item: String, cents: i64 } deriving (Decode)

fn total(bytes: Stream[Array[u8], ()]) -> i64 does Fail[DecodeError] {
  let mut total = 0
  for sale in json.decode_stream(bytes)? { total += sale.cents }
  for { cents, .. } in json.decode_stream(bytes)? { total += cents }
  let sales = json.decode_stream(bytes)
  for _ in sales? { total += 1 }
  for (name, cents) in json.decode_stream(bytes)? { total += cents; let _ = name }
  total
}
";
    let found = problems_with_advice(source);
    for loop_with_type in ["for sale: Sale in ...", "for { cents, .. }: Sale in ..."] {
        assert!(found.contains(loop_with_type), "{found}");
    }
    let written = source.replace("sale in", "sale: Sale in");
    let found = problems_with_advice(&written.replace("cents, .. }", "cents, .. }: Sale"));
    for loop_with_type in ["for _: String in ...", "for (name, cents): (_, i64) in ..."] {
        assert!(found.contains(loop_with_type), "{found}");
    }
    let written = written
        .replace("cents, .. }", "cents, .. }: Sale")
        .replace("_ in sales", "_: Sale in sales")
        .replace("(name, cents)", "(name, cents): (String, i64)");
    assert_eq!(problems_with_advice(&written), "");
}

// [EXP-60], [EXP-62], [PRG-120], [EFF-18]
#[test]
fn the_question_mark_of_a_stream_stands_at_its_loop() {
    let effects = "does Files, Fail[FileError]";
    let cases = [
        (effects, "for _ in files.lines(\"a\") {}"),
        ("does Files", "for _ in files.lines(\"a\") {}"),
        ("does Files", "for _ in files.lines(\"a\")? {}"),
        (
            "does Files, Fail[Problem]",
            "for _ in files.lines(\"a\") {}",
        ),
        (
            effects,
            "let lines = files.lines(\"a\")?\n  for _ in lines? {}",
        ),
        ("", "for _ in Stream.from_items([1])? {}"),
        ("", "for _ in Stream.from_items([1])?? {}"),
        (effects, "for _ in opened() {}"),
        (effects, "for _ in opened()? {}"),
        (effects, "for _ in opened()?? {}"),
        (
            effects,
            "for _ in files.lines(\"a\").map(fn(line) i32.parse(line)?)? {}",
        ),
        ("does Files", "files.lines(\"a\").to_array()"),
        ("does Files", "files.parts(1)"),
        (
            effects,
            "let ones = Stream.from_items([\"a\"])\n  for _ in ones {}\n  show(ones)?",
        ),
        ("", "let ones: Stream[i32] = Stream.from_items([1])"),
        (effects, "for _ in opened()?.to_array()? {}"),
        (
            "",
            "let _: Stream[i32, ()] = Stream.from_items(files.lines(\"a\"))",
        ),
        (
            "",
            "let ones: Stream[i32, Files, Async] = Stream.from_items([1])",
        ),
    ];
    let shown = cases.map(|(effects, code)| {
        let source = format!(
            "import std/core/stream (Stream)
import std/system/files (FileError, Files)

type Problem = | Disk(FileError)

fn opened() -> Stream[String, (Files, Fail[FileError])] does Fail[FileError] {{
  files.lines(\"a\")
}}

fn show(names: Stream[String, (Files, Fail[FileError])]) -> Unit does Files, Fail[FileError] {{
  for _ in names? {{}}
}}

fn read() -> Unit {effects} {{
  {code}
}}
"
        );
        let problems = problems_with_advice(&source);
        format!("fn read() -> Unit {effects} {{\n  {code}\n}}\n{problems}\n")
    });
    insta::assert_snapshot!(shown.concat());
}

// [EFF-07], [TYP-20], [TYP-06]
#[test]
fn what_is_missing_is_said_as_it_is_written() {
    let effects = "import std/net/http (Http, Route)\n\
        effect Desk { fn left() -> i32 }\n\
        fn small() -> Route[Desk] { Route.get(\"/\", fn(_) http.text(\"${Desk.left()}\")) }\n\
        fn large() -> Route[(Desk, Http)] { Route.get(\"/a\", fn(_) http.text(\"${Desk.left()}\")) }\n\
        fn all() -> Array[Route[(Desk, Http)]] { [large(), small()] }\n";
    let unknown = "import std/crypto (Key)\n\
        import std/net/http (Route)\n\
        import std/web/sessions (Session, SessionSettings)\n\
        fn main() {\n  let settings = SessionSettings.new(Key.new())\n  \
        let routes = [Route.get(\"/\", fn(_) http.text(\"${Session.current().is_some()}\"))]\n  \
        let _ = routes |> Route.around(_, fn(request, next) {\n    \
        with sessions.in_store(settings, request)\n    next()?\n  })\n}\n";
    let message = "import std/encoding/proto/well_known (StringValue)\n\
        fn tea() -> StringValue { StringValue { value: \"tea\" } }\n";
    let all = [effects, unknown, message].map(problems_with_advice);
    assert_eq!(
        all.join("\n"),
        "main.ast:5 error[TYP-15] this element should be a `Route` of `(Desk, Http)`, but is a \
         `Route` of `Desk`\n  declare it as `fn small[E](...) -> Route[(Desk, E)]`, so that its \
         result can be used with more effects\nmain.ast:8 error[TYP-20] `Never` does not implement \
         `Encode`\n  the code does not say what `T` is in `Session[T]` of `in_store`: write it in \
         the type of the code that uses `Session`, as in `does Session[Unit]` or \
         `Route[Session[Unit]]`\nmain.ast:8 error[TYP-20] `Never` does not implement `Decode`\n  \
         the code does not say what `T` is in `Session[T]` of `in_store`: write it in the type of \
         the code that uses `Session`, as in `does Session[Unit]` or \
         `Route[Session[Unit]]`\nmain.ast:2 error[TYP-06] `unknown: Unknown` is missing in this \
         `StringValue`\n  write `{ ..StringValue.empty(), ... }`, which has a value for each field \
         that is not written"
    );
}
