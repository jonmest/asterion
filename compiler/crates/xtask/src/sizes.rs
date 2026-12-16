//! Limits the length of source files (GRD-14, STD-21).

use crate::Result;
use crate::files::{self, Repository};

const MAX_LINES: usize = 500;

/// Reports files that are too long.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let files = repository.rust_files()?;
    Ok(files
        .iter()
        .filter(|file| !files::is_generated(&file.path) && !file.path.contains("/tests/"))
        .map(|file| (&file.path, lines_without_tests(&file.text)))
        .filter(|(_, lines)| *lines > MAX_LINES)
        .map(|(path, lines)| format!("{path}: {lines} lines, the limit is {MAX_LINES}"))
        .collect())
}

/// Counts the lines before the test module, which comes last by convention.
fn lines_without_tests(text: &str) -> usize {
    text.lines()
        .take_while(|line| *line != "#[cfg(test)]")
        .count()
}

#[cfg(test)]
mod tests {
    use super::lines_without_tests;

    #[test]
    fn tests_do_not_count() {
        assert_eq!(lines_without_tests("a\nb\n#[cfg(test)]\nmod tests {}\n"), 2);
        assert_eq!(
            lines_without_tests("    #[cfg(test)]\nb\n"),
            2,
            "not at the top level"
        );
    }
}
