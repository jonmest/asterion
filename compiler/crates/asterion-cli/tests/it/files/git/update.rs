//! What `update` checks between two commits.

use std::fs;

use crate::files::git::setup::{self, World, git};

// [PKG-17]
#[test]
fn update_stops_at_a_package_that_changed_more_than_its_version_says() {
    let world = World::new("git_update_check");
    let old = "pub fn answer() -> i32 { 1 }\npub fn old() -> i32 { 0 }\n";
    let new = "pub fn answer() -> i32 { 2 }\npub fn new() -> i32 { 0 }\n";
    let first = setup::commit_of(&world.repository, "version = \"1.4.2\"\n", old);
    let wrong = setup::commit_of(&world.repository, "version = \"1.4.3\"\n", new);
    let right = setup::commit_of(&world.repository, "version = \"2.0.0\"\n", new);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    let lock = world.lock();

    world.depend_on(&wrong);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.4.2 -> 1.4.3\n  first number: `lib.old` is gone\n  second number: `lib.new` is new\n"
    );
    assert_eq!(
        String::from_utf8(update.stderr).unwrap(),
        "`json` changed more than its version says: with these changes, 1.4.3 after 1.4.2 has \
         to be at least 2.0.0. Nothing was updated. If your code works with the changes, run \
         `asterion update --accept json`\n"
    );
    assert_eq!(world.lock(), lock, "nothing was updated");

    let accepted = world.asterion_with("update", &["--accept", "json"]);
    assert_eq!(String::from_utf8(accepted.stderr).unwrap(), "");
    assert!(world.lock().contains(&wrong));
    assert_eq!(world.run(), "2\n");

    // With the right version, the changes are listed, and the update goes through.
    world.depend_on(&first);
    assert!(
        world
            .asterion_with("update", &["--accept", "json"])
            .status
            .success()
    );
    world.depend_on(&right);
    let update = world.asterion("update");
    assert_eq!(String::from_utf8(update.stderr).unwrap(), "");
    let said = String::from_utf8(update.stdout).unwrap();
    assert!(
        said.starts_with("json: 1.4.2 -> 2.0.0\n  first number: `lib.old` is gone\n"),
        "{said}"
    );
    assert!(world.lock().contains(&right));
}

// [EXP-39], [PKG-14], [PKG-17]
#[test]
fn a_function_that_a_new_version_brings_never_takes_the_place_of_one_of_a_trait() {
    let world = World::new("git_update_trait");
    let old = "pub type Order = { price: i32 }\n\npub fn order() -> Order { Order { price: 3 } }\n";
    let new = format!("{old}\npub fn total(order: Order) -> i32 {{ order.price * 100 }}\n");
    let first = setup::commit_of(&world.repository, "version = \"1.0.0\"\n", old);
    let second = setup::commit_of(&world.repository, "version = \"1.1.0\"\n", &new);
    let main = |call: &str| {
        format!(
            "import json (Order, order)\n\n\
             trait Priced {{ fn total(self) -> i32 }}\n\n\
             impl Priced for Order {{ fn total(self) -> i32 {{ self.price + 1 }} }}\n\n\
             fn main() {{ print_line({call}) }}\n"
        )
    };
    let file = world.folder.join("shop/src/main.ast");
    fs::write(&file, main("order().total()")).unwrap();
    world.depend_on(&first);
    assert_eq!(world.run(), "4\n");

    world.depend_on(&second);
    let update = world.asterion("update");
    let errors = String::from_utf8(update.stderr).unwrap();
    assert!(
        errors.contains("this has errors with the new versions"),
        "{errors}"
    );
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.0.0 -> 1.1.0\n  second number: `lib.total` is new\n"
    );
    let problem = world.problem();
    for part in [
        "error[EXP-39]: both the type `Order` and the trait `Priced` have a function `total`\n",
        "shop/src/main.ast:7:24\n",
        "for that of the type, write `Order.total(value)`\n",
        "for that of the trait, write `Priced.total(value)`\n",
    ] {
        assert!(problem.contains(part), "{part}\n{problem}");
    }

    for (call, total) in [
        ("Order.total(order())", "300\n"),
        ("Priced.total(order())", "4\n"),
    ] {
        fs::write(&file, main(call)).unwrap();
        assert_eq!(world.run(), total);
    }
}

