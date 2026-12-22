//! The examples in the comments of the standard library, which are programs that others copy.

use std::fmt::Write;

use asterion_doc::examples;

use crate::commands;
use crate::files::folder;

// [CMD-05]
#[test]
fn the_examples_of_the_standard_library_pass_as_tests() {
    let folder = folder::empty("library_examples");
    folder::write(
        &folder.join("asterion.toml"),
        "[package]\nname = \"examples\"\n",
    );
    let mut count = 0;
    for (module, text) in asterion_compile::library() {
        let lines: Vec<_> = text.lines().collect();
        for example in examples::find(text) {
            // Each is the comment of a module of its own, whose name says where it comes from.
            let code = lines.get(example.lines.clone()).unwrap();
            let mut comment = String::from("/// ```ml\n");
            for line in code {
                writeln!(comment, "{}", line.trim_start()).unwrap();
            }
            comment.push_str("/// ```\n\n");
            let name = format!(
                "{}_{}.ast",
                module.replace('/', "_"),
                example.lines.start + 1
            );
            folder::write(&folder.join("src").join(name), &comment);
            count += 1;
        }
    }
    let outcome = commands::asterion(&["test"], &folder);
    assert_eq!(
        outcome.code,
        Some(0),
        "{}{}",
        outcome.errors,
        outcome.output
    );
    assert_eq!(outcome.errors, "");
    assert!(count > 0);
}
