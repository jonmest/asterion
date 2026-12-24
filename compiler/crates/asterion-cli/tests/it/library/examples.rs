//! The examples in the comments of the standard library, which are programs that others copy.

use std::fmt::Write;

use asterion_doc::examples;

use crate::commands;
use crate::files::folder;

// [CMD-05]
#[test]
fn the_examples_of_the_standard_library_pass_as_tests() {
    let package = |name| {
        let folder = folder::empty(name);
        let text = "[package]\nname = \"examples\"\n";
        folder::write(&folder.join("asterion.toml"), text);
        folder
    };
    let folder = package("library_examples");
    // Its test needs a server, which not everybody has. The tests of `services/postgres` run such ones.
    let with_server = package("library_examples_with_server");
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
            let needs_server = comment.contains("postgres.in_test(");
            let place = if needs_server { &with_server } else { &folder };
            folder::write(&place.join("src").join(name), &comment);
            count += 1;
        }
    }
    let runs = [
        ("test", &folder, ""),
        ("check", &with_server, "no problems in 1 file\n"),
    ];
    for (command, folder, errors) in runs {
        let outcome = commands::asterion(&[command], folder);
        let said = format!("{}{}", outcome.errors, outcome.output);
        assert_eq!(outcome.code, Some(0), "{said}");
        assert_eq!(outcome.errors, errors, "{said}");
    }
    assert!(count > 0);
}
