//! Looks for words in messages that leave the reader to find out what is meant (STD-27).

mod texts;

use asterion_syntax::SyntaxKind;

use crate::Result;
use crate::files::{Repository, TextFile};
use crate::messages::texts::{Quotes, Text};

/// Where the texts are that a user can see, with the ending of the files.
const PLACES: [(&str, &str); 5] = [
    ("compiler/crates", "rs"),
    ("compiler/crates/asterion-js/src", "js"),
    ("compiler/runtime", "rs"),
    ("stdlib/src", "ast"),
    ("packages", "ast"),
];

/// Tools for ourselves, whose messages no user sees.
const LEFT_OUT: [&str; 3] = [
    "compiler/crates/xtask/",
    "compiler/crates/asterion-rename/",
    // The rules as they are in the specification.
    "compiler/crates/asterion-spec/src/generated.rs",
];

/// The words that never help, and what to say instead.
const WORDS: [(&str, &str); 6] = [
    ("fit", INSTEAD_OF_FIT),
    ("fits", INSTEAD_OF_FIT),
    ("does not hold", "say what failed, or what is wrong"),
    ("is needed here", "say what needs it"),
    ("needed here", "say what needs it"),
    ("stands here", "say what was written, and what to write"),
];

const INSTEAD_OF_FIT: &str =
    "say that it is too large, has another type, does not match, or is out of date";

/// Texts that may have such a word, each with its file and the reason. Nothing needs one now.
const ALLOWED: [(&str, &str); 0] = [];

/// Reports each text of a message that has one of the words.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    for (folder, ending) in PLACES {
        let mut files = repository.files(folder, ending)?;
        files.retain(|file| is_for_users(&file.path));
        problems.extend(files.iter().flat_map(|file| wrong(file, ending)));
    }
    Ok(problems)
}

fn is_for_users(path: &str) -> bool {
    let is_test = path.contains("/tests/") || path.ends_with("tests.rs");
    !is_test && !LEFT_OUT.iter().any(|tool| path.starts_with(tool))
}

fn wrong(file: &TextFile, ending: &str) -> Vec<String> {
    let texts = match ending {
        "ast" => of_asterion(&file.text),
        "js" => texts::of_code(&file.text, Quotes::JavaScript),
        _ => texts::of_code(&file.text, Quotes::Rust),
    };
    let mut found = Vec::new();
    for Text { line, text } in texts {
        let is_allowed =
            |(path, allowed): &(&str, &str)| *path == file.path && text.contains(allowed);
        // A text of one word is a name in the code, and no message.
        let mut words = WORDS.iter().filter(|_| text.contains(' '));
        let word = words.find(|(word, _)| has_word(&text, word));
        if let Some((word, instead)) = word
            && !ALLOWED.iter().any(is_allowed)
        {
            found.push(format!(
                "{}:{line}: a message says `{word}`: {instead} (STD-27)",
                file.path
            ));
        }
    }
    found
}

/// The texts in a module of Asterion.
fn of_asterion(code: &str) -> Vec<Text> {
    let tree = asterion_syntax::parse(code).syntax();
    let tokens = asterion_syntax::descendant_tokens(&tree);
    let texts = tokens.filter(|token| token.kind() == SyntaxKind::StringText);
    let texts = texts.map(|token| {
        let start = usize::from(token.text_range().start());
        let before = code.get(..start).unwrap_or_default();
        Text {
            line: before.matches('\n').count() + 1,
            text: token.text().to_owned(),
        }
    });
    texts.collect()
}

/// Whether `text` has `word` as whole words.
fn has_word(text: &str, word: &str) -> bool {
    let is_part = |letter: Option<char>| {
        letter.is_some_and(|letter| letter.is_alphanumeric() || letter == '_')
    };
    text.match_indices(word).any(|(start, _)| {
        let before = text.get(..start).and_then(|before| before.chars().last());
        let after = text.get(start + word.len()..);
        !is_part(before) && !is_part(after.and_then(|after| after.chars().next()))
    })
}

#[cfg(test)]
mod tests {
    use super::wrong;
    use crate::files::TextFile;

    fn lines_with_a_word(text: &str, ending: &str) -> Vec<String> {
        let file = TextFile {
            path: "a".to_owned(),
            text: text.to_owned(),
        };
        let found = wrong(&file, ending).into_iter();
        let lines = found.filter_map(|problem| Some(problem.split(':').nth(1)?.to_owned()));
        lines.collect()
    }

    #[test]
    fn a_word_that_never_helps_is_found_in_texts_and_nowhere_else() {
        let rust = "// it fits\nlet fits = '\"'; let name = \"fits\";\nf(\"this fits\");\ng(\"benefits, fits_i8\");\n\
                    h(\"it does \\\"not\\\" \\\n   fit\");\nr#\"no \"fit\" here\"#;\n\
                    #[lint(reason = \"it fits\")]\n#[cfg(test)]\n\"fits\";\n";
        assert_eq!(lines_with_a_word(rust, "rs"), ["3", "5", "7"]);
        let script = "const fits = a; // fits\npanic(`the \\`${x}\\` fits`);\npanic(\"no fit\");\n";
        assert_eq!(lines_with_a_word(script, "js"), ["2", "3"]);
        let module = "// fits\nfn f(fits: String) -> String { \"a ${fits.replace(\"b\", \"c\")} d\" }\n\
                      fn g() -> String { \"it fits\" }\n";
        assert_eq!(lines_with_a_word(module, "ast"), ["3"]);
    }
}
