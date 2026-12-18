//! The Rust constants for the rules of the language.

use std::fmt::Write;

use crate::Result;
use crate::spec::Rule;

/// The Rust source with one constant per rule.
pub(super) fn spec_rules(rules: &[Rule]) -> Result<String> {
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
