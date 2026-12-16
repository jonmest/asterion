//! Matches the rules of the language with their tests (GRD-17).

use std::collections::BTreeSet;

use crate::Result;
use crate::files::Repository;
use crate::spec::{self, Rule};

const UNTESTABLE: &str = "design/spec/untestable.toml";

/// The rules that have no test and are not listed as untestable.
pub(crate) fn untested(repository: &Repository) -> Result<Vec<Rule>> {
    let mut rules = spec::rules(repository)?;
    let untestable: toml::Table = repository.read(UNTESTABLE)?.parse()?;
    if let Some(unknown) = untestable
        .keys()
        .find(|id| rules.iter().all(|rule| rule.id != **id))
    {
        return Err(format!("{UNTESTABLE}: {unknown} does not exist").into());
    }
    let tested = tested(repository)?;
    rules.retain(|rule| !tested.contains(&rule.id) && !untestable.contains_key(&rule.id));
    Ok(rules)
}

fn tested(repository: &Repository) -> Result<BTreeSet<String>> {
    let programs = repository.files("tests/conformance", "ast")?;
    let mut tested: BTreeSet<_> = programs
        .iter()
        .filter_map(|file| rule_of_program(&file.path))
        .collect();
    for file in repository.rust_files()? {
        tested.extend(rules_of_rust_tests(&file.text));
    }
    Ok(tested)
}

/// `modules/MOD_05_import_cycle.ast` tests `MOD-05`.
fn rule_of_program(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    let mut parts = name.split(['_', '.']);
    let id = format!("{}-{}", parts.next()?, parts.next()?);
    spec::is_rule_id(&id).then_some(id)
}

/// The rules named in a comment directly above `#[test]`, as in `// [ARC-22]`.
fn rules_of_rust_tests(text: &str) -> Vec<String> {
    let mut rules = Vec::new();
    let mut previous = "";
    for line in text.lines().map(str::trim) {
        if line == "#[test]"
            && let Some(comment) = previous.strip_prefix("// ")
        {
            let ids = comment.split(", ");
            let ids = ids.filter_map(|id| id.strip_prefix('[')?.strip_suffix(']'));
            rules.extend(ids.filter(|id| spec::is_rule_id(id)).map(str::to_owned));
        }
        previous = line;
    }
    rules
}

#[cfg(test)]
mod tests {
    use super::{rule_of_program, rules_of_rust_tests};

    #[test]
    fn programs_are_named_after_their_rule() {
        let rule = |path| rule_of_program(path);
        assert_eq!(
            rule("modules/MOD_05_import_cycle.ast").as_deref(),
            Some("MOD-05")
        );
        assert_eq!(rule("modules/MOD_05.ast").as_deref(), Some("MOD-05"));
        assert_eq!(rule("modules/import_cycle.ast"), None);
    }

    #[test]
    fn comments_count_only_above_a_test() {
        let text = "// [ARC-01]\nfn f() {}\n  // [ARC-04], [ARC-22]\n  #[test]\n";
        assert_eq!(rules_of_rust_tests(text), ["ARC-04", "ARC-22"]);
    }
}
