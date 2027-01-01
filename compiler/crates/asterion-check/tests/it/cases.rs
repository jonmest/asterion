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

// [TYP-41], [EXP-27]
#[test]
fn closures_get_the_types_of_their_parameters_from_their_uses() {
    for case in split(include_str!("../cases/closure_parameters_valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
}

// [EFF-59]
#[test]
fn closures_that_share_a_variable_go_where_functions_can_have_effects() {
    for case in split(include_str!("../cases/shared_variables_valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
}

// [EFF-59]
#[test]
fn closures_that_share_a_variable_go_nowhere_else() {
    assert_snapshot!(report(include_str!("../cases/shared_variables.txt")));
}

// [TYP-41], [EXP-39], [EXP-42], [EFF-18]
#[test]
fn a_parameter_whose_type_is_not_known_is_where_it_has_to_be_written() {
    assert_snapshot!(report(include_str!("../cases/closure_parameters.txt")));
}

// [TYP-41]
#[test]
fn later_code_says_what_a_type_is() {
    let cases = include_str!("../cases/types_from_later_code_valid.txt");
    for case in cases.split("----\n") {
        assert_eq!(
            Project::new(case).problems(),
            Vec::<String>::new(),
            "{case}"
        );
    }
}

// [TYP-41]
#[test]
fn a_message_shows_the_type_to_write_and_where() {
    assert_snapshot!(report(include_str!("../cases/annotations.txt")));
}

// [EFF-09], [TYP-41]
#[test]
fn a_type_that_only_an_absent_effect_names_is_never() {
    let only_in_effects = "
fn guard[X: Display](f: fn() -> i32 does Fail[X]) -> String {
  match f() { Ok(_) => \"ok\", Err(error) => error.display() }
}
fn a() -> String { guard(fn() 1) }
";
    assert_eq!(
        Project::new(only_in_effects).problems(),
        Vec::<String>::new()
    );
    let also_in_result = "
fn tried[T, X](f: fn() -> T does Fail[X]) -> Result[T, X] { f() }
fn a() -> Unit { let _ = tried(fn() 1) }
";
    assert_eq!(
        Project::new(also_in_result).problems(),
        Vec::<String>::new()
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

// [TYP-64], [TYP-73], [TYP-104], [TYP-85]
#[test]
fn numbers_and_functions_for_any_type() {
    assert_snapshot!(report(include_str!("../cases/generic_numbers.txt")));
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

// [TYP-104], [EXP-08]
#[test]
fn what_one_function_of_a_trait_needs() {
    assert_snapshot!(report(include_str!("../cases/needs_of_self.txt")));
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

// [EXP-64]
#[test]
fn functions_that_take_another_type_first() {
    assert_snapshot!(report(include_str!("../cases/calls_on_values.txt")));
}

// [EFF-50], [EFF-51]
#[test]
fn calls_with_several_failures() {
    assert_snapshot!(report(include_str!("../cases/several_failures.txt")));
}

// [EXP-39]
#[test]
fn a_type_and_a_trait_with_the_same_function() {
    assert_snapshot!(report(include_str!("../cases/trait_beside_type.txt")));
}

// [EFF-60]
#[test]
fn a_closure_that_is_only_a_call_needs_its_question_mark() {
    assert_snapshot!(report(include_str!("../cases/failures_as_values.txt")));
}

// [EFF-60]
#[test]
fn a_failure_can_be_a_value_on_purpose() {
    for case in split(include_str!("../cases/failures_as_values_valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
}

// [EFF-52]
#[test]
fn results_in_results() {
    assert_snapshot!(report(include_str!("../cases/results_in_results.txt")));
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

// [ARC-22], [EXP-08], [TYP-06], [TYP-19], [EFF-06], [MOD-24]
#[test]
fn mistakes_that_newcomers_make() {
    assert_snapshot!(report(include_str!("../cases/newcomers.txt")));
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
         fn all() -> i32 does All { let _ = both(); more()? }\n\
         fn twice() -> i32 does App, Log { both() }\n\
         fn run(code: fn() -> i32 does App) -> i32 does App { code() }\n\
         fn closure() -> i32 does App { run(fn() -> i32 does App { both() }) }\n\
         fn handled() -> i32 { handle both() { Log.write(_) => (), Tick.now() => 1 } }\n\
         fn part() -> i32 does Tick { handle both() { Log.write(_) => () } }\n";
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

// [EFF-12], [EFF-13], [EFF-14], [EFF-61]
#[test]
fn answers_and_stops_in_clauses() {
    assert_snapshot!(report(include_str!("../cases/clauses.txt")));
}

// [EFF-18], [EFF-19], [EFF-54], [EXP-45], [EXP-51]
#[test]
fn failures() {
    assert_snapshot!(report(include_str!("../cases/failures.txt")));
}

// [EFF-12], [EFF-14]
#[test]
fn resume_twice_through_a_nested_handle_is_refused() {
    let code = "effect Store { fn load(id: i32) -> i32 }\n\
         fn work() -> i32 does Store { Store.load(1) }\n\
         fn twice() -> i32 {\n\
           handle work() {\n\
             Store.load(x) => handle {\n\
               let a = resume(x)\n\
               resume(a + 1)\n\
             } { Fail.raise(_) => stop 0 }\n\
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
             } { Log.note(_) => () }\n\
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

// [EFF-33]
#[test]
fn handlers_that_tasks_share() {
    assert_snapshot!(report(include_str!("../cases/tasks.txt")));
}

// [EFF-33]
#[test]
fn handlers_that_tasks_share_valid() {
    for case in split(include_str!("../cases/tasks_valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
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

// [EXP-40]
#[test]
fn a_function_after_a_type_or_an_effect_is_about_it() {
    assert_snapshot!(report(include_str!("../cases/functions_after_a_name.txt")));
}

// [EXP-40]
#[test]
fn a_function_after_a_variant_says_how_it_is_written() {
    assert_snapshot!(report(include_str!(
        "../cases/a_variant_before_a_function.txt"
    )));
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

// [PRG-02], [PRG-03], [PRG-78]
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

// [EXP-08]
#[test]
fn default_values() {
    assert_snapshot!(report(include_str!("../cases/defaults.txt")));
}

// [MODE-41]
#[test]
fn kept_aliases() {
    assert_snapshot!(report(include_str!("../cases/kept_aliases.txt")));
}

// [EXP-50]
#[test]
fn blocks_after_calls() {
    assert_snapshot!(report(include_str!("../cases/blocks_after_calls.txt")));
}

// [EXP-10], [EXP-11]
#[test]
fn calls_with_a_gap_and_pipelines() {
    for case in split(include_str!("../cases/gaps_valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
    assert_snapshot!(report(include_str!("../cases/gaps.txt")));
}

// [EXP-67]
#[test]
fn fields_by_their_names() {
    assert_snapshot!(report(include_str!("../cases/named_fields.txt")));
}

// [EXP-51]
#[test]
fn with_statements() {
    assert_snapshot!(report(include_str!("../cases/with_statements.txt")));
}

// [EXP-04], [EXP-53]
#[test]
fn let_with_else() {
    assert_snapshot!(report(include_str!("../cases/let_else.txt")));
}

// [EXP-53]
#[test]
fn valid_let_with_else() {
    for case in split(include_str!("../cases/let_else_valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
}

// [EXP-15], [ARC-02]
#[test]
fn an_arm_that_did_not_parse_takes_no_part_in_the_coverage() {
    let programs = [
        "fn a(x: Option[i32]) -> i32 { match x { Some(n m) => 1, Some(_) => 2, None => 3 } }",
        "import std/core/list (List)\n\nfn a(x: List[i32]) -> i32 { match x { [first, @] => first, [] => 0 } }",
        "import std/core/list (List)\n\nfn a(x: List[i32]) -> i32 { match x { [] => 0, [first, @] => first, [_, ..] => 1 } }",
    ];
    for program in programs {
        let problems = Project::new(program).problems();
        assert_eq!(problems.len(), 1, "{program}\n{problems:#?}");
        assert!(problems[0].contains("GRM-21"), "{program}\n{problems:#?}");
    }
}

// [TYP-16]
#[test]
fn a_missing_result_type_is_one_message_and_nothing_at_the_calls() {
    let program = "
fn max[T: Ord](a: T, b: T) { if a > b { a } else { b } }
fn twice(x: i32) { x + x }
fn a() -> i32 { max(twice(1), 2) + twice(3) }
fn b() -> String { twice(4) }
let size = twice(5)
";
    let problems = Project::new(program).problems();
    let types = problems.iter().filter(|problem| problem.contains("TYP-16"));
    assert_eq!(types.count(), 3, "{problems:#?}");
    assert_eq!(problems.len(), 3, "{problems:#?}");
}

// [TYP-20], [TYP-23], [EXP-28]
#[test]
fn several_missing_traits_of_one_type_parameter_are_one_message() {
    let program = "
fn many[T](a: T, b: T) -> String {
  let _c = a > b
  let _d = a == b
  \"${a}\"
}
";
    let problems = Project::new(program).problems();
    let [problem] = &problems[..] else {
        panic!("{problems:#?}");
    };
    assert!(
        problem.contains("`T` does not implement `Ord`"),
        "{problem}"
    );
    assert!(problem.contains("write `T: Ord + Display` where `T` is declared"));
    assert!(problem.contains("this needs `Eq` too"), "{problem}");
    assert!(problem.contains("this needs `Display` too"), "{problem}");
    // Another type parameter has its own message.
    let program = "fn two[T, U](a: T, b: U) -> Bool { a == a && b == b }";
    assert_eq!(Project::new(program).problems().len(), 2);
}

// [TYP-15], [EXP-28]
#[test]
fn a_value_where_text_is_wanted_says_how_to_make_text() {
    let advice = |program: &str| {
        let problems = Project::new(program).problems();
        assert_eq!(problems.len(), 1, "{program}\n{problems:#?}");
        problems[0].clone()
    };
    let display = "`i32` can be shown as text: write `value.display()` or `\"${value}\"`";
    let program = "fn f(n: i32) -> String { n }";
    assert!(advice(program).contains(display), "{}", advice(program));
    let program = "fn f(n: Option[i32]) -> String { n }";
    let debug = "`Option[i32]` can be shown as text for developers: write `value.debug()`";
    assert!(advice(program).contains(debug), "{}", advice(program));
    // A type with neither gets no advice about text.
    let program = "type P = { x: i32 }\nfn f(p: P) -> String { p }";
    assert!(
        !advice(program).contains("shown as text"),
        "{}",
        advice(program)
    );
}

// [TYP-50]
#[test]
fn a_value_with_only_debug_where_display_is_needed_says_how_to_show_it() {
    let debug = "`Array[i32]` can be shown as text for developers: write `value.debug()`";
    for program in [
        "fn f(items: Array[i32]) -> Unit does Console { print_line(items) }",
        "fn f(items: Array[i32]) -> String { \"${items}\" }",
    ] {
        let problems = Project::new(program).problems();
        assert_eq!(problems.len(), 1, "{program}\n{problems:#?}");
        assert!(problems[0].contains(debug), "{}", problems[0]);
    }
    // A type parameter is asked for a bound instead, and a type without `Debug` gets no advice.
    for program in [
        "fn f[T: Debug](item: T) -> Unit does Console { print_line(item) }",
        "type P = { x: i32 }\nfn f(p: P) -> Unit does Console { print_line(p) }",
    ] {
        let problems = Project::new(program).problems();
        assert_eq!(problems.len(), 1, "{program}\n{problems:#?}");
        assert!(!problems[0].contains("value.debug()"), "{}", problems[0]);
    }
}

// [TYP-17], [TYP-46]
#[test]
fn numbers_that_do_not_fit_name_the_conversion() {
    let note = |program: &str| Project::new(program).problems().join("\n");
    let program = "fn f(items: Array[i32]) -> i32 { items.len() }";
    let text = "to convert it, write `to_i32()`, which stops the program if the number is too \
                large or too small for `i32`, or `try_to_i32()`, which gives `None` then";
    assert!(note(program).contains(text), "{}", note(program));
    let program = "fn f(n: i32) -> i64 { n }";
    let text = "to convert it, write `to_i64()`)";
    assert!(note(program).contains(text), "{}", note(program));
    let program = "fn f(n: i32) -> f32 { n }";
    let text = "to convert it, write `to_f32()`)";
    assert!(note(program).contains(text), "{}", note(program));
}

// [GRM-19], [EXP-15]
#[test]
fn three_dots_in_a_pattern_are_one_message_and_the_rest_is_bound() {
    let program = "
import std/core/list (List)\n\nfn a(x: List[i32]) -> i32 { match x { [] => 0, [first, ...tail] => first + tail.len().try_to_i32().unwrap_or(0) } }
fn b(x: List[i32]) -> List[i32] { [0, ...x] }
fn c(x: List[i32]) -> i32 { match x { [one] => one, [a, b, ...tail] => a, [a, b] => a } }
";
    let problems = Project::new(program).problems();
    let mut rules: Vec<_> = problems
        .iter()
        .filter_map(|problem| problem.split_whitespace().nth(1))
        .collect();
    rules.sort_unstable();
    let expected = [
        "error[EXP-15]",
        "error[GRM-19]",
        "error[GRM-19]",
        "error[GRM-19]",
    ];
    assert_eq!(rules[..4], expected, "{problems:#?}");
    // The names after the dots exist, so nothing else is said about them.
    assert!(
        problems.iter().all(|problem| !problem.contains("no name")),
        "{problems:#?}"
    );
}

// [EXP-26], [EXP-22], [EFF-06]
#[test]
fn a_body_after_equals_is_checked_as_a_block() {
    let program = "
effect Log { fn write(entry: String) -> Unit }
fn a(x: i32) -> i32 = \"text\"
fn b(x: i32) -> String = match x { 0 => \"zero\", _ => x }
fn c(x: i32) -> i32 = if x > 0 { return 1 } else { x }
fn d() -> Unit = Log.write(\"a\")
fn e(items: Array[i32]) -> i32 = items.len()
";
    let expected = [
        "main:3 error[TYP-15] `\"text\"`: this should be `i32`, but is `String` [line 3: the type of \
         the result]",
        "main:4 error[TYP-15] `x`: this should be `String`, but is `i32` (`i32` can be shown as \
         text: write `value.display()` or `\"${value}\"`) [line 4: the type of the result]",
        "main:6 error[EFF-06] `Log.write(\"a\")`: `write` can use the effect `Log`, but the type of \
         `d` does not say so (write `does Log` after the type of the result)",
        "main:7 error[TYP-17] `items.len()`: this should be `i32`, but is `usize` (numbers are \
         never converted automatically) (to convert it, write `to_i32()`, which stops the program \
         if the number is too large or too small for `i32`, or `try_to_i32()`, which gives `None` \
         then) [line 7: the type of the result]",
    ];
    // The `return` in `c` is allowed, as in a block.
    assert_eq!(Project::new(program).problems(), expected);
}

// [TYP-64], [EXP-52]
#[test]
fn a_division_by_zero_or_a_position_outside_of_an_array_in_the_code_is_a_warning() {
    assert_snapshot!(report(include_str!("../cases/certain_panics.txt")));
}

// [TYP-107]
#[test]
fn a_calculation_in_the_code_that_does_not_fit_is_a_warning() {
    assert_snapshot!(report(include_str!("../cases/calculated.txt")));
}

// [TYP-107]
#[test]
fn a_calculation_that_fits_or_has_a_name_in_it_has_no_warning() {
    let program = "fn a() -> i64 { 1000 * 60 * 60 * 24 * 30 }\n\
                   fn b() -> Array[i64] { let days = 1000 * 60 * 60 * 24 * 30\n  [days] }\n\
                   fn c() -> i32 { let day = 1000 * 60 * 60 * 24\n  day * 30 }\n\
                   fn d() -> f32 { 1000 * 1000 * 1000 * 1000 }\n\
                   fn e() -> i32 { -2147483647 - 1 }\n\
                   fn f() -> usize { 7 - 7 }\n\
                   fn g() -> Bool { 3000000000i64 * 4 > 5 }\n";
    assert_eq!(Project::new(program).problems(), Vec::<String>::new());
}

// [TYP-64], [EXP-52]
#[test]
fn what_is_not_certain_to_panic_has_no_warning() {
    for case in split(include_str!("../cases/certain_panics_valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
}

// [EXP-39]
#[test]
fn a_missing_method_suggests_related_names() {
    let program = "fn f(text: String) -> usize { text.len() }";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].contains("`len` is called `byte_len` or `char_len` here"),
        "{}",
        problems[0]
    );
    let program = "fn f(items: Array[i32]) -> usize { items.size() }";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(problems[0].contains("`value.len()`"), "{}", problems[0]);
    let program = "fn f(text: String) -> u8 { text.byte_lne() }";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].contains("did you mean `byte_len`?"),
        "{}",
        problems[0]
    );
}

// [EXP-39] [EXP-40]
#[test]
fn a_missing_function_that_other_languages_have_says_what_to_write() {
    let cases = [
        ("Array.filled(5, 0)", "`Array.repeat(item, count)`"),
        ("[1, 2].unique()", "`value.distinct()`"),
        ("[1, 2].chunked(2)", "`value.chunks(size)`"),
        ("(0..5).rev()", "`value.reverse()`"),
        ("(0..5).take(2)", "`value.to_array().take(count)`"),
        ("2.5.with_places(2)", "`value.to_fixed(2)`"),
        ("i32.MAX", "`i32.largest()`"),
        ("i32.MIN", "`i32.smallest()`"),
        ("f64.PI", "`f64.pi()`"),
        ("\"a  b\".split_whitespace()", "`value.words()`"),
    ];
    for (call, note) in cases {
        let program = format!("fn f() -> Unit {{ let _ = {call} }}");
        let problems = Project::new(&program).problems();
        assert_eq!(problems.len(), 1, "{problems:#?}");
        assert!(problems[0].contains(note), "{call}: {}", problems[0]);
    }
}

// [TYP-23]
#[test]
fn comparing_records_or_variants_without_eq_says_where_to_derive_it() {
    let program = "\
type Selection = { lines: Bool, words: Bool, bytes: Bool }
type Mode = | Fast | Slow
fn same(a: Selection, b: Selection) -> Bool { a == b }
fn slow(a: Mode, b: Mode) -> Bool { a == b }
";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 2, "{problems:#?}");
    for (problem, type_name) in problems.iter().zip(["Selection", "Mode"]) {
        assert!(problem.contains("error[TYP-23]"), "{problem}");
        assert!(
            problem.contains(&format!("`{type_name}` does not implement `Eq`")),
            "{problem}"
        );
        assert!(
            problem.contains("[line 1: add `deriving (Eq)` to this type]")
                || problem.contains("[line 2: add `deriving (Eq)` to this type]"),
            "{problem}"
        );
    }
}

// [EXP-45]
#[test]
fn ignoring_the_result_of_push_says_to_assign_it() {
    let program = "\
fn f() -> Unit {
  let mut lines: Array[String] = []
  lines.push(\"one\")
  ()
}
";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(problems[0].contains("error[EXP-45]"), "{}", problems[0]);
    assert!(
        problems[0].contains(
            "this function does not change the array, but gives a new one; write `lines = \
             lines.push(...)`"
        ),
        "{}",
        problems[0]
    );
}

/// Checks that each statement has one problem, whose message has the answer.
fn is_answered(statements: &[(&str, &str)]) {
    for (code, answer) in statements {
        let program = format!("fn f() -> Unit {{\n  {code}\n  ()\n}}\n");
        let problems = Project::new(&program).problems();
        assert_eq!(problems.len(), 1, "{problems:#?}");
        assert!(problems[0].contains(answer), "{}", problems[0]);
    }
}

// [MOD-14], [EXP-49]
#[test]
fn a_list_of_its_parts_says_how_a_list_is_written() {
    let program = "import std/core/list (List)\n\nfn f() -> List[i32] { Cons(1, Nil) }\n";
    let problems = Project::new(program).problems();
    assert!(
        problems[0].contains("a list is written `[first, ..rest]`"),
        "{}",
        problems[0]
    );
}

// [EXP-27], [EXP-39], [EXP-45], [TYP-23]
#[test]
fn what_other_languages_do_with_collections_is_answered() {
    is_answered(&[
        (
            "let mut ages = Map.new()\n  ages.insert(\"ada\", 36)",
            "this function does not change the `Map`, but gives a new one; write `ages = \
             ages.insert(...)`",
        ),
        (
            "let mut text = \"a\"\n  text.trim()",
            "this function does not change the text, but gives a new one; write `text = \
             text.trim(...)`",
        ),
        (
            "let _ = [3, 1].sort_by(fn(a, b) b.compare(a))",
            "`sort_by` takes a function that gives the key of one element, as in `fn(item) item.name`; for \
             a comparison there is `sort_with`",
        ),
        (
            "let _ = Map.from_array([(1, 2)]).map(fn(key, _) key)",
            "it gets one value, which is a tuple: write `fn((key, _)) ...`",
        ),
        (
            "[1].pop()",
            "the last element is `items.last()`, and `items = items.skip_last(1)` takes it away",
        ),
        (
            "Map.from_array([(1, 2)]).for_each(fn(_) ())",
            "to do something with each entry, write `for (key, value) in map { ... }`",
        ),
        (
            "\"a\".reverse()",
            "the characters in the other order are `String.from_chars(text.chars().reverse())`",
        ),
        (
            "\"a\".char_at(0)",
            "`text.chars().get(position)` is one of them",
        ),
        ("\"a\".last()", "`text.chars().last()`"),
        (
            "[(1, \"a\")].to_map()",
            "a map of pairs is `Map.from_array(pairs)`",
        ),
        (
            "[1].remove_if(fn(x) x > 1)",
            "`items.filter(fn(item) !...)`",
        ),
    ]);
}

// [EXP-39], [TYP-23], [MOD-32]
#[test]
fn what_other_languages_do_with_letters_and_the_values_of_maps_is_answered() {
    is_answered(&[
        ("'a'.is_upper()", "`letter.to_lower() != letter`"),
        (
            "Map.from_array([(1, 2)]).map_keys(fn(key) key)",
            "`Map.from_array(map.map(fn((key, value)) ...))`",
        ),
        (
            "Map.from_array([(1, 2)]).contains_value(2)",
            "`map.any(fn((_, value)) value == wanted)`",
        ),
        (
            "Map.from_array([(1, 2)]).pop_first()",
            "`map.keys().first()`",
        ),
        (
            "[1].last_index_of(1)",
            "`items.reverse().find(fn(item) ...)`",
        ),
        ("[1].shuffle()", "`random.shuffle(items)`"),
        ("String.new()", "an empty text is `\"\"`"),
        ("let _ = 'a' + 'b'", "`character.code()`"),
        ("let _: Char = \"a\"", "write a character with `'`"),
    ]);
}

// [EXP-17], [EXP-18], [EXP-19], [EXP-45], [TYP-15], [TYP-20]
#[test]
fn a_change_that_is_lost_at_the_end_of_a_block_says_what_to_write() {
    for (code, answer) in [
        (
            "let mut found = [1]\n  for item in [2] { found.push(item) }",
            "gives a new one; write `found = found.push(...)`",
        ),
        (
            "let mut seen = Set.from_array([1])\n  if seen.is_empty() { seen.insert(2) }",
            "gives a new one; write `seen = seen.insert(...)`",
        ),
        (
            "let mut text = \"a\"\n  while text != \"\" { text.skip(1) }",
            "gives a new one; write `text = text.skip(...)`",
        ),
        (
            "let mut pair = Pair { all: [1] }\n  for item in [2] { pair.all.push(item) }",
            "gives a new one; write `pair.all = pair.all.push(...)`",
        ),
        (
            "let _ = if Map.from_array([(1, 2)]).get(1) { 1 } else { 2 }",
            "write `value.is_some()` to ask whether there is a value",
        ),
        (
            "let _ = if \"a\" { 1 } else { 2 }",
            "write `!value.is_empty()` to ask whether something is in it",
        ),
        (
            "for _ in [1].len() { () }",
            "to count, write a range, as in `for i in 0..count",
        ),
        ("let _: Option[i32] = 1", "write `Some(...)` around it"),
        (
            "for i, item in [1] { let _ = item + i }",
            "`for (position, item) in items.enumerate()`",
        ),
        ("let _ = 1 in [1]", "write `items.contains(value)`"),
    ] {
        let program =
            format!("type Pair = {{ all: Array[i32] }}\nfn f() -> Unit {{\n  {code}\n  ()\n}}\n");
        let problems = Project::new(&program).problems();
        assert_eq!(problems.len(), 1, "{problems:#?}");
        assert!(problems[0].contains(answer), "{}", problems[0]);
    }
}

// [EFF-18]
#[test]
fn a_question_mark_on_an_option_says_to_use_ok_or() {
    let program = "fn f(value: Option[i32]) -> i32 { value? }";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(problems[0].contains("error[EFF-18]"), "{}", problems[0]);
    assert!(
        problems[0].contains("write `.ok_or(error)?`"),
        "{}",
        problems[0]
    );
}

// [EXP-39], [ARC-22]
#[test]
fn a_missing_function_of_debug_says_where_to_derive_it() {
    let program = "\
type Order = { id: i32 }
fn shown(order: Order) -> String { order.debug() }
fn of_library(error: ParseError) -> String { error.hash() }
trait Named { fn name(self) -> String }
fn named(order: Order) -> String { order.name() }
";
    let problems = Project::new(program).problems();
    let with_fix: Vec<_> = problems
        .iter()
        .filter(|problem| problem.contains("to this type]"))
        .collect();
    assert_eq!(with_fix.len(), 1, "{problems:#?}");
    let expected = "[line 1: add `deriving (Debug)` to this type]";
    assert!(with_fix[0].contains(expected), "{problems:#?}");
}

// [TYP-23], [EXP-28]
#[test]
fn missing_eq_ord_or_debug_says_where_to_derive_it() {
    let program = "\
type Plain = { x: i32 }
type Pair[T] = { one: T }
impl[T: Eq] Eq for Pair[T] { fn eq(self, other: Self) -> Bool { self.one == other.one } }
type Point = { x: i32 }
impl Eq for Point { fn eq(self, other: Self) -> Bool { true } }
fn differs(a: Plain, b: Plain) -> Bool { a != b }
fn inside(a: Pair[Plain], b: Pair[Plain]) -> Bool { a == b }
fn smaller(a: Point, b: Point) -> Bool { a < b }
fn shown(p: Point) -> String { \"${p}\" }
";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 4, "{problems:#?}");
    let has = |text: &str| problems.iter().any(|problem| problem.contains(text));
    assert!(
        has("`a != b`: `Plain` does not implement `Eq`"),
        "{problems:#?}"
    );
    assert!(
        has(
            "`a == b`: `Plain` does not implement `Eq` (so `Pair[Plain]` does not implement `Eq` either)"
        ),
        "{problems:#?}"
    );
    assert!(
        has("`a < b`: `Point` does not implement `Ord`"),
        "{problems:#?}"
    );
    assert!(
        has("`p`: `Point` does not implement `Display`"),
        "{problems:#?}"
    );
    assert!(
        has("[line 1: add `deriving (Eq)` to this type]"),
        "{problems:#?}"
    );
    assert!(
        has("[line 4: add `deriving (Ord)` to this type]"),
        "{problems:#?}"
    );
    assert!(
        has("[line 4: add `deriving (Debug)` to this type]"),
        "{problems:#?}"
    );
}

// [EXP-17]
#[test]
fn a_condition_with_another_type_says_to_write_a_comparison() {
    let program = "fn f(x: i32) -> Unit { if x { () } else { () } }";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].contains("write a comparison, as in `value == 1`"),
        "{}",
        problems[0]
    );
}

// [EFF-18]
#[test]
fn a_question_mark_where_nothing_can_fail_says_to_remove_it() {
    let program = "fn one() -> i32 { 1 }\nfn f() -> i32 does Fail[String] { one()? }";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].contains("`one` cannot fail, so it needs no `?` (leave out `?`)"),
        "{}",
        problems[0]
    );
}

// [EFF-49]
#[test]
fn an_attempt_whose_failure_nothing_names_says_what_is_not_known() {
    let program = "fn f() -> Unit { let _ = attempt { 1 }; () }";
    assert_eq!(Project::new(program).problems(), Vec::<String>::new());
}

// [EXP-02]
#[test]
fn a_block_without_its_value_says_to_write_one() {
    let program = "fn f() -> i32 { let x = 1; { let _ = x } }";
    let problems = Project::new(program).problems();
    assert!(
        problems.iter().any(|problem| problem
            .contains("write the value on the last line of the block, without `let` before it")),
        "{problems:#?}"
    );
}

// [EXP-07]
#[test]
fn assigning_to_a_function_says_to_write_a_mut_variable() {
    let program = "fn five() -> Unit { five = 2 }";
    let problems = Project::new(program).problems();
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].contains("write the name of a `mut` variable on the left of `=`"),
        "{}",
        problems[0]
    );
}

// [EXP-39], [EXP-40], [MOD-14], [MOD-33]
#[test]
fn functions_of_types_and_effects_behind_an_index() {
    let problems = Project::new(include_str!("../cases/indexes_valid.txt")).problems();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// [EXP-39], [EXP-40], [MOD-31], [MOD-32], [MOD-34]
#[test]
fn messages_name_the_index_and_not_the_parts_of_a_folder() {
    assert_snapshot!(report(include_str!("../cases/indexes.txt")));
}

// [EXP-39], [EXP-40], [MOD-32], [TYP-21], [TYP-24]
#[test]
fn a_function_that_is_not_there_says_what_to_write() {
    let report = report(include_str!("../cases/missing_functions.txt"));
    assert!(!report.contains(" dot"), "{report}");
    assert_snapshot!(report);
}

// [EXP-68]
#[test]
fn texts_in_patterns() {
    assert_snapshot!(report(include_str!("../cases/text_patterns.txt")));
}
