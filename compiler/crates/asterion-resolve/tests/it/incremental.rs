//! What stays the same after an edit. Everything that does is not computed again (TST-17).

use proptest::prelude::{ProptestConfig, any, proptest};
use proptest::sample::{Index, select};

use crate::project::Project;

const BEFORE: &str = "
type Status = | Open | Paid(i32)
fn first(status: Status) -> i32 { match status { Paid(n) => n, Open => 0 } }
fn second() -> i32 { first(Open) + 1 }
";

#[test]
fn comments_change_nothing() {
    let after = "
// The states of an order.
type Status =
  | Open // not paid yet
  | Paid(i32)
fn first(status: Status) -> i32 {
  /* the amount */
  match status {
    Paid(n) => n
    Open => 0
  }
}


fn second() -> i32 { first(Open) + 1 }
";
    let (before, after) = (Project::new(BEFORE), Project::new(after));
    assert_eq!(before.scopes, after.scopes);
    for (old, new) in before.results.iter().zip(&after.results) {
        assert_eq!(old.id, new.id);
        assert_eq!(old.signature, new.signature);
        assert_eq!(old.body, new.body);
    }
}

#[test]
fn new_code_in_a_function_changes_only_that_function() {
    let new_code = BEFORE.replace("Open => 0", "Open => 0 + 0");
    let (before, after) = (Project::new(BEFORE), Project::new(&new_code));
    let trees = |project: &Project| -> Vec<_> {
        let files = project.files.iter();
        files.map(|file| file.tree.clone()).collect()
    };
    assert_eq!(trees(&before), trees(&after));
    assert_eq!(before.scopes, after.scopes);
    let mut changed = Vec::new();
    for (old, new) in before.results.iter().zip(&after.results) {
        assert_eq!(old.signature, new.signature);
        if old.body != new.body {
            changed.push(before.symbols.text(old.id.name));
        }
    }
    assert_eq!(changed, ["first"]);
}

#[test]
fn new_code_in_an_implementation_changes_only_that_function() {
    let before = "
trait Shape { fn area(self) -> i32; fn sides(self) -> i32 { 4 } }
type Square = { side: i32 }
impl[T: Shape] Shape for Option[T] {
  fn area(self) -> i32 { 1 }
  fn sides(self) -> i32 { 2 }
}
";
    for (old, new, function) in [
        ("{ 4 }", "{ 4 + 4 }", "Shape.sides"),
        ("{ 1 }", "{ 1 + 1 }", "impl Shape for Option[T].area"),
    ] {
        let after = before.replace(old, new);
        let (before, after) = (Project::new(before), Project::new(&after));
        assert_eq!(before.scopes, after.scopes);
        let mut changed = Vec::new();
        for (old, new) in before.results.iter().zip(&after.results) {
            assert_eq!(old.id, new.id);
            assert_eq!(old.signature, new.signature);
            if old.body != new.body {
                changed.push(before.symbols.text(old.id.name));
            }
        }
        assert_eq!(changed, [function]);
    }
}

fn programs() -> Vec<&'static str> {
    let valid = include_str!("../cases/valid.txt").split("\n----\n");
    let names = include_str!("../cases/names_invalid.txt").split("\n----\n");
    let code = include_str!("../cases/code_invalid.txt").split("\n----\n");
    let traits = include_str!("../cases/traits_invalid.txt").split("\n----\n");
    valid.chain(names).chain(code).chain(traits).collect()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..ProptestConfig::default() })]

    /// Code with any mistake gives errors about the code, never about the compiler.
    #[test]
    fn broken_programs_are_understood(
        program in select(programs()),
        start in any::<Index>(),
        length in 0_usize..12,
        replacement in select(vec!["", " ", "(", "}", ".", "Open", "x", "|", "=", "_", "self", "Self"]),
    ) {
        let positions: Vec<_> = program.char_indices().map(|(position, _)| position).collect();
        let start = start.index(positions.len());
        let end = (start + length).min(positions.len() - 1);
        let mut broken = program.to_owned();
        broken.replace_range(positions[start]..positions[end], replacement);
        if broken.contains("//! file: \n") || broken.matches("//! file: ").count() != program.matches("//! file: ").count() {
            return Ok(());
        }
        // `Project` panics on internal errors, and `problems` on nodes without a position.
        Project::new(&broken).problems();
    }
}
