//! How a message shows what is needed and what there is.

use asterion_diag::{
    Diagnostic, Diagnostics, Difference, Item, List, Location, Part, Report, Side,
};
use asterion_render::{Color, Sources};
use asterion_span::{SourceFiles, Span, TextRange, TextSize};
use asterion_spec::SpecRule;

const CODE: &str = "fn main() -> Unit {\n  ui.run_page(init, update, view)\n}\n";

fn same(text: &str) -> Part {
    Part::Same(text.to_owned())
}

fn changed(expected: &str, actual: &str) -> Part {
    Part::Changed {
        expected: expected.to_owned(),
        actual: actual.to_owned(),
    }
}

fn both(part: Part) -> Item {
    Item { only: None, part }
}

fn only(side: Side, text: &str) -> Item {
    Item {
        only: Some(side),
        part: same(text),
    }
}

fn list(open: &str, items: Vec<Item>, close: &str) -> Part {
    Part::List(List {
        open: open.to_owned(),
        items,
        close: close.to_owned(),
    })
}

/// `fn(parameters) -> result`
fn function(parameters: Vec<Item>, result: Part) -> Part {
    Part::Sequence(vec![list("fn(", parameters, ")"), same(" -> "), result])
}

/// The message about `update`, with `difference`.
fn shown(message: &str, difference: Difference, color: Color) -> String {
    let mut files = SourceFiles::default();
    let start = CODE.find("update").unwrap();
    let location = Location::Text(Span {
        file: files.add("src/main.ast", CODE),
        range: TextRange::at(u32::try_from(start).unwrap().into(), TextSize::of("update")),
    });
    let mut diagnostics = Diagnostics::default();
    let report = Report::new(SpecRule::TYP_15, location, message).difference(difference);
    diagnostics.error(report);
    let diagnostic: &Diagnostic = diagnostics.iter().next().unwrap();
    let sources = Sources {
        files: &files,
        find_node: &|_| None,
    };
    let mut out = String::new();
    asterion_render::to_terminal(&mut out, diagnostic, &sources, color).unwrap();
    out
}

/// `update` of `run_page` returns three values instead of two.
fn three_values() -> Difference {
    let result = list(
        "(",
        vec![
            both(same("Model")),
            both(same("Cmd[Msg]")),
            only(Side::Actual, "_"),
        ],
        ")",
    );
    let parameters = vec![both(same("Model")), both(same("Msg"))];
    Difference::new(function(parameters, result), None)
}

const THREE_VALUES: &str =
    "`update` of `run_page` returns a group of 3 values, but one of 2 is needed";

// [ARC-22]
#[test]
fn a_part_that_only_the_actual_type_has_is_marked_with_plus() {
    insta::assert_snapshot!(shown(THREE_VALUES, three_values(), Color::Plain));
}

// [ARC-22]
#[test]
fn the_colors_of_a_difference() {
    insta::assert_snapshot!(shown(THREE_VALUES, three_values(), Color::Ansi));
}

// [ARC-22]
#[test]
fn colors_of_a_difference_change_nothing_but_colors() {
    let colored = shown(THREE_VALUES, three_values(), Color::Ansi);
    let mut plain = String::new();
    let mut in_code = false;
    for character in colored.chars() {
        match (in_code, character) {
            (false, '\u{1b}') => in_code = true,
            (true, 'm') => in_code = false,
            (false, _) => plain.push(character),
            (true, _) => {}
        }
    }
    assert_eq!(plain, shown(THREE_VALUES, three_values(), Color::Plain));
}

// [ARC-22]
#[test]
fn a_part_that_only_the_expected_type_has_is_marked_under_its_gap() {
    let parameters = vec![both(same("Model")), only(Side::Expected, "Msg")];
    let difference = Difference::new(function(parameters, same("Model")), None);
    let message = "`update` of `run_page` takes 1 parameter, but should take 2";
    insta::assert_snapshot!(shown(message, difference, Color::Plain));
}

// [ARC-22]
#[test]
fn equal_parts_after_a_difference_stay_in_the_same_columns() {
    let parameters = vec![
        both(changed("i32", "Option[i32]")),
        both(same("String")),
        both(changed("Array[String]", "Bool")),
    ];
    let difference = Difference::new(function(parameters, same("Unit")), None);
    let message = "the first parameter of `update` of `run_page` should be `i32`, but is \
                   `Option[i32]`, and 1 more part differs";
    insta::assert_snapshot!(shown(message, difference, Color::Plain));
}

