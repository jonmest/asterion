//! The Rust constants for the rules of the language, and the table of what only one target has.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::Result;
use crate::spec::Rule;

/// The rule with the table of what each target has.
const TARGETS_RULE: &str = "PKG-03";

/// A part of the standard library that only one target has.
pub(super) struct OnlyOn<'rules> {
    /// Such as `std/net/http`.
    pub(super) module: &'rules str,
    /// The effect of the module that this is about, or the whole module.
    pub(super) effect: Option<&'rules str>,
    /// `native` or `browser`.
    pub(super) target: &'rules str,
}

/// The rows of the table in `[PKG-03]` that name a module of the standard library, such as
/// ``| `Http` of `std/net/http` | `native` |``.
pub(super) fn only_on(rules: &[Rule]) -> Vec<OnlyOn<'_>> {
    let rule = rules.iter().find(|rule| rule.id == TARGETS_RULE);
    let lines = rule.into_iter().flat_map(|rule| rule.text.lines());
    let rows = lines.filter_map(|line| line.trim().strip_prefix("| ")?.split_once(" | "));
    let mut found = Vec::new();
    for (part, target) in rows {
        let target = target.trim_matches(['|', ' ', '`']);
        let words = part.split('`').skip(1).step_by(2);
        let (modules, effects): (Vec<_>, Vec<_>) = words.partition(|word| word.starts_with("std/"));
        for module in modules {
            let whole = effects.is_empty().then_some(None);
            let effects = effects.iter().copied().map(Some);
            found.extend(whole.into_iter().chain(effects).map(|effect| OnlyOn {
                module,
                effect,
                target,
            }));
        }
    }
    found
}

/// The parts of `docs/9-mistakes.md`, each with the ID of the rule in its title, such as
/// `## EXP-39: There Is No Such Function`. What is in comments is for the tests of the page.
pub(super) fn mistakes(page: &str) -> BTreeMap<&str, String> {
    let parts = page.split("\n## ").skip(1);
    let parts = parts.filter_map(|part| {
        let (id, _) = part.split_once(':')?;
        let mut text = String::new();
        let mut rest = part;
        while let Some((before, comment)) = rest.split_once("<!-- ") {
            text.push_str(before);
            let (_, after) = comment.split_once("-->")?;
            rest = after.trim_start_matches('\n');
        }
        text.push_str(rest);
        let (_, text) = text.split_once(": ")?;
        Some((id, text.trim_end().to_owned()))
    });
    parts.collect()
}

/// The Rust source with one constant per rule.
pub(super) fn spec_rules(rules: &[Rule], page: &str) -> Result<String> {
    let mistakes = mistakes(page);
    for id in mistakes.keys() {
        if !rules.iter().any(|rule| rule.id == *id) {
            return Err(format!("docs/9-mistakes.md: there is no rule {id}").into());
        }
    }
    let mut out = String::from(
        "// Generated from `design/spec/` by `cargo xtask codegen`. Do not edit.\n\n\
         use super::{OnlyOn, SpecRule};\n\nimpl SpecRule {\n",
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
    out.push_str("    pub const ALL: &[Self] = &RULES;\n}\n\n");
    // A `static`, because a constant of this size would be made on the stack wherever it is used.
    out.push_str("/// `SpecRule::ALL`.\n");
    writeln!(out, "static RULES: [SpecRule; {}] = [", rules.len())?;
    for Rule { id, .. } in rules {
        writeln!(out, "    SpecRule::{},", id.replace('-', "_"))?;
    }
    out.push_str("];\n\n");
    out.push_str("/// What only one target has, from the table of `[PKG-03]`.\n");
    out.push_str("pub(crate) const ONLY_ON: &[OnlyOn] = &[\n");
    for OnlyOn {
        module,
        effect,
        target,
    } in only_on(rules)
    {
        writeln!(
            out,
            "    OnlyOn {{ module: {module:?}, effect: {effect:?}, target: {target:?} }},"
        )?;
    }
    out.push_str("];\n\n");
    out.push_str("/// What `docs/9-mistakes.md` says about some rules, each with its ID.\n");
    out.push_str("pub(crate) const MISTAKES: &[(&str, &str)] = &[\n");
    for mistake in &mistakes {
        writeln!(out, "    {mistake:?},")?;
    }
    out.push_str("];\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{OnlyOn, Rule, mistakes, only_on, spec_rules};

    #[test]
    fn rule_text_is_escaped() {
        let rule = Rule {
            id: "LEX-01".to_owned(),
            text: "Say \"hi\"\n\\".to_owned(),
        };
        let code = spec_rules(&[rule], "").unwrap();
        assert!(code.contains(r#"LEX_01: Self = Self { id: "LEX-01", text: "Say \"hi\"\n\\" };"#));
    }

    // [ARC-22]
    #[test]
    fn a_mistake_belongs_to_the_rule_in_its_title() {
        let page = "# Mistakes\n\nText.\n\n## EXP-39: No\n<!-- with\nb\n-->\n<!-- wrong: EXP-39 -->\na\n\n## EFF-06: Yes\nc\n";
        let expected = [
            ("EFF-06", "Yes\nc".to_owned()),
            ("EXP-39", "No\na".to_owned()),
        ];
        assert_eq!(mistakes(page).into_iter().collect::<Vec<_>>(), expected);
        assert!(spec_rules(&[], page).is_err());
    }

    // [PKG-03]
    #[test]
    fn the_table_of_targets_is_read() {
        let rule = Rule {
            id: "PKG-03".to_owned(),
            text: "| Part | Works in |\n|---|---|\n| `std/system/files` | `native` |\n\
                   | `A` and `B` of `std/net/http` | `native` |\n\
                   | Functions in `extern` blocks | `browser` |\n"
                .to_owned(),
        };
        let rules = [rule];
        let rows = only_on(&rules).into_iter();
        let rows: Vec<_> = rows
            .map(
                |OnlyOn {
                     module,
                     effect,
                     target,
                 }| (module, effect, target),
            )
            .collect();
        assert_eq!(
            rows,
            [
                ("std/system/files", None, "native"),
                ("std/net/http", Some("A"), "native"),
                ("std/net/http", Some("B"), "native"),
            ]
        );
    }
}
