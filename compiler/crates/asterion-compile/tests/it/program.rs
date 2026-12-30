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
