//! Packages that come from a commit, and what is checked about it.

use std::fs;

use crate::files::git::setup::{self, World, git};

// [PKG-13], [PKG-08]
#[test]
fn a_package_comes_from_a_commit_of_a_repository() {
    let world = World::new("git_commit");
    let first = setup::commit(&world.repository, 1);
    setup::commit(&world.repository, 2);
    world.depend_on(&first);
    assert_eq!(
        world.run(),
        "1\n",
        "the commit that is named, not the newest one"
    );
    let lock = world.lock();
    let lines: Vec<_> = lock.lines().filter(|line| !line.starts_with('#')).collect();
    let repository = world.repository.display();
    assert_eq!(
        lines.get(..6).unwrap(),
        [
            "",
            "[[package]]",
            "name = \"json\"",
            "version = \"1.0.1\"",
            &*format!("git = \"{repository}\""),
            &*format!("commit = \"{first}\""),
        ]
    );
    let hash = lines.get(6).unwrap().strip_prefix("sha256 = \"").unwrap();
    assert_eq!(hash.len(), 65, "{hash}");
    // The second time, nothing is fetched and nothing is written.
    fs::remove_dir_all(&world.repository).unwrap();
    assert_eq!(world.run(), "1\n");
    assert_eq!(world.lock(), lock);
}

// [PKG-08]
#[test]
fn only_update_moves_a_package_to_another_commit() {
    let world = World::new("git_update");
    let first = setup::commit(&world.repository, 1);
    let second = setup::commit(&world.repository, 2);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    let lock = world.lock();
    world.depend_on(&second);
    assert_eq!(
        world.problem(),
        "`asterion.toml` and `asterion.lock` name different commits for `json`. To use the one \
         from `asterion.toml`, run `asterion update`\n"
    );
    assert_eq!(world.lock(), lock);
    let updated = world.asterion("update");
    assert_eq!(String::from_utf8(updated.stderr).unwrap(), "");
    assert_eq!(world.run(), "2\n");
    assert!(world.lock().contains(&second) && !world.lock().contains(&first));
    // Both commits stay in the folder of the user, each in a folder of its own.
    world.depend_on(&first);
    assert!(world.asterion("update").status.success());
    assert_eq!(world.run(), "1\n");
}

// [PKG-08]
#[test]
fn a_package_whose_files_were_changed_is_rejected() {
    let world = World::new("git_changed");
    let id = setup::commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let fetched = fs::read_dir(world.folder.join("cache/git")).unwrap();
    let repository = fetched.map(|entry| entry.unwrap().path()).next().unwrap();
    let code = repository.join(&id).join("src/lib.ast");
    fs::write(code, "pub fn answer() -> i32 { 666 }\n").unwrap();
    let problem = world.problem();
    assert!(
        problem.contains(
            "were changed after they were downloaded: delete this folder and build again"
        ),
        "{problem}"
    );
}

