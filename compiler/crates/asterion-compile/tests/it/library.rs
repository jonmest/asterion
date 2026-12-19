//! One standard library for many compilations.

use asterion_compile::{Compilation, Library, Origin, Source};

use crate::program;

/// Programs that use the standard library in different ways: with traits, implementations, a
/// name for several effects, and errors. The last one has a trait whose function has the name of
/// one in the standard library, which makes a call there unclear (EXP-39).
const PROGRAMS: [&str; 5] = [
    r#"
import std/console with Console

fn main() -> Unit does Console {
  Console.print_line("${[1, 2].len()}")
}
"#,
    r#"
type Name = { text: String }
  deriving (Eq, Debug)

impl Display for Name {
  fn display(self) -> String { self.text }
}

fn show(names: Array[Name]) -> Array[String] { names.map(fn(name) "${name}") }

test "names are shown" { assert(show([Name { text: "a" }]) == ["a"]) }
"#,
    r#"
fn wrong() -> i32 { true }

impl Debug for Option[i32] {
  fn debug(self) -> String { "mine" }
}
"#,
    r#"
import std/console with Console

effect App = Console

fn greet() -> Unit does App { Console.print_line("hi") }
"#,
    r"
pub trait Cmp {
  fn compare(self, other: Self) -> i32
}

impl Cmp for i32 {
  fn compare(self, other: i32) -> i32 { self - other }
}
",
];

fn compile(library: &Library, text: &str) -> Compilation {
    let source = Source {
        path: "main.ast".to_owned(),
        module: "main".to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    };
    asterion_compile::compile(library, [source])
}

/// Everything that a compilation gives, as text.
fn everything(compilation: &Compilation) -> String {
    let program = compilation.program.as_ref().map(ToString::to_string);
    format!("{program:?}\n{compilation:?}")
}

// [STD-14]
#[test]
fn what_was_compiled_before_changes_nothing() {
    let alone: Vec<String> = PROGRAMS
        .iter()
        .map(|text| everything(&compile(&Library::new(), text)))
        .collect();
    let forward: Vec<usize> = (0..PROGRAMS.len()).collect();
    let backward: Vec<usize> = forward.iter().rev().copied().collect();
    let twice: Vec<usize> = forward.iter().chain(&forward).copied().collect();
    for order in [forward, backward, twice] {
        let library = Library::new();
        for index in order {
            let compilation = compile(&library, PROGRAMS[index]);
            assert_eq!(everything(&compilation), alone[index], "program {index}");
        }
    }
}

// [EXP-39]
#[test]
fn a_trait_of_the_program_is_seen_by_the_standard_library() {
    let library = Library::new();
    let first = compile(&library, PROGRAMS[0]);
    assert!(first.program.is_some());
    let unclear = compile(&library, PROGRAMS[4]);
    assert_eq!(
        program::problems(&unclear),
        [
            "std/decimal.ast:310 error[EXP-39] several traits have a function `compare` for this \
             type: `Ord`, `Cmp`"
        ]
    );
}
