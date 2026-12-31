//! One standard library for many compilations.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::num::NonZeroUsize;
use std::thread;

use asterion_compile::{Compilation, Indexed, Library, LibraryChange, Origin, Source};
use asterion_diag::Location;
use asterion_span::Cores;
use asterion_spec::deriving;
use asterion_spec::library::{self, Known};

use crate::program;

/// Programs that use the standard library in different ways: with traits, implementations, a
/// name for several effects, and errors. The last one has a trait whose function has the name of
/// one in the standard library, which the standard library cannot name (EXP-39).
const PROGRAMS: [&str; 5] = [
    r#"

fn main() -> Unit does Console {
  print_line("${[1, 2].len()}")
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

effect App = Console

fn greet() -> Unit does App { print_line("hi") }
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
    renumbered(&format!("{program:?}\n{compilation:?}"))
}

/// The text with other numbers for names: each has the number of those that come before it. The programs
/// of one library share its table of names, so the number of a name in it depends on what came before.
fn renumbered(text: &str) -> String {
    const NAME: &str = "Symbol(#";
    let mut numbers = BTreeMap::new();
    let mut parts = text.split(NAME);
    let mut renumbered = parts.next().unwrap().to_owned();
    for part in parts {
        let (number, rest) = part.split_once(')').unwrap();
        let next = numbers.len();
        let number = numbers.entry(number).or_insert(next);
        write!(renumbered, "{NAME}{number}){rest}").unwrap();
    }
    renumbered
}

/// Compiles one of the programs with a library of its own, and with one that compiled the others before
/// in this order. Both give the same. They run at the same time, because each reads the whole library.
fn is_the_same_after(wanted: usize, others: impl Iterator<Item = usize> + Send) {
    let (alone, after) = thread::scope(|scope| {
        let alone = scope.spawn(|| everything(&compile(&Library::new(), PROGRAMS[wanted])));
        let library = Library::new();
        for index in others.filter(|index| *index != wanted) {
            compile(&library, PROGRAMS[index]);
        }
        let after = everything(&compile(&library, PROGRAMS[wanted]));
        (alone.join().unwrap(), after)
    });
    assert_eq!(after, alone);
}

// [ARC-25]
#[test]
fn programs_are_the_same_with_many_processors() {
    let many = Cores::new(NonZeroUsize::new(6).unwrap());
    for program in PROGRAMS {
        let one = everything(&compile(&Library::for_few(), program));
        assert_eq!(
            everything(&compile(&Library::for_few().on(many), program)),
            one
        );
    }
}

/// The tests for one of the programs: after the others in their order, in the other one, and after
/// itself. Each is a test of its own, so that none of them takes long.
macro_rules! the_same_after_others {
    ($($name:ident = $wanted:literal;)*) => {
        $(
            mod $name {
                use super::{Library, PROGRAMS, compile, everything, is_the_same_after};

                // [STD-14]
                #[test]
                fn is_the_same_after_the_others() {
                    is_the_same_after($wanted, 0..PROGRAMS.len());
                }

                // [STD-14]
                #[test]
                fn is_the_same_after_the_others_from_the_last_one() {
                    is_the_same_after($wanted, (0..PROGRAMS.len()).rev());
                }

                // [STD-14]
                #[test]
                fn is_the_same_after_itself() {
                    let library = Library::new();
                    let first = everything(&compile(&library, PROGRAMS[$wanted]));
                    let second = everything(&compile(&library, PROGRAMS[$wanted]));
                    assert_eq!(second, first);
                }
            }
        )*
    };
}

the_same_after_others! {
    program_one = 0;
    program_two = 1;
    program_three = 2;
    program_four = 3;
    program_five = 4;
}

// [EXP-39]
#[test]
fn a_trait_of_the_program_does_not_change_the_standard_library() {
    let library = Library::new();
    let first = compile(&library, PROGRAMS[0]);
    assert!(first.program.is_some());
    let build = compile(&library, PROGRAMS[4]);
    assert_eq!(program::problems(&build), [""; 0]);
    assert!(build.program.is_some());
}

/// Programs that reach modules in different ways: by an import, by `deriving` without one, and by the
/// methods of a type. The last one has a warning.
const REACHING: [&str; 4] = [
    r#"
import std/encoding (Value)

fn main() -> Unit does Console { print_line(Value.List([Text("a")]).debug()) }
"#,
    r"
import std/encoding (Decode, Encode)

type Point = { x: i32 } deriving (Encode, Decode)

fn main() -> Unit does Console { print_line(Point { x: 1 }.x.debug()) }
",
    r"
fn main() -> Unit does Console { print_line([3, 1].sort().debug()) }
",
    r"
import std/text/regex

fn main() -> Unit does Console { print_line(1.debug()) }
",
];

/// What a compilation says about a program. The places are those in the text, because two libraries
/// can give the same name different numbers.
fn said(compilation: &Compilation) -> String {
    let place = |location| match location {
        Location::Text(span) => span,
        Location::Node(anchor) => compilation.find(anchor).unwrap(),
    };
    let diagnostics = compilation.diagnostics.iter().map(|diagnostic| {
        let report = diagnostic.report();
        let labels = report.labels().iter();
        let labels = labels.map(|label| (place(label.location), &label.message));
        format!(
            "{:?} {:?} {} {:?} {:?} {:?}",
            diagnostic.severity(),
            place(report.location()),
            report.message(),
            labels.collect::<Vec<_>>(),
            report.notes(),
            report.hints(),
        )
    });
    let diagnostics: Vec<_> = diagnostics.collect();
    let (surface, effects) = (&compilation.surface, &compilation.effects);
    format!("{surface:?}\n{effects:?}\n{}", diagnostics.join("\n"))
}

/// The lines of the Core of a program and of the library that it was compiled with.
fn lines(compilation: &Compilation) -> BTreeSet<String> {
    let text = compilation.program.as_ref().map(ToString::to_string);
    let text = text.unwrap_or_default();
    text.lines().map(ToOwned::to_owned).collect()
}

/// How many modules of the standard library a compilation had.
fn modules(compilation: &Compilation) -> usize {
    let files = compilation.files.iter();
    let modules = files.filter(|(file, _)| compilation.library_module(*file).is_some());
    modules.count()
}

/// Compiles each program with the modules that it can reach, and with all of them. Both say the same,
/// and make the same code. Gives back how many got fewer modules, which are those without an error.
fn smaller(programs: &[&str]) -> usize {
    let whole = Library::new();
    let mut smaller = 0;
    for text in programs {
        let few = compile(&Library::for_few(), text);
        let all = compile(&whole, text);
        assert_eq!(said(&few), said(&all), "{text}");
        let has_fewer = few.program.is_some() && modules(&few) < modules(&all);
        smaller += usize::from(has_fewer);
        let (few, all) = (lines(&few), lines(&all));
        assert_eq!(few.difference(&all).next(), None, "{text}");
    }
    smaller
}

// [STD-14]
#[test]
fn a_program_that_gets_the_modules_it_can_reach_becomes_the_same() {
    assert_eq!(smaller(&PROGRAMS[..3]), 2);
}

// [STD-14]
#[test]
fn a_program_with_effects_and_traits_that_gets_few_modules_becomes_the_same() {
    assert_eq!(smaller(&PROGRAMS[3..]), 2);
}

// [STD-14]
#[test]
fn a_program_that_reaches_modules_without_an_import_becomes_the_same() {
    assert_eq!(smaller(&REACHING), 4);
}

// [STD-14]
#[test]
fn several_programs_share_what_any_of_them_can_reach() {
    let first = "import std/time (Duration)\nfn a() -> Duration { Duration.seconds(1) }\n";
    let second =
        "import std/system/random (Random)\nfn b() -> i32 does Random { Random.int(0..6) }\n";
    let whole = Library::new();
    let shared = Library::for_texts([first, second].into_iter());
    for text in [first, second] {
        let (few, all) = (compile(&shared, text), compile(&whole, text));
        assert_eq!(said(&few), said(&all), "{text}");
        assert_eq!(lines(&few), lines(&all), "{text}");
        assert!(modules(&few) < modules(&all), "{text}");
    }
}

/// Programs with a mistake whose message names a module that the program does not reach.
const NAMING: [(&str, &str); 5] = [
    (
        "fn text() -> String { Files.read_text(\"a\") }",
        "`Files` is in `std/system/files`",
    ),
    (
        "fn text() -> String { paths.name(\"a/b\") }",
        "write `import std/system/paths`",
    ),
    ("import std/filez (Files)\n", "std/system/files"),
    (
        "fn text() -> Json { 1.encode() }",
        "import std/encoding (Encode)",
    ),
    (
        "import std / system / paths\n\nfn text() -> String { paths.nme(\"a/b\") }",
        "`name`",
    ),
];

// [MOD-31]
#[test]
fn a_message_names_a_module_that_the_program_does_not_reach() {
    let whole = Library::new();
    for (text, wanted) in NAMING {
        let few = compile(&Library::for_few(), text);
        let all = compile(&whole, text);
        assert_eq!(said(&few), said(&all), "{text}");
        let said = said(&few);
        assert!(said.contains(wanted), "{text}\n{said}");
    }
}

// [TYP-39], [MOD-25]
#[test]
fn a_trait_after_deriving_is_found_in_a_program_that_reaches_few_modules() {
    let whole = Library::new();
    for name in ["Codec", "Encode", "Decode", "Arbitrary", "FromRow"] {
        let text = format!("pub type Named = {{ name: String }} deriving ({name})\n");
        let few = compile(&Library::for_few(), &text);
        assert_eq!(said(&few), said(&compile(&whole, &text)), "{name}");
    }
}

/// The parameters of a function, from the text after its `(`: each with its type.
fn parameters(text: &str) -> Vec<&str> {
    let (mut depth, mut from) = (0_usize, 0);
    let mut found = Vec::new();
    for (at, character) in text.char_indices() {
        match character {
            '(' | '[' | '{' => depth += 1,
            ')' if depth == 0 => {
                found.push(text.get(from..at).unwrap_or(""));
                break;
            }
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                found.push(text.get(from..at).unwrap_or(""));
                from = at + 1;
            }
            _ => {}
        }
    }
    let written = found.into_iter().map(str::trim);
    written.filter(|one| !one.is_empty()).collect()
}

