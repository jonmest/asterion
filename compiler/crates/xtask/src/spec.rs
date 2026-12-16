//! Reading the rules from `design/spec/` (GRD-07).

use std::collections::BTreeSet;

use crate::Result;
use crate::files::Repository;

/// A rule as written in the specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rule {
    /// The ID without brackets, such as `MOD-05`.
    pub(crate) id: String,
    /// The Markdown text after the ID, with list indentation removed.
    pub(crate) text: String,
}

impl Rule {
    /// The beginning of the rule, for lists.
    pub(crate) fn summary(&self) -> String {
        let line = self
            .text
            .lines()
            .next()
            .unwrap_or_default()
            .replace("**", "");
        if line.chars().count() <= 90 {
            return line;
        }
        line.chars().take(89).chain(['…']).collect()
    }
}

/// All rules that are in force, in the order of the chapters.
pub(crate) fn rules(repository: &Repository) -> Result<Vec<Rule>> {
    let mut rules = Vec::new();
    for file in repository.files("design/spec", "md")? {
        rules.extend(parse(&file.text));
    }
    let mut seen = BTreeSet::new();
    for rule in &rules {
        if !seen.insert(&rule.id) {
            return Err(format!("{} is defined twice", rule.id).into());
        }
    }
    rules.retain(|rule| !rule.text.starts_with("*Withdrawn"));
    Ok(rules)
}

/// The rules in one chapter, withdrawn ones included. A rule is a list item that starts with its
/// ID, and reaches to the next line that is neither indented nor empty.
fn parse(chapter: &str) -> Vec<Rule> {
    let mut rules: Vec<Rule> = Vec::new();
    let mut inside = false;
    for line in chapter.lines() {
        if let Some((id, text)) = rule_start(line) {
            rules.push(Rule {
                id: id.to_owned(),
                text: text.to_owned(),
            });
            inside = true;
        } else if line.is_empty() || line.starts_with("  ") {
            if let Some(rule) = rules.last_mut().filter(|_| inside) {
                rule.text.push('\n');
                rule.text
                    .push_str(line.strip_prefix("  ").unwrap_or_default());
            }
        } else {
            inside = false;
        }
    }
    for rule in &mut rules {
        rule.text.truncate(rule.text.trim_end().len());
    }
    rules
}

/// Splits `- **[MOD-05]** Text` into the ID and the text.
fn rule_start(line: &str) -> Option<(&str, &str)> {
    let (id, text) = line.strip_prefix("- **[")?.split_once("]**")?;
    is_rule_id(id).then(|| (id, text.trim_start()))
}

/// Whether `text` looks like `MOD-05`.
pub(crate) fn is_rule_id(text: &str) -> bool {
    text.split_once('-').is_some_and(|(prefix, number)| {
        !prefix.is_empty()
            && prefix.bytes().all(|byte| byte.is_ascii_uppercase())
            && number.len() >= 2
            && number.bytes().all(|byte| byte.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::{is_rule_id, parse};

    #[test]
    fn a_rule_includes_its_indented_lines() {
        let rules = parse(
            "# Title\n- **[MOD-01]** First.\n  ```ml\n  let x = 1\n  ```\n\n  More.\n\n## Next\n  \
             not a rule\n- **[MOD-02]** *Withdrawn.*\n",
        );
        let found: Vec<_> = rules
            .iter()
            .map(|rule| (rule.id.as_str(), rule.text.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("MOD-01", "First.\n```ml\nlet x = 1\n```\n\nMore."),
                ("MOD-02", "*Withdrawn.*"),
            ]
        );
    }

    #[test]
    fn rule_ids_have_letters_and_digits() {
        assert!(is_rule_id("MOD-05"));
        for wrong in ["MOD", "MOD-5", "mod-05", "-05", "MOD-0x"] {
            assert!(!is_rule_id(wrong), "{wrong}");
        }
    }
}