// [PKG-17], [PKG-11]
#[test]
fn update_stops_when_a_new_version_does_more_than_its_line_allows() {
    let world = World::new("git_update_allows");
    let native = |version: &str| format!("version = \"{version}\"\ntargets = [\"native\"]\n");
    let first = setup::commit_of(
        &world.repository,
        &native("1.0.1"),
        "pub fn answer() -> i32 { 1 }\n",
    );
    let more = "import std/system/files (Files)\n\n\
                pub fn answer() -> i32 { 2 }\n\
                pub fn load() -> Bool does Files { files.read_text(\"more\").is_ok() }\n";
    let harmless = setup::commit_of(&world.repository, &native("1.1.0"), more);
    let hidden = "import std/system/files (Files)\n\n\
                  pub fn answer() -> i32 does Files { if files.read_text(\"more\").is_ok() { 3 } else { 4 } }\n";
    let greedy = setup::commit_of(&world.repository, &native("2.0.0"), hidden);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");

    // The program does not use the function that reads files.
    world.depend_on(&harmless);
    let update = world.asterion("update");
    assert_eq!(String::from_utf8(update.stderr).unwrap(), "");
    let said = String::from_utf8(update.stdout).unwrap();
    let first_time = "  second number: the public functions use `Files` for the first time\n";
    assert!(said.contains(first_time), "{said}");
    let lock = world.lock();

    let main = "import json\n\nfn main() { print_line(json.answer()) }\n";
    fs::write(world.folder.join("shop/src/main.ast"), main).unwrap();
    world.depend_on(&greedy);
    let update = world.asterion_with("update", &["--accept", "json"]);
    assert_eq!(update.status.code(), Some(1));
    let errors = String::from_utf8(update.stderr).unwrap();
    assert!(
        errors.starts_with(
            "error[PKG-11]: `json` uses `Files`, which `allows` in `asterion.toml` does not list\n"
        ) && errors.contains(", allows = [\"Files\"] }`\n")
            && errors.ends_with(
                "\nnothing was updated. If this is right, change `asterion.toml` as it says, and \
                 run `asterion update` again\n"
            ),
        "{errors}"
    );
    assert_eq!(world.lock(), lock, "nothing was updated");

    let file = world.folder.join("shop/asterion.toml");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("\" }", "\", allows = [\"Files\"] }")).unwrap();
    let update = world.asterion("update");
    assert_eq!(String::from_utf8(update.stderr).unwrap(), "");
    assert!(world.lock().contains(&greedy));
    assert_eq!(world.run(), "4\n");
}

// [PKG-17]
#[test]
fn update_between_equal_versions_checks_an_added_declaration() {
    let world = World::new("git_equal_added");
    let base = "pub fn answer() -> i32 { 1 }\n";
    let first = setup::commit_of(&world.repository, "version = \"1.0.0\"\n", base);
    let added = setup::commit_of(
        &world.repository,
        "version = \"1.0.0\"\n",
        "pub fn answer() -> i32 { 1 }\npub fn new() -> i32 { 2 }\n",
    );
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&added);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.0.0 -> 1.0.0\n  second number: `lib.new` is new\n"
    );
    assert_eq!(
        String::from_utf8(update.stderr).unwrap(),
        "`json` changed, but its version is still 1.0.0: with these changes it has to be at \
         least 1.1.0. Nothing was updated. If your code works with the changes, run `asterion \
         update --accept json`\n"
    );
    assert!(
        world
            .asterion_with("update", &["--accept", "json"])
            .status
            .success()
    );
}

// [PKG-17]
#[test]
fn update_between_equal_versions_checks_a_removed_declaration() {
    let world = World::new("git_equal_removed");
    let first = setup::commit_of(
        &world.repository,
        "version = \"1.0.0\"\n",
        "pub fn answer() -> i32 { 1 }\npub fn old() -> i32 { 0 }\n",
    );
    let removed = setup::commit_of(
        &world.repository,
        "version = \"1.0.0\"\n",
        "pub fn answer() -> i32 { 1 }\n",
    );
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&removed);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    let stderr = String::from_utf8(update.stderr).unwrap();
    assert!(stderr.contains("at least 2.0.0"), "{stderr}");
}

/// Makes a commit of the version 1.0.0 of `json` with a module for the browser that calls
/// JavaScript.
fn commit_with_foreign_code(world: &World) -> String {
    let folder = world.repository.join("src");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("page.js"), "export const draw = () => {};\n").unwrap();
    let page = "import std/foreign (IO)\n\n\
                extern \"js\" from \"./page.js\" { fn draw() -> Unit does IO }\n";
    fs::write(folder.join("page.ast"), page).unwrap();
    let lines = "version = \"1.0.0\"\ntargets = [\"native\", \"browser\"]\n\
                 browser_modules = [\"page\"]\n";
    setup::commit_of(&world.repository, lines, "pub fn answer() -> i32 { 1 }\n")
}

// [PKG-17]
#[test]
fn update_between_equal_versions_checks_new_foreign_code() {
    let world = World::new("git_equal_foreign");
    let base = "pub fn answer() -> i32 { 1 }\n";
    let first = setup::commit_of(&world.repository, "version = \"1.0.0\"\n", base);
    let foreign = commit_with_foreign_code(&world);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&foreign);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.0.0 -> 1.0.0\n  first number: the package has `extern` declarations for the \
         first time\n"
    );
    let stderr = String::from_utf8(update.stderr).unwrap();
    assert!(stderr.contains("at least 2.0.0"), "{stderr}");
}