// [EXP-51]
#[test]
fn a_function_that_the_library_runs_as_a_body_is_the_last_argument() {
    let is_body = |parameter: &str| {
        let kind = parameter.strip_prefix("body: ");
        kind.is_some_and(|kind| kind.starts_with("fn(") || kind.starts_with("kept fn("))
    };
    let mut bodies = 0;
    for (module, text) in asterion_compile::library() {
        // What a part has for its folder is `pub(pkg)`.
        let text = text.replace("\npub(pkg) fn ", "\npub fn ");
        for function in text.split("\npub fn ").skip(1) {
            let name = function.split(['(', '[']).next().unwrap_or("");
            let Some((_, rest)) = function.split_once('(') else {
                continue;
            };
            let parameters = parameters(rest);
            let Some(at) = parameters.iter().position(|one| is_body(one)) else {
                continue;
            };
            bodies += 1;
            assert_eq!(
                at + 1,
                parameters.len(),
                "`with` cannot call `{name}` of `{module}`"
            );
        }
    }
    assert!(bodies > 50, "{bodies}");
}

/// The files of the library, with `added` at the end of `module`.
fn sources(module: &str, added: &str) -> Vec<Source> {
    let all = asterion_compile::library();
    let sources = all.map(|(name, text)| Source {
        path: format!("/work/{name}.ast"),
        module: name.to_owned(),
        text: if name == module {
            format!("{text}{added}")
        } else {
            text.to_owned()
        },
        origin: Origin::Source,
    });
    sources.collect()
}

