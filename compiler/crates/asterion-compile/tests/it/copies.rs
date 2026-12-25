//! Warnings about changes of arrays that copy the whole array in a loop or a clause.

use asterion_core::InPlace;
use asterion_diag::Location;
use insta::assert_snapshot;

use crate::program;

/// The warnings of a program that compiles, each with its notes and second places.
fn warnings(text: &str) -> String {
    let compilation = program::compile(text);
    assert!(compilation.program.is_some());
    // The warnings need what the loops call, also if nobody runs the program.
    let checked = program::all_problems(&program::check(text));
    assert_eq!(checked, program::all_problems(&compilation));
    let line_of = |location: Location| {
        let span = match location {
            Location::Text(span) => span,
            Location::Node(anchor) => compilation.find(anchor).unwrap(),
        };
        let file = &compilation.files[span.file];
        format!(
            "{}:{}",
            file.path(),
            file.line_column(span.range.start()).line
        )
    };
    let mut lines = Vec::new();
    let all = compilation.diagnostics.iter();
    for diagnostic in all {
        let report = diagnostic.report();
        let rule = report.rule().unwrap();
        let place = line_of(report.location());
        lines.push(format!(
            "{place} {}[{rule}] {}",
            diagnostic.severity(),
            report.message()
        ));
        for label in report.labels() {
            lines.push(format!("  {}: {}", line_of(label.location), label.message));
        }
        lines.extend(report.notes().iter().map(|note| format!("  note: {note}")));
    }
    lines.join("\n")
}

// [EXP-07]
#[test]
fn a_value_from_a_call_that_can_change_the_array() {
    assert_snapshot!(warnings(include_str!("../cases/copies/call_between.ast")));
}

// [EXP-07]
#[test]
fn a_function_of_the_program_that_changes_the_array() {
    assert_snapshot!(warnings(include_str!("../cases/copies/in_function.ast")));
}

// [EXP-07]
#[test]
fn a_function_that_calls_itself_with_the_changed_array() {
    assert_snapshot!(warnings(include_str!("../cases/copies/calls_itself.ast")));
}

// [EXP-07]
#[test]
fn nothing_is_said_of_a_function_that_calls_itself_and_copies_little_or_needs_the_old_array() {
    let quiet = include_str!("../cases/copies/calls_itself_quiet.ast");
    assert_eq!(warnings(quiet), "");
}

// [EXP-07]
#[test]
fn a_change_of_the_result_of_a_change() {
    assert_snapshot!(warnings(include_str!("../cases/copies/chained.ast")));
}

// [EXP-07]
#[test]
fn a_position_that_is_a_mut_variable() {
    assert_snapshot!(warnings(include_str!(
        "../cases/copies/position_changes.ast"
    )));
}

// [EXP-07]
#[test]
fn a_position_that_is_calculated() {
    assert_snapshot!(warnings(include_str!(
        "../cases/copies/position_computed.ast"
    )));
}

// [EXP-07]
#[test]
fn a_record_made_from_another_position() {
    assert_snapshot!(warnings(include_str!("../cases/copies/two_positions.ast")));
}

// [EXP-07]
#[test]
fn an_array_that_is_too_deep() {
    assert_snapshot!(warnings(include_str!("../cases/copies/too_deep.ast")));
}

// [EXP-07]
#[test]
fn an_array_in_a_variant() {
    assert_snapshot!(warnings(include_str!("../cases/copies/in_variant.ast")));
}

// [EXP-07]
#[test]
fn a_field_that_is_calculated_after_the_change() {
    assert_snapshot!(warnings(include_str!("../cases/copies/fails_after.ast")));
}

// [EXP-07]
#[test]
fn an_array_that_each_round_gives_away() {
    assert_snapshot!(warnings(include_str!("../cases/copies/given_away.ast")));
}

// [EXP-07]
#[test]
fn a_parameter_that_is_mut() {
    assert_snapshot!(warnings(include_str!("../cases/copies/untracked.ast")));
}

// [EXP-07]
#[test]
fn nothing_is_said_where_the_cost_is_small_or_the_change_is_in_place() {
    assert_eq!(warnings(include_str!("../cases/copies/quiet.ast")), "");
}

// [EXP-07]
#[test]
fn a_test_file_gets_no_warning() {
    let text = "//! file: main\npub fn f() -> i32 { 1 }\n\
                //! file: main_test\npub fn g(n: i32) -> Array[i32] {\n  let mut out: Array[i32] = []\n  \
                for i in 0..n { out = out.push(i).set(0, i) }\n  out\n}\n";
    assert_eq!(warnings(text), "");
}

// [EXP-07]
#[test]
fn the_same_code_in_a_function_gets_a_warning() {
    let text = "pub fn g(n: i32) -> Array[i32] {\n  let mut out: Array[i32] = []\n  \
                for i in 0..n { out = out.push(i).set(0, i) }\n  out\n}\n";
    assert!(warnings(text).starts_with("main.ast:3 warning[EXP-07]"));
}

// [EXP-07]
#[test]
fn the_library_copies_no_array_in_a_loop() {
    // One function that copies shows that the others would be found.
    let copying = "pub fn g(n: i32) -> Array[i32] {\n  let mut out: Array[i32] = []\n  \
                   for i in 0..n { out = out.push(i).set(0, i) }\n  out\n}\n";
    let own = program::compile(copying).program.unwrap();
    assert_eq!(copies(&own.arrays_changed_in_place()), ["g: out, Chained"]);
    // What the first run says: a second one does not see the changes that the first one made in place, nor who
    // gets those arrays.
    assert_eq!(copies(&program::library()), Vec::<String>::new());
}

/// The arrays that loops copy, with the functions around them and the reasons.
fn copies(looked_at: &InPlace) -> Vec<String> {
    let copies = looked_at.refusals.iter();
    let copies = copies.filter(|refusal| refusal.is_worth_saying());
    let copies = copies.map(|refusal| {
        let mut functions = looked_at.program.functions.iter();
        let function = functions.find(|function| function.id == refusal.function);
        let function = function.unwrap();
        let array = &function.body.variables[refusal.variable].name;
        format!("{}: {array}, {:?}", function.name, refusal.reason)
    });
    copies.collect()
}