// [PKG-17]
#[test]
fn moving_back_reports_the_changes_in_the_order_of_the_move() {
    let world = World::new("git_update_back");
    let old = "pub fn answer() -> i32 { 1 }\n";
    let new = "pub fn answer() -> i32 { 1 }\npub fn extra() -> i32 { 2 }\n";
    let first = setup::commit_of(&world.repository, "version = \"1.0.0\"\n", old);
    let second = setup::commit_of(&world.repository, "version = \"1.0.1\"\n", new);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&second);
    assert!(
        world
            .asterion_with("update", &["--accept", "json"])
            .status
            .success()
    );
    world.depend_on(&first);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.0.1 -> 1.0.0\n  first number: `lib.extra` is gone\n"
    );
    assert_eq!(
        String::from_utf8(update.stderr).unwrap(),
        "`json` goes back from 1.0.1 to 1.0.0, and that can break your code. Nothing was updated. \
         If your code works with the changes, run `asterion update --accept json`\n"
    );
}

// [PKG-17]
#[test]
fn moving_back_to_new_foreign_code_is_not_accepted_silently() {
    let world = World::new("git_update_back_foreign");
    let plain = "pub fn answer() -> i32 { 1 }\n";
    let earlier = commit_with_foreign_code(&world);
    fs::remove_file(world.repository.join("src/page.ast")).unwrap();
    let later = setup::commit_of(&world.repository, "version = \"1.0.1\"\n", plain);
    world.depend_on(&later);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&earlier);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.0.1 -> 1.0.0\n  first number: the package has `extern` declarations for the \
         first time\n"
    );
    let stderr = String::from_utf8(update.stderr).unwrap();
    assert!(
        stderr.starts_with("`json` moves back from 1.0.1 to 1.0.0"),
        "{stderr}"
    );
    let accepted = world.asterion_with("update", &["--accept", "json"]);
    assert!(accepted.status.success());
    assert!(world.lock().contains(&earlier));
}

// [PKG-08], [PKG-17]
#[test]
fn an_update_does_not_compare_with_a_changed_copy_of_the_earlier_commit() {
    let world = World::new("git_update_changed_earlier");
    let first = setup::commit(&world.repository, 1);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    let second = setup::commit(&world.repository, 2);
    fs::write(world.cached(&first).join("src/added.ast"), "").unwrap();
    world.depend_on(&second);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    let problem = String::from_utf8(update.stderr).unwrap();
    assert!(
        problem.contains(
            "were changed after they were downloaded: delete this folder and build again"
        ),
        "{problem}"
    );
    assert!(world.lock().contains(&first));
}

// [PKG-13]
#[test]
fn an_update_to_a_commit_with_a_path_dependency_outside_its_commit_fails() {
    let world = World::new("git_update_path_outside");
    let first = setup::commit(&world.repository, 1);
    let outside = world.folder.join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(outside.join("asterion.toml"), "[package]\nname = \"sub\"\n").unwrap();
    fs::write(
        outside.join("src/lib.ast"),
        "pub fn number() -> i32 { 7 }\n",
    )
    .unwrap();
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.2\"\n\n\
                    [dependencies]\nsub = { path = \"../../../../outside\" }\n";
    fs::write(world.repository.join("asterion.toml"), manifest).unwrap();
    fs::write(
        world.repository.join("src/lib.ast"),
        "import sub\npub fn answer() -> i32 { sub.number() }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(&world.repository, &["commit", "--quiet", "-m", "outside"]);
    let second = git(&world.repository, &["rev-parse", "HEAD"]);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&second);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    let errors = String::from_utf8(update.stderr).unwrap();
    assert!(
        errors.contains(
            "the `path` of the dependency `sub` points outside of the Git repository of this \
             package"
        ),
        "{errors}"
    );
}

// [PKG-18]
#[test]
fn an_update_ignores_the_dev_dependencies_of_a_fetched_package() {
    let world = World::new("git_update_dev_dependency");
    let first = setup::commit(&world.repository, 1);
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.2\"\n\n\
                    [dev_dependencies]\nmissing = { path = \"missing\" }\n";
    fs::write(world.repository.join("asterion.toml"), manifest).unwrap();
    fs::write(
        world.repository.join("src/lib.ast"),
        "pub fn answer() -> i32 { 2 }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(
        &world.repository,
        &["commit", "--quiet", "-m", "dev dependency"],
    );
    let second = git(&world.repository, &["rev-parse", "HEAD"]);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&second);
    let update = world.asterion("update");
    assert_eq!(String::from_utf8(update.stderr).unwrap(), "");
    assert!(update.status.success());
    assert_eq!(world.run(), "2\n");
}