// [ARC-22]
#[test]
fn long_types_are_broken_over_lines_at_the_same_places() {
    let config = |inner: &str| {
        let argument = Part::Sequence(vec![
            same("Option[Array["),
            changed("String", inner),
            same("]]"),
        ]);
        both(Part::Sequence(vec![
            same("Config["),
            Part::Sequence(vec![same("Settings, "), argument]),
            same("]"),
        ]))
    };
    let parameters = vec![
        both(same("Request")),
        config("i32"),
        both(same("Array[Option[Response]]")),
        only(Side::Actual, "Map[String, Array[Option[Response]]]"),
    ];
    let result = same("Result[Response, String] does Http");
    let difference = Difference::new(function(parameters, result), None);
    let message = "an `Array` inside `handler` of `serve` should hold `String`, but holds `i32`, and 1 more \
                   part differs";
    insta::assert_snapshot!(shown(message, difference, Color::Plain));
}

// [ARC-22], [TYP-13]
#[test]
fn the_expected_type_is_named_as_the_code_writes_it() {
    let parameters = vec![both(same("i32"))];
    let difference = Difference::new(
        function(parameters, changed("String", "i32")),
        Some("Handler".to_owned()),
    );
    let message = "`h` of `take` should return `String`, but returns `i32`";
    insta::assert_snapshot!(shown(message, difference, Color::Plain));
}

// [ARC-22]
#[test]
fn json_keeps_both_types_as_data() {
    let mut files = SourceFiles::default();
    let location = Location::Text(Span {
        file: files.add("src/main.ast", CODE),
        range: TextRange::empty(0.into()),
    });
    let mut diagnostics = Diagnostics::default();
    let report = Report::new(SpecRule::TYP_15, location, THREE_VALUES).difference(three_values());
    diagnostics.error(report);
    let sources = Sources {
        files: &files,
        find_node: &|_| None,
    };
    let json = asterion_render::to_json(diagnostics.iter().next().unwrap(), &sources);
    let difference = &json["difference"];
    assert_eq!(
        difference["expected"],
        "fn(Model, Msg) -> (Model, Cmd[Msg])"
    );
    assert_eq!(
        difference["actual"],
        "fn(Model, Msg) -> (Model, Cmd[Msg], _)"
    );
    insta::assert_snapshot!(serde_json::to_string_pretty(&difference["parts"]).unwrap());
}

// [ARC-22]
#[test]
fn long_parts_that_are_the_same_are_shortened_so_that_one_line_is_enough() {
    let parameters = vec![
        both(same("Map[String, Array[Option[Order]]]")),
        both(changed("i32", "i64")),
        both(same("fn(Order, Customer) -> Result[Invoice, Problem]")),
    ];
    let result = same("Result[Map[String, Invoice], Problem]");
    let difference = Difference::new(function(parameters, result), None);
    let message = "the second parameter of `f` should be `i32`, but is `i64`";
    insta::assert_snapshot!(shown(message, difference, Color::Plain));
}

// [ARC-22]
#[test]
fn lines_far_from_a_difference_are_left_out() {
    let mut parameters: Vec<_> = (1..=9)
        .map(|number| both(same(&format!("FirstParameter{number}"))))
        .collect();
    parameters.push(both(changed("i32", "i64")));
    let difference = Difference::new(function(parameters, same("Unit")), None);
    let message = "the tenth parameter of `f` should be `i32`, but is `i64`";
    insta::assert_snapshot!(shown(message, difference, Color::Plain));
}

// [ARC-22], [EFF-09]
#[test]
fn what_one_side_may_leave_out_is_not_marked() {
    let missing = Item {
        only: Some(Side::Expected),
        part: Part::Fits {
            expected: "Log".to_owned(),
            actual: String::new(),
        },
    };
    let effects = list(" does (", vec![missing, only(Side::Actual, "Mail")], ")");
    let difference = Difference::new(Part::Sequence(vec![same("fn() -> Unit"), effects]), None);
    let message = "`f` can use the effect `Mail`, which is not allowed here";
    insta::assert_snapshot!(shown(message, difference, Color::Plain));
}