/// Compiles the library with a changed file, once with what the steps found out about the others
/// before, and once with the steps on all of it. Both have the same problems, and some.
fn is_the_same_alone(module: &str, added: &str) {
    let nothing = BTreeSet::new();
    let changed = sources(module, added);
    let alone = Library::new().analyze(changed.clone(), Indexed::These(&nothing));
    let alone = program::problems(&alone.unwrap());
    let whole = Library::of(changed.clone()).analyze(changed, Indexed::These(&nothing));
    assert_eq!(alone, program::problems(&whole.unwrap()));
    assert!(!alone.is_empty());
}

// [PKG-24], [TST-17]
#[test]
fn a_changed_module_of_the_library_gives_the_same_alone() {
    is_the_same_alone(
        "std/system/paths/paths",
        "\nfn _added(a: i32) -> i32 { a + true }\n",
    );
}

// [PKG-24], [TST-17]
#[test]
fn a_changed_prelude_gives_the_same_alone() {
    let added = "\nfn _added(a: Option[i32]) -> i32 { a.unwrap_or(\"\") }\n";
    is_the_same_alone("prelude", added);
}

// [PKG-24], [TST-17]
#[test]
fn a_module_of_the_library_that_cannot_be_parsed_gives_the_same_alone() {
    is_the_same_alone("std/encoding/csv", "\nfn broken(\n");
}

// [PKG-24], [PAT-02]
#[test]
fn only_a_changed_declaration_matters_to_other_files_of_the_library() {
    let library = Library::for_few();
    let compare = |module: &str, added: &str| library.compare(&sources(module, added));
    assert_eq!(
        compare("std/system/paths/paths", ""),
        LibraryChange::Nothing
    );
    assert_eq!(
        compare("std/system/paths/paths", "\n// A comment.\n"),
        LibraryChange::Inside
    );
    assert_eq!(
        compare("std/system/paths/paths", "\nfn broken(\n"),
        LibraryChange::Inside
    );
    let function = "\nfn _added() -> i32 { 1 }\n";
    assert_eq!(
        compare("std/system/paths/paths", function),
        LibraryChange::Declarations
    );
    let mut fewer = sources("std/system/paths/paths", "");
    fewer.pop();
    assert_eq!(library.compare(&fewer), LibraryChange::Files);
    assert!(library.analyze(fewer, Indexed::All).is_none());
}

// [PKG-24]
#[test]
fn a_library_without_a_prelude_gives_nothing() {
    let library = Library::of(sources("std/system/paths/paths", "").split_off(1));
    let rest = sources("std/system/paths/paths", "").split_off(1);
    assert!(library.analyze(rest, Indexed::All).is_none());
}

// [WS-16]
#[test]
fn everything_that_the_compiler_knows_of_the_library_is_there() {
    let whole = Library::new();
    for module in library::all_modules() {
        assert!(whole.has_module(module), "there is no module `{module}`");
    }
    let mut known = library::all_names().to_vec();
    for written in deriving::WRITTEN {
        let module = written.module;
        known.extend(written.names.iter().map(|name| Known { module, name }));
    }
    for Known { module, name } in known {
        assert!(whole.has(module, name), "`{module}` has no `{name}`");
    }
}
