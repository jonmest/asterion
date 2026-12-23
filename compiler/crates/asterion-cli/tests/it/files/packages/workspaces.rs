//! Workspaces of packages.

use std::fs;
use std::path::{Path, PathBuf};

use crate::files::packages::helpers::{self, manifest};
use crate::files::run::run;
use crate::program;

const MEMBER: &str = "import std/console with Console

fn main() -> Unit does Console { Console.print_line(\"here\") }

test \"of a member\" { assert(true) }
";

/// A workspace with the packages `shop` and `tools/check`, and `more` in its `asterion.toml`.
fn workspace(name: &str, list: &str) -> PathBuf {
    helpers::folder_with(
        name,
        &[
            (
                "asterion.toml",
                &format!("[workspace]\npackages = {list}\n"),
            ),
            ("shop/asterion.toml", &manifest("shop", &[])),
            ("shop/src/main.ast", MEMBER),
            ("tools/check/asterion.toml", &manifest("check", &[])),
            ("tools/check/src/main.ast", MEMBER),
        ],
    )
}

// [PKG-04]
#[test]
fn a_command_in_a_workspace_runs_for_each_of_its_packages() {
    let folder = workspace("workspace_commands", "[\"shop\", \"tools/check\"]");
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{errors}");
    assert_eq!(errors, "");
    let results = String::from_utf8(output.stdout).unwrap();
    let results = results.replace(&format!("{}/", folder.display()), "");
    let (first, second) = (results.find("shop:\n"), results.find("tools/check:\n"));
    assert!(first.is_some() && first < second, "{results}");
    assert_eq!(
        results.matches("1 of 1 tests passed").count(),
        2,
        "{results}"
    );
    let built = program::asterion(&["build", folder.to_str().unwrap()]);
    assert!(built.status.success());
    assert!(folder.join("shop/dist/shop").is_file());
    assert!(folder.join("tools/check/dist/check").is_file());
    // A single package of it is used as before.
    assert_eq!(run(&folder.join("shop")).output, "here\n");
    let whole = run(&folder);
    assert_eq!(whole.code, Some(1));
    let expected = "error[PKG-04]: this file describes a workspace, not a package: name one of its \
                    packages: `shop`, `tools/check`\n";
    assert!(whole.errors.starts_with(expected), "{}", whole.errors);
}

// [PKG-04]
#[test]
fn a_workspace_lists_folders_with_packages_and_nothing_else() {
    let problem = |name: &str, list: &str| {
        let folder = workspace(name, list);
        let output = program::asterion(&["test", folder.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1));
        let errors = String::from_utf8(output.stderr).unwrap();
        errors.replace(&format!("{}/", folder.display()), "")
    };
    for (name, list, expected) in [
        (
            "workspace_outside",
            "[\"../shop\"]",
            "the package `../shop` has to be a folder inside the workspace, without `..`",
        ),
        (
            "workspace_twice",
            "[\"shop\", \"shop\"]",
            "the package `shop` is in the list twice",
        ),
        (
            "workspace_no_package",
            "[\"tools\"]",
            "the folder `tools` has no `asterion.toml` of a package",
        ),
    ] {
        let expected = format!("error[PKG-04]: {expected}\n --> asterion.toml:2:13\n");
        let problem = problem(name, list);
        assert!(problem.starts_with(&expected), "{problem}");
    }
    let mistyped = problem("workspace_mistyped", "[]\npackage = [\"shop\"]");
    assert!(mistyped.contains("did you mean `packages`?"), "{mistyped}");
    assert!(problem("workspace_no_list", "\"shop\"").contains("`[workspace]` needs the folders"));
    let mixed = problem("workspace_mixed", "[\"shop\"]\n[package]\nname = \"all\"");
    assert!(mixed.contains("so `package` cannot be in it"), "{mixed}");
}

// [PKG-04]
#[test]
fn a_mistake_in_a_workspace_does_not_concern_a_package_that_it_does_not_list() {
    let folder = workspace("workspace_unrelated", "[\"missing\"]");
    assert_eq!(run(&folder.join("tools/check")).output, "here\n");
    assert!(!folder.join("asterion.lock").exists());
}

#[cfg(unix)]
// [PKG-04]
#[test]
fn a_package_of_a_workspace_is_not_a_link_out_of_it() {
    use std::os::unix::fs::symlink;

    let folder = workspace("workspace_link/inside", "[\"shop\", \"away\"]");
    let outside = folder.parent().unwrap().join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(outside.join("asterion.toml"), manifest("away", &[])).unwrap();
    fs::write(outside.join("src/main.ast"), MEMBER).unwrap();
    symlink(&outside, folder.join("away")).unwrap();
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors
            .contains("the package `away` has to be a folder inside the workspace, without `..`\n"),
        "{errors}"
    );
}

// [PKG-04]
#[test]
fn a_package_of_a_workspace_is_not_below_another_workspace() {
    let problem = |folder: &Path| {
        let output = program::asterion(&["test", folder.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1));
        let errors = String::from_utf8(output.stderr).unwrap();
        errors.replace(&format!("{}/", folder.display()), "")
    };
    let folder = workspace("workspace_nested", "[\"shop\", \"tools/check\"]");
    let inner = "[workspace]\npackages = [\"other\"]\n";
    fs::write(folder.join("tools/asterion.toml"), inner).unwrap();
    let nested = problem(&folder);
    let expected = "error[PKG-04]: the package `tools/check` is inside of another workspace, tools, \
                    and a package belongs to the nearest workspace above it: list it there, or move \
                    it\n --> asterion.toml:2:21\n";
    assert!(nested.starts_with(expected), "{nested}");
    // A folder that is not there has no package. It is not outside.
    let folder = workspace("workspace_missing", "[\"missing\"]");
    let missing = problem(&folder);
    let expected = "error[PKG-04]: the folder `missing` has no `asterion.toml` of a package\n";
    assert!(missing.starts_with(expected), "{missing}");
}

// [PKG-04]
#[test]
fn a_broken_workspace_does_not_concern_a_package_that_it_does_not_list() {
    let list = "[\"shop\"]\n[package]\nname = \"all\"";
    let folder = workspace("workspace_broken_above", list);
    assert_eq!(run(&folder.join("tools/check")).output, "here\n");
    // The package that it lists is told.
    let listed = run(&folder.join("shop"));
    assert!(
        listed.errors.contains("so `package` cannot be in it"),
        "{}",
        listed.errors
    );
}

// [PKG-04]
#[test]
fn a_build_of_a_workspace_names_each_package_above_what_it_wrote() {
    let folder = workspace("workspace_build_headings", "[\"shop\", \"tools/check\"]");
    let built = program::asterion(&["build", folder.to_str().unwrap()]);
    assert!(built.status.success());
    assert_eq!(String::from_utf8(built.stdout).unwrap(), "");
    let errors = String::from_utf8(built.stderr).unwrap();
    let errors = errors.replace(&format!("{}/", folder.display()), "");
    assert_eq!(
        errors,
        "shop:\nwrote shop/dist/shop\nthe program uses Console\n\
         tools/check:\nwrote tools/check/dist/check\nthe program uses Console\n"
    );
}

#[cfg(unix)]
// [PKG-04]
#[test]
fn a_link_to_a_package_of_another_workspace_is_not_a_package_of_this_one() {
    use std::os::unix::fs::symlink;

    let folder = workspace("workspace_link_nested", "[\"shop\", \"link\"]");
    let inner = "[workspace]\npackages = [\"check\"]\n";
    fs::write(folder.join("tools/asterion.toml"), inner).unwrap();
    symlink(folder.join("tools/check"), folder.join("link")).unwrap();
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("the package `link` is inside of another workspace, tools,"),
        "{errors}"
    );
    // A link that leads out is outside, whatever is there.
    let folder = workspace("workspace_link_away/inside", "[\"shop\", \"away\"]");
    symlink(folder.parent().unwrap(), folder.join("away")).unwrap();
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("`away` has to be a folder inside the workspace"),
        "{errors}"
    );
}
