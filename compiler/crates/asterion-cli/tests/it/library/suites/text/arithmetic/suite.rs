//! The suite of both.

use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::text::arithmetic::{floats, whole};

fn suite() -> Suite {
    let mut cases = whole::cases();
    cases.extend(floats::cases());
    Suite {
        name: "arithmetic",
        in_pages: true,
        cases,
    }
}

#[test]
fn arithmetic_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn arithmetic_in_a_page() {
    report::check(&suite(), Target::Browser);
}
