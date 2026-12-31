//! Versions, and changes that need a higher one.

use std::fs;
use std::path::PathBuf;

use crate::files::packages::helpers::{self, manifest};
use crate::program;

// [PKG-14]
#[test]
fn a_change_to_a_package_is_compared_with_an_earlier_state() {
    let old = "pub type Money = { cents: i32 }\npub fn euros(count: i32) -> Money { Money { cents: count * 100 } }\n";
    let new = "pub type Money = { cents: i64 }\npub fn zero() -> Money { Money { cents: 0 } }\n";
    let folder = helpers::folder_with(
        "packages_changes",
        &[
            ("old/asterion.toml", &manifest("money", &[])),
            ("old/src/lib.ast", old),
            ("new/asterion.toml", &manifest("money", &[])),
            ("new/src/lib.ast", new),
        ],
    );
    let (old, new) = (folder.join("old"), folder.join("new"));
    let compare = |now: &PathBuf, before: &PathBuf| {
        let (now, before) = (now.to_str().unwrap(), before.to_str().unwrap());
        let output = program::asterion(&["publish", "--check", "--against", before, now]);
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(
        compare(&new, &old),
        "raise the first number of the version, because of these changes:\n  \
         first number: `lib.Money` changed\n    \
         before: type = { cents: i32 }\n    \
         now:    type = { cents: i64 }\n  \
         first number: `lib.euros` is gone\n  \
         second number: `lib.zero` is new\n"
    );
    assert_eq!(
        compare(&old, &old),
        "nothing changed for other packages, so it is enough to raise the third number of the \
         version\n"
    );
    let output = program::asterion(&["publish", new.to_str().unwrap()]);
    assert!(!output.status.success());
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("a package needs a `version` to be published"),
        "{errors}"
    );
}

// [PKG-14]
#[test]
fn a_version_that_is_too_low_for_a_change_is_rejected() {
    let old = "pub fn euros(count: i32) -> i32 { count * 100 }\n";
    let new = "pub fn cents(count: i32) -> i32 { count }\n";
    let versioned =
        |version: &str| format!("[package]\nname = \"money\"\nversion = \"{version}\"\n");
    let folder = helpers::folder_with(
        "packages_version_check",
        &[
            ("old/asterion.toml", &versioned("1.4.2")),
            ("old/src/lib.ast", old),
            ("new/asterion.toml", &versioned("1.5.0")),
            ("new/src/lib.ast", new),
        ],
    );
    let (old, new) = (folder.join("old"), folder.join("new"));
    let check = || {
        let (now, before) = (new.to_str().unwrap(), old.to_str().unwrap());
        program::asterion(&["publish", "--check", "--against", before, now])
    };
    let output = check();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "the version 1.5.0 is too low after 1.4.2, because of these changes: it has to be at least \
         2.0.0\n"
    );
    fs::write(new.join("asterion.toml"), versioned("2.0.0")).unwrap();
    let output = check();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert!(output.status.success());
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.ends_with("the version 2.0.0 is right for these changes after 1.4.2\n"),
        "{said}"
    );
}

// [PKG-14]
#[test]
fn the_message_about_a_low_version_fits_a_version_with_a_tag() {
    let old = "pub fn euros(count: i32) -> i32 { count * 100 }\n";
    let new = "pub fn cents(count: i32) -> i32 { count }\n";
    let versioned =
        |version: &str| format!("[package]\nname = \"money\"\nversion = \"{version}\"\n");
    let problem = |name: &str, before: (&str, &str), now: (&str, &str)| {
        let files = [
            ("old/asterion.toml", &*versioned(before.0)),
            ("old/src/lib.ast", before.1),
            ("new/asterion.toml", &*versioned(now.0)),
            ("new/src/lib.ast", now.1),
        ];
        let folder = helpers::folder_with(name, &files);
        let (old, new) = (folder.join("old"), folder.join("new"));
        let (now, before) = (new.to_str().unwrap(), old.to_str().unwrap());
        let output = program::asterion(&["publish", "--check", "--against", before, now]);
        assert_eq!(output.status.code(), Some(1));
        String::from_utf8(output.stderr).unwrap()
    };
    assert_eq!(
        problem(
            "version_tag_same",
            ("2.0.0-beta.1", old),
            ("2.0.0-beta.1", new)
        ),
        "the version 2.0.0-beta.1 is too low after 2.0.0-beta.1, because of these changes: it has \
         to be a later version with the numbers 2.0.0, or at least 3.0.0\n"
    );
    assert_eq!(
        problem(
            "version_back_unchanged",
            ("2.0.0", old),
            ("2.0.0-beta.1", old)
        ),
        "the version 2.0.0-beta.1 is too low after 2.0.0, because of these changes: it has to be \
         2.0.0 or higher\n"
    );
    assert_eq!(
        problem("version_tag_other", ("2.0.0-beta.1", old), ("2.0.1", new)),
        "the version 2.0.1 is too low after 2.0.0-beta.1, because of these changes: it has to be a \
         later version with the numbers 2.0.0, or at least 3.0.0\n"
    );
    assert_eq!(
        problem("version_same_changed", ("2.0.0", old), ("2.0.0", new)),
        "the version 2.0.0 is too low after 2.0.0, because of these changes: it has to be at least \
         3.0.0\n"
    );
}
