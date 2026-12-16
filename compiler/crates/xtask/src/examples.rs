//! Checks that all Asterion code in `design/` and `docs/` follows the grammar (GRD-19).

use asterion_syntax::{Entry, Parse};

use crate::Result;
use crate::files::{Repository, TextFile};

/// Reports code blocks and example programs that do not parse.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    for folder in ["design", "docs"] {
        for file in repository.files(folder, "md")? {
            for (line, code) in code_blocks(&file.text) {
                problems.extend(check_block(&file.path, line, &code));
            }
        }
    }
    for TextFile { path, text } in repository.files("design/examples", "ast")? {
        problems.extend(describe(&path, 1, &asterion_syntax::parse(&text), &text));
    }
    Ok(problems)
}

/// Documentation shows files, statements, or signatures. If none of them fits, the errors for
/// statements say the most.
fn check_block(path: &str, line: usize, code: &str) -> Option<String> {
    let fits = |entry| asterion_syntax::parse_as(entry, code).errors().is_empty();
    if fits(Entry::File) || fits(Entry::Signatures) {
        return None;
    }
    describe(
        path,
        line,
        &asterion_syntax::parse_as(Entry::Fragment, code),
        code,
    )
}

/// The first error, with its line.
fn describe(path: &str, first_line: usize, parsed: &Parse, code: &str) -> Option<String> {
    let error = parsed.errors().first()?;
    let before = code
        .get(..usize::from(error.range.start()))
        .unwrap_or_default();
    let line = first_line + before.matches('\n').count();
    Some(format!("{path}:{line}: {} ({})", error.message, error.rule))
}

/// The blocks marked `ml` with the number of their first line.
fn code_blocks(markdown: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut lines = (1..).zip(markdown.lines());
    while let Some((number, line)) = lines.next() {
        if line.trim_start() != "```ml" {
            continue;
        }
        let code = lines.by_ref().map(|(_, line)| line);
        let code = code.take_while(|line| line.trim_start() != "```");
        blocks.push((number + 1, code.flat_map(|line| [line, "\n"]).collect()));
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::{check_block, code_blocks};

    #[test]
    fn only_asterion_code_is_found() {
        let markdown = "a\n```ml\nlet x = 1\n```\n```toml\nx = 1\n```\n  ```ml\n  f()\n  ```\n";
        let expected = [(3, "let x = 1\n".to_owned()), (9, "  f()\n".to_owned())];
        assert_eq!(code_blocks(markdown), expected);
    }

    #[test]
    fn errors_name_their_line() {
        let problem = check_block("a.md", 10, "let a = 1\nlet = 2\n").unwrap();
        assert!(problem.starts_with("a.md:11: "), "{problem}");
        assert_eq!(
            check_block("a.md", 1, "fn f() -> Unit\nfn g() -> Unit"),
            None
        );
    }
}