#[cfg(target_os = "linux")]
// [PKG-13]
#[test]
fn a_commit_with_files_whose_names_differ_only_in_case_is_rejected() {
    let world = World::new("git_case_clash");
    setup::commit(&world.repository, 1);
    fs::write(
        world.repository.join("src/Order.ast"),
        "pub fn upper() -> i32 { 1 }\n",
    )
    .unwrap();
    fs::write(
        world.repository.join("src/order.ast"),
        "pub fn lower() -> i32 { 2 }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(&world.repository, &["commit", "--quiet", "-m", "case"]);
    let id = git(&world.repository, &["rev-parse", "HEAD"]);
    world.depend_on(&id);
    assert_eq!(
        world.problem(),
        "the package `json` has the files `src/Order.ast` and `src/order.ast`, whose names differ \
         only in upper and lower case, which does not work on every system: rename one of them\n"
    );
}

// [PKG-13]
#[test]
fn a_commit_that_does_not_exist_is_reported() {
    let world = World::new("git_missing");
    setup::commit(&world.repository, 1);
    world.depend_on(&"0123456789".repeat(4));
    let problem = world.problem();
    assert!(
        problem.starts_with("shop/asterion.toml: the dependency `json` cannot be fetched: "),
        "{problem}"
    );
    assert!(!world.folder.join("shop/asterion.lock").exists());
    let left = fs::read_dir(world.folder.join("cache/git")).unwrap();
    let left = left.flat_map(|entry| fs::read_dir(entry.unwrap().path()).unwrap());
    assert_eq!(left.count(), 0, "nothing half fetched stays behind");
}

// [PKG-13]
#[test]
fn a_package_from_git_needs_a_version() {
    let world = World::new("git_no_version");
    let id = setup::commit_of(&world.repository, "", "pub fn answer() -> i32 { 1 }\n");
    world.depend_on(&id);
    assert_eq!(
        world.problem(),
        "shop/asterion.toml: the dependency `json` is from Git, so its `asterion.toml` needs a \
         `version`, such as `version = \"0.1.0\"`\n"
    );
}

// [PKG-08]
#[test]
fn a_lock_file_with_another_version_is_rejected() {
    let world = World::new("git_lock_version");
    let id = setup::commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let lock = world
        .lock()
        .replace("version = \"1.0.1\"", "version = \"9.9.9\"");
    fs::write(world.folder.join("shop/asterion.lock"), lock).unwrap();
    let problem = world.problem();
    assert_eq!(
        problem,
        "`asterion.lock` says `json` has version 9.9.9, but its `asterion.toml` says 1.0.1. Run \
         `asterion update` to correct it\n"
    );
}

// [PKG-08]
#[test]
fn a_changed_commit_is_rejected_before_its_manifest_is_read() {
    let world = World::new("git_changed_before_read");
    let id = setup::commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.1\"\n\n\
                    [dependencies]\nmissing = { path = \"missing\" }\n";
    fs::write(fetched.join("asterion.toml"), manifest).unwrap();
    let problem = world.problem();
    assert!(
        problem.contains(
            "were changed after they were downloaded: delete this folder and build again"
        ),
        "{problem}"
    );
}

// [PKG-19]
#[test]
fn a_build_names_the_commit_and_the_hash_of_a_package_from_git() {
    let world = World::new("git_build_record");
    let id = setup::commit(&world.repository, 1);
    world.depend_on(&id);
    assert!(
        world
            .asterion_with("build", &["--target", "browser"])
            .status
            .success()
    );
    let record = fs::read_to_string(world.folder.join("shop/dist/build.json")).unwrap();
    let lock = world.lock();
    let hash = lock.lines().find_map(|line| line.strip_prefix("sha256 = "));
    let hash = hash.unwrap();
    assert!(
        record.contains(&format!("\"commit\": \"{id}\", \"sha256\": {hash} }}")),
        "{record}"
    );
    assert!(
        record.contains("\"effects\": [\"Console\"],\n  \"foreign\": false"),
        "{record}"
    );
    // The file still names the commit, but the package now comes from a folder.
    let local = "[package]\nname = \"shop\"\n\n[dependencies]\n\
                 json = { path = \"../repository\" }\n";
    fs::write(world.folder.join("shop/asterion.toml"), local).unwrap();
    assert!(
        world
            .asterion_with("build", &["--target", "browser"])
            .status
            .success()
    );
    let record = fs::read_to_string(world.folder.join("shop/dist/build.json")).unwrap();
    assert!(record.contains("\"name\": \"json\""), "{record}");
    assert!(
        !record.contains("\"commit\"") && world.lock().contains(&id),
        "{record}"
    );
}

// [PKG-08]
#[test]
fn a_changed_folder_of_the_same_commit_is_rejected_for_another_package() {
    let world = World::new("git_changed_other_package");
    for (folder, number) in [("a", 1), ("b", 2)] {
        let package = world.repository.join(folder);
        fs::create_dir_all(package.join("src")).unwrap();
        fs::write(
            package.join("asterion.toml"),
            format!("[package]\nname = \"{folder}\"\nversion = \"1.0.1\"\n"),
        )
        .unwrap();
        fs::write(
            package.join("src/lib.ast"),
            format!("pub fn answer() -> i32 {{ {number} }}\n"),
        )
        .unwrap();
    }
    git(&world.repository, &["add", "."]);
    git(
        &world.repository,
        &["commit", "--quiet", "-m", "two packages"],
    );
    let id = git(&world.repository, &["rev-parse", "HEAD"]);
    let repository = world.repository.display();
    let use_package = |name: &str| {
        let manifest = format!(
            "[package]\nname = \"shop\"\n\n[dependencies]\n\
             {name} = {{ git = \"{repository}\", commit = \"{id}\", path = \"{name}\" }}\n"
        );
        fs::write(world.folder.join("shop/asterion.toml"), manifest).unwrap();
        let main = format!(
            "import {name}\n\n\
             fn main() -> Unit does Console {{ print_line(\"${{{name}.answer()}}\") }}\n"
        );
        fs::write(world.folder.join("shop/src/main.ast"), main).unwrap();
    };
    use_package("a");
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    let changed = fs::read_to_string(fetched.join("b/asterion.toml"))
        .unwrap()
        .replace("1.0.1", "1.0.2");
    fs::write(fetched.join("b/asterion.toml"), changed).unwrap();
    use_package("b");
    let problem = world.problem();
    assert!(
        problem.starts_with("the files of `")
            && problem.contains("` are not those that `asterion.lock` was written for"),
        "{problem}"
    );
}

// [PKG-13]
#[test]
fn a_lock_file_names_only_what_asterion_toml_can_name() {
    let world = World::new("git_lock_fields");
    let id = setup::commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let lock = world.lock();
    let commit_line = format!("commit = \"{id}\"\n");
    let changed = [
        lock.replace(&commit_line, "commit = \"../../outside\"\n"),
        lock.replace(
            &commit_line,
            &format!("{commit_line}path = \"../../outside\"\n"),
        ),
        lock.replace("git = \"", "git = \"ext::sh -c true "),
    ];
    for text in changed {
        assert_ne!(text, lock);
        fs::write(world.folder.join("shop/asterion.lock"), text).unwrap();
        for command in ["run", "update"] {
            let output = world.asterion(command);
            assert_eq!(output.status.code(), Some(1));
            let problem = String::from_utf8(output.stderr).unwrap();
            assert!(
                problem.contains("delete the file, and run the command again"),
                "{problem}"
            );
        }
    }
}
