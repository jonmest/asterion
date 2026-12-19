//! Programs with and without mistakes in `tests/cases/`.

use std::fmt::Write;

use insta::assert_snapshot;

use crate::project::Project;

fn split(cases: &'static str) -> impl Iterator<Item = &'static str> {
    cases.trim_end_matches('\n').split("\n----\n")
}

/// All programs, each with its problems.
fn report(cases: &'static str) -> String {
    let mut report = String::new();
    for case in split(cases) {
        let problems = Project::new(case).problems();
        assert!(!problems.is_empty(), "should have a problem:\n{case}");
        writeln!(report, "{case}\n=> {}\n", problems.join("\n=> ")).unwrap();
    }
    report
}

#[test]
fn valid_programs() {
    for case in split(include_str!("../cases/valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
}

// [TYP-19], [TYP-21], [TYP-22], [TYP-36], [EFF-09]
#[test]
fn valid_traits() {
    for case in split(include_str!("../cases/traits_valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
}

// [TYP-17], [TYP-41], [EXP-25], [EXP-45]
#[test]
fn types_that_do_not_fit() {
    assert_snapshot!(report(include_str!("../cases/types.txt")));
}

// [EFF-09], [TYP-41]
#[test]
fn a_type_that_only_an_absent_effect_names_is_never() {
    let only_in_effects = "
fn guard[X: Display](f: fn() -> i32 does Fail[X]) -> String {
  match try f() { Ok(_) => \"ok\", Err(error) => error.display() }
}
fn a() -> String { guard(fn() 1) }
";
    assert_eq!(
        Project::new(only_in_effects).problems(),
        Vec::<String>::new()
    );
    let also_in_result = "
fn attempt[T, X](f: fn() -> T does Fail[X]) -> Result[T, X] { try f() }
fn a() -> Unit { let _ = attempt(fn() 1) }
";
    let problems = Project::new(also_in_result).problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems
            .iter()
            .all(|problem| problem.contains("`X` of `attempt`")),
        "{problems:?}"
    );
}

// [FFI-01], [FFI-02], [FFI-04], [FFI-12], [FFI-22], [FFI-23]
#[test]
fn foreign_code() {
    assert_snapshot!(report(include_str!("../cases/foreign.txt")));
}

// [TYP-17]
#[test]
fn numbers_whose_type_other_code_decided() {
    assert_snapshot!(report(include_str!("../cases/numbers_decided.txt")));
}

// [TYP-46], [EXP-28]
#[test]
fn conversions_that_do_not_exist() {
    assert_snapshot!(report(include_str!("../cases/conversions.txt")));
}

// [EXP-29]
#[test]
fn templates() {
    assert_snapshot!(report(include_str!("../cases/templates.txt")));
}

// [EXP-19]
#[test]
fn loops_with_for() {
    assert_snapshot!(report(include_str!("../cases/for.txt")));
}

// [TYP-34]
#[test]
fn associated_types() {
    assert_snapshot!(report(include_str!("../cases/associated.txt")));
}

// [TYP-34], [TYP-25], [TYP-32], [TYP-41]
#[test]
fn fields_of_associated_types() {
    assert_snapshot!(report(include_str!(
        "../cases/fields_of_associated_types.txt"
    )));
}

// [TYP-36]
#[test]
fn types_that_required_traits_fix() {
    assert_snapshot!(report(include_str!("../cases/required_fixed.txt")));
}

// [EXP-42], [EXP-49]
#[test]
fn arrays() {
    assert_snapshot!(report(include_str!("../cases/arrays.txt")));
}

// [EXP-08]
#[test]
fn calls() {
    assert_snapshot!(report(include_str!("../cases/calls.txt")));
}

// [TYP-06], [TYP-11], [TYP-40], [MOD-14]
#[test]
fn data() {
    assert_snapshot!(report(include_str!("../cases/data.txt")));
}

// [TYP-10], [TYP-13], [TYP-40]
#[test]
fn variants_of_aliases() {
    assert_snapshot!(report(include_str!("../cases/aliases.txt")));
}

// [TYP-40]
#[test]
fn variants_that_wait_for_their_type() {
    assert_snapshot!(report(include_str!("../cases/variants_later.txt")));
}

// [TYP-40]
#[test]
fn variants_that_effects_place() {
    assert_snapshot!(report(include_str!("../cases/variants_from_effects.txt")));
}

// [ARC-22], [TYP-15]
#[test]
fn differences_inside_types() {
    assert_snapshot!(report(include_str!("../cases/differences.txt")));
}

// [TYP-13]
#[test]
fn messages_name_aliases_as_they_are_written() {
    assert_snapshot!(report(include_str!("../cases/alias_names.txt")));
}

// [TYP-40]
#[test]
fn variants_that_only_later_statements_place() {
    assert_snapshot!(report(include_str!("../cases/variants_in_lets.txt")));
}

// [EXP-04], [EXP-15], [EXP-16]
#[test]
fn matches() {
    assert_snapshot!(report(include_str!("../cases/matches.txt")));
}

// [TYP-13], [TYP-14]
#[test]
fn declarations() {
    assert_snapshot!(report(include_str!("../cases/declarations.txt")));
}

// [EFF-06], [EFF-09], [EFF-18], [EFF-19], [EFF-30], [EFF-38]
#[test]
fn effects() {
    assert_snapshot!(report(include_str!("../cases/effects.txt")));
}

// [EFF-38]
#[test]
fn row_parameters() {
    assert_snapshot!(report(include_str!("../cases/row_parameters.txt")));
}

// [EFF-37]
#[test]
fn a_name_for_several_effects_stands_for_them() {
    let code = "effect Log { fn write(text: String) -> Unit }\n\
         effect Tick { fn now() -> i32 }\n\
         effect App = Log, Tick\n\
         effect All = App, Fail[String]\n\
         fn both() -> i32 does App { Log.write(\"a\"); Tick.now() }\n\
         fn same() -> i32 does Log, Tick { both() }\n\
         fn back() -> i32 does App { same() }\n\
         fn more() -> i32 does App, Fail[String] { Fail.raise(\"no\") }\n\
         fn all() -> i32 does All { let _ = both(); more() }\n\
         fn twice() -> i32 does App, Log { both() }\n\
         fn run(code: fn() -> i32 does App) -> i32 does App { code() }\n\
         fn closure() -> i32 does App { run(fn() -> i32 does App { both() }) }\n\
         fn handled() -> i32 { handle both() { Log.write(_) => resume(()), Tick.now() => resume(1) } }\n\
         fn part() -> i32 does Tick { handle both() { Log.write(_) => resume(()) } }\n";
    assert_eq!(Project::new(code).problems(), Vec::<String>::new());
}

// [EFF-03], [EFF-07]
#[test]
fn one_effect_twice_in_a_row() {
    assert_snapshot!(report(include_str!("../cases/effects_twice.txt")));
}

// [EFF-07]
#[test]
fn a_row_that_fits_in_several_ways() {
    assert_snapshot!(report(include_str!("../cases/effects_several_ways.txt")));
}

// [EFF-03], [EFF-07]
#[test]
fn one_effect_twice_in_a_row_is_found_when_only_one_way_fits() {
    let code = "trait Pick { type Out; fn go(self) -> i32 }\n\
         impl[A] Pick for fn() -> Unit does (Fail[A], Fail[i32]) {\n\
           type Out = A\n\
           fn go(self) -> i32 { 1 }\n\
         }\n\
         fn both() -> Unit does (Fail[i32], Fail[String]) { () }\n\
         fn out[T: Pick](value: T) -> Option[T.Out] { None }\n\
         fn make[A]() -> Array[fn() -> Unit does (Fail[A], Fail[i32])] { [] }\n\
         fn a() -> i32 { both.go() }\n\
         fn b() -> Option[String] { out(both) }\n\
         fn c() -> Array[fn() -> Unit does (Fail[String], Fail[i32])] { make() }\n";
    assert_eq!(Project::new(code).problems(), Vec::<String>::new());
}

// [EFF-37]
#[test]
fn names_for_several_effects() {
    assert_snapshot!(report(include_str!("../cases/effect_names.txt")));
}

// [EFF-11], [EFF-12], [EFF-13], [EFF-14], [EFF-30], [EFF-39], [EFF-44]
#[test]
fn handlers() {
    assert_snapshot!(report(include_str!("../cases/handlers.txt")));
}

// [EFF-12], [EFF-14]
#[test]
fn resume_twice_through_a_nested_try_is_refused() {
    let code = "effect Store { fn load(id: i32) -> i32 }\n\
         fn work() -> i32 does Store { Store.load(1) }\n\
         fn twice() -> i32 {\n\
           handle work() {\n\
             Store.load(x) => match try {\n\
               let a = resume(x)\n\
               resume(a + 1)\n\
             } { Ok(v) => v; Err(_) => 0 }\n\
           }\n\
         }\n";
    let problems = Project::new(code).problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems
            .first()
            .is_some_and(|problem| problem.contains("error[EFF-14]")),
        "{problems:?}"
    );

    let code = "effect Store { fn load(id: i32) -> i32 }\n\
         effect Log { fn note(text: String) -> Unit }\n\
         fn work() -> i32 does Store { Store.load(1) }\n\
         fn twice() -> i32 {\n\
           handle work() {\n\
             Store.load(x) => handle {\n\
               Log.note(\"a\")\n\
               let a = resume(x)\n\
               resume(a + 1)\n\
             } { Log.note(_) => resume(()) }\n\
           }\n\
         }\n";
    let problems = Project::new(code).problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems
            .first()
            .is_some_and(|problem| problem.contains("error[EFF-14]")),
        "{problems:?}"
    );
}

// [EFF-02]
#[test]
fn operation_types() {
    assert_snapshot!(report(include_str!("../cases/operation_types.txt")));
}

// [MODE-04], [MODE-05], [MODE-06], [MODE-17], [MODE-20], [MODE-36], [MODE-41]
#[test]
fn values_that_may_not_be_kept() {
    assert_snapshot!(report(include_str!("../cases/modes.txt")));
}

// [EXP-32], [EXP-35], [EXP-36], [EFF-14], [EFF-45]
#[test]
fn cleanup() {
    assert_snapshot!(report(include_str!("../cases/cleanup.txt")));
}

// [EXP-05], [EXP-07], [EXP-20], [EXP-21], [EXP-22]
#[test]
fn loops() {
    assert_snapshot!(report(include_str!("../cases/loops.txt")));
}

// [TYP-21], [TYP-22], [TYP-36], [TYP-41]
#[test]
fn traits() {
    assert_snapshot!(report(include_str!("../cases/traits.txt")));
}

// [TYP-19], [TYP-20], [EFF-09]
#[test]
fn trait_functions() {
    assert_snapshot!(report(include_str!("../cases/trait_functions.txt")));
}

// [TYP-20], [TYP-35], [TYP-36]
#[test]
fn bounds() {
    assert_snapshot!(report(include_str!("../cases/bounds.txt")));
}

// [EXP-28]
// [TYP-20]
#[test]
fn bounds_of_types_and_effects() {
    assert_snapshot!(report(include_str!("../cases/type_bounds.txt")));
}

#[test]
fn text_with_values() {
    assert_snapshot!(report(include_str!("../cases/text.txt")));
}

// [TYP-23]
#[test]
fn the_hint_to_join_text_is_only_for_adding_text() {
    let has_hint = |code: &str| {
        Project::new(code)
            .problems()
            .iter()
            .any(|problem| problem.contains("hint: to join text"))
    };
    assert!(has_hint("fn f() -> String { \"a\" + \"b\" }"));
    assert!(!has_hint("fn f(x: f64) -> f64 { \"3\" * x }"));
    assert!(!has_hint("fn f() -> String { \"a\" - \"b\" }"));
}

// [TYP-24], [TYP-25], [TYP-35]
#[test]
fn deriving() {
    assert_snapshot!(report(include_str!("../cases/deriving.txt")));
}

// [EXP-39], [EXP-40], [TYP-13], [TYP-19], [TYP-20], [TYP-37]
#[test]
fn trait_calls() {
    assert_snapshot!(report(include_str!("../cases/trait_calls.txt")));
}

// [PRG-04], [TYP-32]
#[test]
fn circles_through_traits() {
    assert_snapshot!(report(include_str!("../cases/trait_circles.txt")));
}

// [PRG-10]
#[test]
fn library_effects() {
    assert_snapshot!(report(include_str!("../cases/library_effects.txt")));
}

// [PRG-02], [PRG-03]
#[test]
fn starting() {
    assert_snapshot!(report(include_str!("../cases/starting.txt")));
}

#[test]
fn not_supported_yet() {
    assert_snapshot!(report(include_str!("../cases/unsupported.txt")));
}

// [MODE-01], [MODE-02]
#[test]
fn only_a_local_value_is_limited_in_what_may_be_done_with_it() {
    let code = "fn back(text: local String) -> String { text }\n\
         fn ordinary(number: i32) -> i32 { number }\n\
         fn stored(change: fn(i32) -> i32) -> Option[fn(i32) -> i32] { Some(change) }\n\
         fn saved(change: kept fn(i32) -> i32) -> Option[fn(i32) -> i32] { Some(change) }\n";
    let problems = Project::new(code).problems();
    let lines = problems.iter().map(|problem| problem.split(' ').next());
    assert_eq!(lines.collect::<Vec<_>>(), [Some("main:1"), Some("main:3")]);
}

// [MODE-05]
#[test]
fn an_operator_that_could_give_a_local_value_back_is_refused() {
    let code = "type Money = { cents: i64 }\n\
         impl Add for Money { fn add(self, other: Self) -> Self { other } }\n\
         fn sum(a: local Money, b: Money) -> Money { a + b }\n\
         fn twice[T: Add](a: local T, b: T) -> T { b + a }\n\
         fn ends(from: local i32) -> Range[i32] { from..10 }\n\
         fn fine(n: local i32, m: local Money) -> Bool { n * 2 - 1 > -n && m.cents == 1 }\n";
    let problems = Project::new(code).problems();
    let lines = problems.iter().map(|problem| problem.split(' ').next());
    let expected = [Some("main:3"), Some("main:4")];
    assert_eq!(lines.collect::<Vec<_>>(), expected);
}

// [MODE-05]
#[test]
fn the_reading_functions_of_the_library_still_do_not_keep_a_local_value() {
    let code = "type Holder = { items: Array[i32] }\n\
         fn pushed(items: Array[String], item: local String) -> Array[String] { items.push(item) }\n\
         fn returned(items: local Array[i32]) -> Array[i32] { if items.is_empty() { [] } else { items } }\n\
         fn stored(items: local Array[i32]) -> Holder { Holder { items: items.reverse() } }\n\
         fn stored_whole(items: local Array[i32]) -> Holder { Holder { items: if items.len() > 0 { items } else { [] } } }\n\
         fn inserted(map: Map[i32, String], text: local String) -> Map[i32, String] { map.insert(1, text) }\n\
         fn read(items: local Array[i32], text: local String) -> usize { items.len() + text.byte_len() }\n";
    let problems = Project::new(code).problems();
    let lines = problems.iter().map(|problem| problem.split(' ').next());
    let expected = [
        Some("main:2"),
        Some("main:3"),
        Some("main:5"),
        Some("main:6"),
    ];
    assert_eq!(lines.collect::<Vec<_>>(), expected, "{problems:#?}");
}

// [EXP-50]
#[test]
fn blocks_after_calls() {
    assert_snapshot!(report(include_str!("../cases/blocks_after_calls.txt")));
}
