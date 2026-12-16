//! Files that are generated from others (GRD-08).

use std::fmt::Write;

use crate::Result;
use crate::files::Repository;
use crate::spec::{self, Rule};
use crate::syntax::Schema;

/// The generated files with their content.
fn generate(repository: &Repository) -> Result<Vec<(&'static str, String)>> {
    let schema = Schema::read(repository)?;
    Ok(vec![
        (
            "compiler/crates/asterion-spec/src/generated.rs",
            spec_rules(&spec::rules(repository)?)?,
        ),
        (
            "compiler/crates/asterion-syntax/src/kind/generated.rs",
            schema.kinds()?,
        ),
        (
            "compiler/crates/asterion-syntax/src/ast/generated.rs",
            schema.ast()?,
        ),
    ])
}

/// Writes all generated files.
pub(crate) fn write(repository: &Repository) -> Result<()> {
    generate(repository)?
        .iter()
        .try_for_each(|(path, content)| repository.write(path, content))
}

/// Reports generated files that are out of date.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    for (path, expected) in generate(repository)? {
        if repository.read(path)? != expected {
            problems.push(format!("{path} is out of date: run `cargo xtask codegen`"));
        }
    }
    Ok(problems)
}

/// The Rust source with one constant per rule.
fn spec_rules(rules: &[Rule]) -> Result<String> {
    let mut out = String::from(
        "// Generated from `design/spec/` by `cargo xtask codegen`. Do not edit.\n\n\
         use super::SpecRule;\n\nimpl SpecRule {\n",
    );
    for Rule { id, text } in rules {
        let name = id.replace('-', "_");
        writeln!(out, "    /// `{id}`")?;
        writeln!(
            out,
            "    pub const {name}: Self = Self {{ id: {id:?}, text: {text:?} }};"
        )?;
    }
    writeln!(
        out,
        "\n    /// All rules, in the order of the specification."
    )?;
    writeln!(out, "    pub const ALL: &[Self] = &[")?;
    for Rule { id, .. } in rules {
        writeln!(out, "        Self::{},", id.replace('-', "_"))?;
    }
    out.push_str("    ];\n}\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{Rule, spec_rules};

    #[test]
    fn rule_text_is_escaped() {
        let rule = Rule {
            id: "LEX-01".to_owned(),
            text: "Say \"hi\"\n\\".to_owned(),
        };
        let code = spec_rules(&[rule]).unwrap();
        assert!(code.contains(r#"LEX_01: Self = Self { id: "LEX-01", text: "Say \"hi\"\n\\" };"#));
    }
}
