//! Compiles small programs that are written as text.

use asterion_compile::{
    Compilation, Library, Origin, Package, PackageTarget, PackageTargets, PackedError, Source,
};
use asterion_core::InPlace;
use asterion_diag::{Diagnostic, Location};

thread_local! {
    /// The standard library, prepared once for all programs that a test compiles.
    static LIBRARY: Library = Library::new();
}

/// The whole standard library in Core. A program only has what it uses of it.
pub(crate) fn library() -> InPlace {
    LIBRARY.with(Library::core).unwrap()
}

/// Compiles a program with the standard library of this test.
pub(crate) fn compile_packages(packages: Vec<Package>) -> Compilation {
    LIBRARY.with(|library| asterion_compile::compile_packages(library, packages))
}

/// The traits after `deriving` that are imported, by their modules.
const DERIVED: [(&str, &[&str]); 4] = [
    ("std/database", &["FromColumn", "FromRow", "ToRow", "ToSql"]),
    ("std/encoding", &["Codec", "Decode", "Encode"]),
    ("std/system/args", &["Arguments"]),
    ("std/testing", &["Arbitrary"]),
];

/// The program with an import for each trait after `deriving`, on its first line, so that every line keeps its
/// number. For tests that are about something else than the import.
pub(crate) fn with_derived(text: &str) -> String {
    let has_word = |line: &str, name: &str| {
        let mut words = line.split(|letter: char| !letter.is_alphanumeric());
        words.any(|word| word == name)
    };
    let is_derived = |name: &str| {
        let mut clauses = text.split("deriving (").skip(1);
        clauses.any(|clause| has_word(clause.lines().next().unwrap_or_default(), name))
    };
    let is_imported = |name: &str| {
        let mut imports = text.lines().filter(|line| line.contains("import "));
        imports.any(|line| has_word(line, name))
    };
    let mut program = text.to_owned();
    for (module, names) in DERIVED {
        let names = names.iter().copied();
        let missing = names.filter(|name| is_derived(name) && !is_imported(name));
        let missing = missing.collect::<Vec<_>>().join(", ");
        let import = format!("import {module} (");
        if missing.is_empty() {
            continue;
        }
        program = if program.contains(&import) {
            program.replace(&import, &format!("{import}{missing}, "))
        } else {
            format!("{import}{missing}); {program}")
        };
    }
    program
}

/// Files start with a line such as `//! file: domain/order`. Text without one is `main`.
pub(crate) fn compile(text: &str) -> Compilation {
    let sources = sources(text);
    LIBRARY.with(|library| asterion_compile::compile(library, sources))
}

/// Compiles a program with such files whose modules are for these targets.
pub(crate) fn compile_for(targets: &[PackageTarget], text: &str) -> Compilation {
    let package = Package {
        sources: sources(text),
        targets: PackageTargets {
            targets: targets.to_vec(),
            browser_modules: Vec::new(),
        },
        ..Package::default()
    };
    LIBRARY.with(|library| asterion_compile::compile_packages(library, vec![package]))
}

/// Compiles a program as for a debugger, in which every variable keeps its value.
pub(crate) fn compile_debugger(text: &str) -> Compilation {
    let package = Package {
        sources: sources(text),
        ..Package::default()
    };
    let no_files = |_: usize, _: &str| Err(PackedError::NoFiles);
    LIBRARY
        .with(|library| asterion_compile::compile_for_debugger(library, vec![package], &no_files))
}

/// Finds only the problems of a program with such files, as if nobody ran it.
pub(crate) fn check(text: &str) -> Compilation {
    check_for(&[], text)
}

/// The same for these targets.
pub(crate) fn check_for(targets: &[PackageTarget], text: &str) -> Compilation {
    let package = Package {
        sources: sources(text),
        targets: PackageTargets {
            targets: targets.to_vec(),
            browser_modules: Vec::new(),
        },
        ..Package::default()
    };
    let no_files = |_: usize, _: &str| Err(PackedError::NoFiles);
    LIBRARY.with(|library| asterion_compile::check_with(library, vec![package], &no_files))
}

fn sources(text: &str) -> Vec<Source> {
    let text = if text.starts_with("//! file: ") {
        text.to_owned()
    } else {
        format!("//! file: main\n{text}")
    };
    let files = text.split("//! file: ").skip(1);
    let sources = files.map(|file| {
        let (module, text) = file.split_once('\n').unwrap();
        Source {
            path: format!("{module}.ast"),
            module: module.to_owned(),
            text: text.to_owned(),
            origin: Origin::Source,
        }
    });
    sources.collect()
}

/// The diagnostics as `main.ast:3 error[TYP-09] tuples are not supported yet`. The small programs of
/// the tests seldom call their functions, so the warnings about that are left out.
pub(crate) fn problems(compilation: &Compilation) -> Vec<String> {
    let problems = all_problems(compilation);
    let is_about_code = |problem: &String| !problem.contains(UNUSED_FUNCTION);
    problems.into_iter().filter(is_about_code).collect()
}

/// The start of the warning about a function that nothing uses (ARC-21).
const UNUSED_FUNCTION: &str = "warning[ARC-21] the function `";

/// All diagnostics.
pub(crate) fn all_problems(compilation: &Compilation) -> Vec<String> {
    let problem = |diagnostic: &Diagnostic| {
        let report = diagnostic.report();
        let span = match report.location() {
            Location::Text(span) => span,
            Location::Node(anchor) => compilation.find(anchor).unwrap(),
        };
        let file = &compilation.files[span.file];
        let line = file.line_column(span.range.start()).line;
        let rule = report.rule().map(|rule| rule.to_string());
        format!(
            "{}:{line} {}[{}] {}",
            file.path(),
            diagnostic.severity(),
            rule.unwrap_or_default(),
            report.message()
        )
    };
    compilation.diagnostics.iter().map(problem).collect()
}
