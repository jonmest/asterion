//! Checks that all Asterion code in `design/` and `docs/` follows the grammar, and that a block
//! that names a file is that file, or a part of it (GRD-19). A test of `asterion-cli` compiles the
//! other blocks in `docs/`. Modules of Asterion are documented with `///`.

use std::iter;

use asterion_syntax::{Entry, Parse};

use crate::Result;
use crate::files::{Repository, TextFile};

/// Reports code blocks and example programs that do not parse.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    let readme = TextFile {
        path: "README.md".to_owned(),
        text: repository.read("README.md")?,
    };
    let [design, docs] = ["design", "docs"].map(|folder| repository.files(folder, "md"));
    for TextFile { path, text } in iter::once(readme).chain(design?).chain(docs?) {
        for (line, code) in code_blocks(&text) {
            problems.extend(check_block(&path, line, &code));
        }
        for (line, source, code) in blocks_of_files(&text, "file") {
            problems.extend(check_same(repository, &path, line, &source, &code));
        }
        for (line, source, code) in blocks_of_files(&text, "from") {
            problems.extend(check_part(repository, &path, line, &source, &code));
        }
    }
    for folder in ["stdlib/src", "examples"] {
        let files = repository.files(folder, "ast")?.into_iter();
        let others = files.filter(|file| file.text.starts_with("//!"));
        problems.extend(others.map(|file| {
            let path = file.path;
            format!("{path}: write `///`, which documents the module, and not `//!` (LEX-05)")
        }));
    }
    for TextFile { path, text } in repository.files("design/examples", "ast")? {
        problems.extend(describe(&path, 1, &asterion_syntax::parse(&text), &text));
    }
    Ok(problems)
}

/// The text of a block that must be a whole file is shown as `<!-- file: path -->` on the line
/// above it. Reports a block that has become different from its file.
fn check_same(
    repository: &Repository,
    path: &str,
    line: usize,
    source: &str,
    code: &str,
) -> Option<String> {
    match repository.read(source) {
        Ok(text) if text == code => None,
        Ok(_) => Some(format!(
            "{path}:{line}: the block is not the same as {source}"
        )),
        Err(error) => Some(format!("{path}:{line}: {error}")),
    }
}

/// The text of a block that shows a part of a file has `<!-- from: path -->` on the line above it.
/// Reports a block with code that the file does not have.
fn check_part(
    repository: &Repository,
    path: &str,
    line: usize,
    source: &str,
    code: &str,
) -> Option<String> {
    match repository.read(source) {
        Ok(text) if has_parts(&text, code) => None,
        Ok(_) => Some(format!(
            "{path}:{line}: the block is not a part of {source}"
        )),
        Err(error) => Some(format!("{path}:{line}: {error}")),
    }
}

/// Whether a file has the lines of `code` in this order. An empty line stands for all that is left
/// out there, and the lines between two of them are together in the file, with one indentation more
/// or less.
fn has_parts(file: &str, code: &str) -> bool {
    let lines: Vec<&str> = file.lines().collect();
    let mut rest = lines.as_slice();
    for part in code.split("\n\n") {
        let part: Vec<&str> = part.lines().skip_while(|line| line.is_empty()).collect();
        let Some(first) = part.first() else { continue };
        let begins = rest.windows(part.len()).position(|window| {
            let indent = window.first().and_then(|line| line.strip_suffix(first));
            indent.is_some_and(|indent| {
                let mut pairs = window.iter().zip(&part);
                indent.trim().is_empty()
                    && pairs.all(|(line, shown)| line.strip_prefix(indent) == Some(shown))
            })
        });
        let Some(begins) = begins else { return false };
        rest = rest.get(begins + part.len()..).unwrap_or_default();
    }
    true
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

/// The blocks marked `ml` with the number of their first line. Those that show a mistake, after a line
/// such as `<!-- wrong: GRM-21 -->`, are left out.
fn code_blocks(markdown: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut lines = (1..).zip(markdown.lines());
    let mut before = "";
    while let Some((number, line)) = lines.next() {
        let is_wrong = before.starts_with("<!-- wrong: ");
        before = line;
        if line.trim_start() != "```ml" || is_wrong {
            continue;
        }
        let code = lines.by_ref().map(|(_, line)| line);
        let code = code.take_while(|line| line.trim_start() != "```");
        blocks.push((number + 1, code.flat_map(|line| [line, "\n"]).collect()));
    }
    blocks
}

/// The blocks marked `ml` that come right after a line such as `<!-- file: path -->`, where `file`
/// is `mark`, with the number of their first line, the path, and the code.
fn blocks_of_files(markdown: &str, mark: &str) -> Vec<(usize, String, String)> {
    let before = format!("<!-- {mark}: ");
    let lines: Vec<&str> = markdown.lines().collect();
    let mut found = Vec::new();
    for (number, pair) in lines.windows(2).enumerate() {
        let [marker, start] = pair else { continue };
        let named = marker.trim().strip_prefix(before.as_str());
        let Some(path) = named.and_then(|rest| rest.strip_suffix(" -->")) else {
            continue;
        };
        if start.trim_start() != "```ml" {
            continue;
        }
        let rest = lines.iter().skip(number + 2);
        let code = rest.take_while(|line| line.trim_start() != "```");
        let code = code.flat_map(|line| [*line, "\n"]).collect();
        found.push((number + 3, path.to_owned(), code));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{blocks_of_files, check_block, code_blocks, has_parts};

    // [GRD-19]
    #[test]
    fn a_block_after_a_file_marker_is_found_with_its_file() {
        let markdown = "a\n<!-- file: x/a.ast -->\n```ml\nlet x = 1\n```\n```ml\nlet y = 2\n```\n";
        let expected = [(4, "x/a.ast".to_owned(), "let x = 1\n".to_owned())];
        assert_eq!(blocks_of_files(markdown, "file"), expected);
    }

    // [GRD-19]
    #[test]
    fn a_part_of_a_file_is_in_it_line_by_line() {
        let file = "fn f() {\n  let a = 1\n  if a {\n    b\n  }\n  c\n}\n";
        for part in [
            "let a = 1\nif a {\n  b\n}\n",
            "  let a = 1\n\n  c\n}\n",
            "fn f() {\n\nc\n",
        ] {
            assert!(has_parts(file, part), "{part}");
        }
        for other in [
            "let a = 1\nb\n",
            "c\n\nlet a = 1\n",
            "let a = 2\n",
            "if a {\nb\n",
        ] {
            assert!(!has_parts(file, other), "{other}");
        }
    }

    #[test]
    fn only_asterion_code_is_found() {
        let markdown = "a\n```ml\nlet x = 1\n```\n```toml\nx = 1\n```\n  ```ml\n  f()\n  ```\n\
                        <!-- wrong: GRM-21 -->\n```ml\nlet\n```\n";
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
