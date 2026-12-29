//! Writes and checks the files that are generated from others (GRD-08).

use super::rules::spec_rules;
use super::{library, proto, shapes};
use crate::Result;
use crate::files::Repository;
use crate::spec;
use crate::syntax::Schema;

/// The generated files with their content.
fn generate(repository: &Repository) -> Result<Vec<(String, String)>> {
    let schema = Schema::read(repository)?;
    let rules = spec::rules(repository)?;
    let mut generated = proto::modules()?;
    let others = [
        (
            "compiler/crates/asterion-abi/src/generated.rs",
            shapes::file(repository)?,
        ),
        (
            "compiler/crates/asterion-spec/src/generated.rs",
            spec_rules(&rules, &repository.read("docs/9-mistakes.md")?)?,
        ),
        (
            "compiler/crates/asterion-syntax/src/kind/generated.rs",
            schema.kinds()?,
        ),
        (
            "compiler/crates/asterion-syntax/src/ast/generated.rs",
            schema.ast()?,
        ),
        (
            "compiler/crates/asterion-compile/src/library/generated.rs",
            library::files(repository)?,
        ),
        ("docs/4-library.md", library::page(repository)?),
        ("docs/6-pages.md", library::pages(repository)?),
    ];
    generated.extend(others.map(|(path, content)| (path.to_owned(), content)));
    Ok(generated)
}

/// Writes all generated files.
pub(crate) fn write(repository: &Repository) -> Result<()> {
    for (path, content) in generate(repository)? {
        repository.write(&path, &content)?;
    }
    Ok(())
}

/// Reports generated files that are out of date.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    for (path, expected) in generate(repository)? {
        if repository.read(&path)? != expected {
            problems.push(format!("{path} is out of date: run `cargo xtask codegen`"));
        }
    }
    Ok(problems)
}
