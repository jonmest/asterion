//! Programs that cannot be compiled.

use insta::assert_snapshot;

use crate::program;

/// The problems of a program that does not compile.
fn problems(text: &str) -> String {
    let compilation = program::compile(text);
    assert!(compilation.program.is_none());
    program::problems(&compilation).join("\n")
}

#[test]
fn not_supported_yet() {
    assert_snapshot!(problems(include_str!("../cases/unsupported.ast")));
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

// [PRG-28], [TYP-24]
#[test]
fn only_an_open_record_of_columns_can_derive_from_row() {
    for (code, message) in [
        (
            "type A = | B deriving (FromRow)",
            "a row is read as a record that is not `opaque`",
        ),
        (
            "opaque type A = { b: i32 } deriving (FromRow)",
            "a row is read as a record that is not `opaque`",
        ),
        (
            "type B = { c: i32 }\ntype A = { b: B } deriving (FromRow)",
            "FromColumn",
        ),
        ("opaque type A = i32 deriving (FromRow)", "FromRow"),
    ] {
        let problems = problems(code);
        assert!(problems.contains(message), "{code}\n{problems}");
    }
}

// [PRG-28], [TYP-24], [MOD-21]
#[test]
fn only_an_opaque_type_around_another_can_derive_from_column() {
    let one_value = "a column is read as one value";
    for (code, message) in [
        ("type A = | B deriving (FromColumn)", one_value),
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
    let opaque = "arguments are read as a type that is not `opaque`";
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
    let opaque = "values that are made up could break what an `opaque` type promises";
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

// [PRG-32], [TYP-24], [MOD-21]
#[test]
fn a_type_of_attributes_can_derive_them_and_an_opaque_one_names_its_check() {
    for (code, message) in [
        (
            "type B = { c: i32 }\ntype A = { b: B } deriving (ToAttribute)",
            "`B` does not implement `ToAttribute`",
        ),
        (
            "opaque type A = i32 deriving (FromAttribute)",
            "as in `FromAttribute(parse)`",
        ),
        (
            "type A = { b: i32 } deriving (FromAttribute(parse))",
            "write `FromAttribute`",
        ),
        (
            "type A = { b: i32 } deriving (ToAttribute(parse))",
            "`ToAttribute` cannot have a function in parentheses",
        ),
    ] {
        let problems = problems(code);
        assert!(problems.contains(message), "{code}\n{problems}");
    }
}

// [PRG-33]
#[test]
fn a_secret_in_a_log_a_text_or_json_does_not_compile() {
    let imports = "import std/log with Log, Secret\n";
    for (code, message) in [
        (
            "fn f(key: Secret[String]) -> Unit does Log { log.info(\"a\", [log.field(\"k\", key)]) }",
            "`Secret[String]` does not implement `Encode`",
        ),
        (
            "fn f(key: Secret[String]) -> String { \"${key}\" }",
            "`Secret[String]` does not implement `Display`",
        ),
        (
            "type A = { key: Secret[String] } deriving (Encode)",
            "`Secret[String]` does not implement `Encode`",
        ),
    ] {
        let problems = problems(&format!("{imports}{code}"));
        assert!(problems.contains(message), "{code}\n{problems}");
    }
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

// [TYP-18]
#[test]
fn a_hole_reports_its_type_and_checking_goes_on() {
    let found = problems("fn f(x: i32) -> String {\n  let _: String = ?rest\n  x + 1\n}\n");
    assert!(found.contains("warning[TYP-18]"), "{found}");
    assert!(found.contains("`?rest`"), "{found}");
    assert!(found.contains("should be `String`"), "{found}");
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
fn unused_parameters_and_variables_that_only_get_values() {
    let compilation = program::compile(
        "import std/foreign with IO\n\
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
        "main.ast:4 warning[ARC-21] `count` gets values, but they are never used",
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
        "fn main() -> Unit does Env { let _ = Env.args() }\n",
        "fn main() -> Unit does Files { Files.remove(\"a\") }\n",
    ] {
        let found = problems(code);
        assert!(found.contains("error[MOD-24]"), "{code}\n{found}");
    }
    // `Console` alone is in the prelude, with `print` and `print_line`.
    let code =
        "fn main() -> Unit does Console {\n  Console.print_line(\"a\")\n  print_line(1)\n}\n";
    let compilation = program::compile(code);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
}

// [EFF-31]
#[test]
fn tasks_cannot_use_outer_mut_or_local_values() {
    let cases = [
        (
            "import std/async with Async\n\
             fn run() -> Unit does Async {\n  \
               let mut total = 0\n  \
               async.scope(fn(s) { s.start(fn() { total = total + 1 }) })\n\
             }\n",
            "EFF-31",
            "total",
        ),
        (
            "import std/async with Async\n\
             fn run() -> i32 does Async {\n  \
               let mut total = 0\n  \
               async.scope(fn(s) { let t = s.spawn(fn() total); t.wait() })\n\
             }\n",
            "EFF-31",
            "total",
        ),
        (
            "import std/async with Async\n\
             fn run() -> i32 does Async {\n  \
               let mut total = 0\n  \
               async.scope(fn(s) { async.spawn(s, fn() total).wait() })\n\
             }\n",
            "EFF-31",
            "total",
        ),
        (
            "import std/async with Async\n\
             type Tx = { id: i32 }\n\
             fn run(tx: local Tx) -> Unit does Async {\n  \
               async.scope(fn(s) { s.start(fn() { let _ = tx.id }) })\n\
             }\n",
            "EFF-31",
            "tx",
        ),
        (
            "import std/async with Async\n\
             fn run(work: fn() -> Unit does Async) -> Unit does Async {\n  \
               async.scope(fn(s) { s.start(work) })\n\
             }\n",
            "EFF-31",
            "work",
        ),
        (
            "import std/async with Async\n\
             fn run() -> Unit does Async {\n  \
               async.scope(fn(s) { s.start(fn() { s.start(fn() ()) }) })\n\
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
            "import std/async with Async, Channel\n\
             fn run() -> Unit does Async {\n  \
               let mut count = 0\n  \
               async.scope(fn(s) {\n    \
                 let jobs: Channel[fn() -> Unit] = s.channel(1)\n    \
                 let _ = try jobs.send(fn() { count = count + 1 })\n  \
               })\n\
             }\n",
            "MODE-20",
            "count",
        ),
        (
            "import std/async with Async, Channel\n\
             type Tx = { id: i32 }\n\
             fn run(tx: local Tx) -> Unit does Async {\n  \
               async.scope(fn(s) {\n    \
                 let txs: Channel[Tx] = s.channel(1)\n    \
                 let _ = try txs.send(tx)\n  \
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
        "import std/async with Async, Scope\n\
         fn run() -> Scope[()] does Async { async.scope(fn(s) s) }\n",
    );
    assert!(escaped.contains("error[MODE-05]"), "{escaped}");

    let inner_only = problems(
        "import std/async with Async\n\
         effect Inner { fn ping() -> Unit }\n\
         fn run() -> Unit does Async {\n  \
           async.scope(fn(s) {\n    \
             handle {\n      \
               Inner.ping()\n      \
               s.start(fn() Inner.ping())\n    \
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
        "import std/async with Async, Scope\nfn f(_s: local Scope[i32]) -> Unit does Async {}\n",
        "fn f(_x: Option[Fail[i32]]) -> Unit {}\n",
        "import std/async with Async, Scope\nfn f[T](_x: T, _s: local Scope[T]) -> Unit does Async {}\n",
    ] {
        let found = problems(code);
        assert!(found.contains("error[EFF-38]"), "{code}\n{found}");
    }
    let valid = program::compile(
        "import std/async with Async, Scope\n\
         effect Log { fn write(msg: String) -> Unit }\n\
         fn helper[E](s: local Scope[(Log, E)]) -> Unit does Async {\n  \
           s.start(fn() Log.write(\"ok\"))\n\
         }\n\
         fn only_scope[E](s: local Scope[E]) -> Unit does Async {\n  \
           s.start(fn() ())\n\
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
               let kept = 5\n  \
               let _ = kept + 1\n  \
               let _ = [kept]\n  \
               let _ = kept.max(1)\n  \
               let _ = f(3, kept)\n\
             }",
            "main.ast:4 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `kept_value`",
        ),
        (
            "fn main() -> Unit {\n  let mut kept = 0\n  kept = kept + 1\n  let _ = kept\n}",
            "main.ast:2 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `kept_value`",
        ),
        (
            "fn f(with: i32) -> i32 { with }\n\nfn main() -> Unit { let _ = f(1) }",
            "main.ast:1 error[LEX-11] `with` is a word of the language and cannot be a name: choose another name, such as `with_value`",
        ),
        (
            "fn local() -> i32 { 1 }\n\nfn main() -> Unit { let _ = local() }",
            "main.ast:1 error[LEX-11] `local` is a word of the language and cannot be a name: choose another name, such as `local_value`",
        ),
        (
            "fn main() -> Unit {\n  let _ = match 1 {\n    kept => kept\n  }\n}",
            "main.ast:3 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `kept_value`",
        ),
        (
            "fn main() -> Unit {\n  let f = fn(kept) kept\n  let _ = f(1)\n}",
            "main.ast:2 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `kept_value`",
        ),
        (
            "fn main() -> Unit {\n  for kept in [1, 2] {\n    let _ = kept\n  }\n}",
            "main.ast:2 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `kept_value`",
        ),
    ]);
}

// [LEX-11]
#[test]
fn a_reserved_word_in_a_type_variant_field_or_module_gives_one_message() {
    keyword_cases(&[
        (
            "type kept = i32\n\nfn main() -> Unit {\n  let x: kept = 1\n  let _ = x\n}",
            "main.ast:1 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `KeptValue`",
        ),
        (
            "type kept = { value: i32 }\n\nfn main() -> Unit {\n  let x: kept = kept { value: 1 }\n  let _ = x\n}",
            "main.ast:1 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `KeptValue`",
        ),
        (
            "type Mode = | once | Many\n\nfn main() -> Unit {\n  let x: Mode = once\n  let _ = x\n}",
            "main.ast:1 error[LEX-11] `once` is reserved for later and cannot be a name: choose another name, such as `OnceValue`",
        ),
        (
            "type Mode = once | Many\n\nfn main() -> Unit {\n  let x: Mode = once\n  let _ = x\n}",
            "main.ast:1 error[LEX-11] `once` is reserved for later and cannot be a name: choose another name, such as `OnceValue`",
        ),
        (
            "type Mode = | once | Many\n\nfn f(m: Mode) -> i32 { match m { once => 1, Many => 2 } }\n\nfn main() -> Unit { let _ = f(once) }",
            "main.ast:1 error[LEX-11] `once` is reserved for later and cannot be a name: choose another name, such as `OnceValue`",
        ),
        (
            "type T = { type: i32 }\n\nfn main() -> Unit {\n  let value = T { type: 1 }\n  let _ = value.type\n}",
            "main.ast:1 error[LEX-11] `type` is a word of the language and cannot be a name: choose another name, such as `type_value`",
        ),
        (
            "//! file: kept\npub fn value() -> i32 = 1\n//! file: main\nimport kept\nfn main() -> Unit { let _ = kept.value() }",
            "main.ast:1 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `kept_value`",
        ),
        (
            "//! file: kept\npub type Item = i32\n//! file: main\nimport kept\nfn main() -> Unit { let _: kept.Item = 1 }",
            "main.ast:1 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `kept_value`",
        ),
    ]);
}

// [LEX-11]
#[test]
fn a_keyword_used_as_a_name_without_a_declaration_gives_one_message() {
    let cases = [
        (
            "fn f(x: i32) -> i32 = x\n\nfn main() -> Unit {\n  let _ = f(local)\n}",
            "main.ast:4 error[GRM-21] expected an expression, found `local`",
        ),
        (
            "fn f(x: i32) -> i32 = x\n\nfn main() -> Unit {\n  let _ = f(with)\n}",
            "main.ast:4 error[GRM-21] expected an expression, found `with`",
        ),
        (
            "fn main() -> Unit {\n  let value = 1\n  let _ = value.type\n}",
            "main.ast:3 error[LEX-11] `type` is a word of the language and cannot be a name: choose another name, such as `type_value`",
        ),
        (
            "fn main() -> Unit {\n  let _ = 1 |> local()\n}",
            "main.ast:2 error[LEX-11] `local` is a word of the language and cannot be a name: choose another name, such as `local_value`",
        ),
        (
            "fn main() -> Unit {\n  let x: kept = 1\n  let _ = x\n}",
            "main.ast:2 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `KeptValue`",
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
    let code = "fn f(a: i32) -> i32 = a\n\nfn main() -> Unit does Console {\n  let kept = 5\n  let x = f(kept)\n}";
    let compilation = program::compile(code);
    assert_eq!(
        program::problems(&compilation),
        [
            "main.ast:4 error[LEX-11] `kept` is a word of the language and cannot be a name: choose another name, such as `kept_value`"
        ]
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
         import rooms with Rooms\n\
         fn all() -> Rooms { Rooms { all: [Room { id: 1 }] } }\n\
         fn main() -> Unit { console.log(\"a\") }\n",
    );
    let notes = compilation.diagnostics.iter();
    let notes: Vec<&str> = notes
        .flat_map(|diagnostic| diagnostic.report().notes())
        .map(String::as_str)
        .collect();
    assert_eq!(
        notes,
        [
            "write `import rooms with Room` at the top of the file",
            "write `import std/console` at the top of the file",
            "a line is written with `print_line(...)`",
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
        ("items.append(3)", "`items = items.push(item)`"),
        ("items.for_each(fn(n) print_line(n))", "`for item in items"),
        ("print_line(items.reduce(fn(a, b) a + b))", "`items.fold("),
        ("print_line(items.indexOf(2))", "`items.position("),
        ("print_line(text.substring(0, 1))", "`text.skip(from)"),
        (
            "print_line(text.index_of(\"b\"))",
            "`text.split_once(part)`",
        ),
        ("print_line(text.to_i32())", "`i32.parse(text)`"),
        ("print_line(text.toUpperCase())", "`text.to_upper()`"),
        ("print_line(text[0])", "`text.chars()`"),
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
    let notes = notes("handle print_line(1) { Console.print_line(\"1\") => resume(()) }");
    assert!(
        notes.join("\n").contains("look at it with `match`"),
        "{notes:?}"
    );
}

// [TYP-25], [TYP-39]
#[test]
fn a_field_without_decode_is_reported_once() {
    let code = "type B = { c: i32 }\n\
                type A = { b: B, d: Option[B] } deriving (Decode)\n\
                type D = | E(B) | F { b: B } deriving (Decode)";
    let compilation = program::compile(code);
    let found = program::problems(&compilation);
    assert_eq!(found.len(), 4, "{found:?}");
}
