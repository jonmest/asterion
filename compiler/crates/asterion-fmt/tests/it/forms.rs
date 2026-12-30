//! Imports with names, and records that take over the fields of another one.

/// The formatted code, which stays as it is when it is formatted again.
fn tidy(code: &str) -> String {
    let formatted = asterion_fmt::format(code).unwrap();
    assert_eq!(asterion_fmt::format(&formatted).unwrap(), formatted);
    formatted
}

fn stays(code: &str) {
    assert_eq!(tidy(code), code);
}

// [ARC-24], [MOD-08]
#[test]
fn the_names_of_an_import_are_on_one_line_or_each_on_its_own() {
    assert_eq!(
        tidy("import  domain/order(Order,confirm , )as   o\n"),
        "import domain/order (Order, confirm) as o\n"
    );
    assert_eq!(
        tidy("import domain/order (\n  confirm,\n\n  Order\n)\n"),
        "import domain/order (Order, confirm)\n"
    );
    let long = "import ui/html (Html, button, class, disabled, div, h1, h2, li, on_click, paragraph, \
                text, ul, more) as page\n";
    let lines = "import ui/html (\n  Html,\n  button,\n  class,\n  disabled,\n  div,\n  h1,\n  h2,\n  \
                 li,\n  more,\n  on_click,\n  paragraph,\n  text,\n  ul,\n) as page\n";
    assert_eq!(tidy(long), lines);
    // Names with comments between them keep their order, and so do names that are passed on.
    stays("import ui/html (\n  // the page\n  text,\n  button, // a button\n)\n");
    stays("pub import ui/html (text, button)\n");
    // A single name stays with its brackets.
    stays(&format!("import ui/{} (Html)\n", "a".repeat(90)));
}

// [ARC-24], [EXP-23]
#[test]
fn a_changed_record_is_written_as_a_new_one() {
    assert_eq!(
        tidy("fn f(p: P, x: i32, y: i32) -> P { {  ..  p, x ,y:y+1,z  } }\n"),
        "fn f(p: P, x: i32, y: i32) -> P { { ..p, x, y: y + 1, z } }\n"
    );
    // Longer ones have a line for each field, and one for the record that they change.
    let long = format!(
        "fn f(p: P) -> P {{\n  {{ ..p, {}, x }}\n}}\n",
        "a".repeat(60)
    );
    let broken = format!(
        "fn f(p: P) -> P {{\n  {{\n    ..p,\n    {},\n    x,\n  }}\n}}\n",
        "a".repeat(60)
    );
    assert_eq!(tidy(&long), broken);
    // Several fields that are written on lines of their own stay there, and a single one does not.
    stays("fn f() {\n  {\n    ..order,\n    total: 5,\n    paid: true,\n  }\n}\n");
    assert_eq!(
        tidy("let a = {\n  ..order,\n  paid: true }\n"),
        "let a = { ..order, paid: true }\n"
    );
    stays("let a = {\n  ..order, // the last one\n  // Nobody paid it.\n  paid: false,\n}\n");
    stays(&format!(
        "let a = {{ ..order, note: {} }}\n",
        "a".repeat(70)
    ));
}
