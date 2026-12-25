//! Packages that are asked for by version, which Git tags name.

use std::fs;
use std::path::Path;

use crate::files::git::setup::{self, World, git};

/// Names the last commit of the repository with a Git tag. One with a message is an object of its
/// own. Whether the user signs Git tags does not matter here.
fn tag(world: &World, name: &str, more: &[&str]) {
    let start = ["-c", "tag.gpgSign=false", "tag"];
    git(&world.repository, &[&start, more, &[name]].concat());
}

/// Makes a commit of `json` with this version, whose `answer` returns `number`, and its Git tag.
/// Returns the ID of the commit.
fn release(world: &World, version: &str, number: i32) -> String {
    let code = format!("pub fn answer() -> i32 {{ {number} }}\n");
    let id = setup::commit_of(
        &world.repository,
        &format!("version = \"{version}\"\n"),
        &code,
    );
    tag(world, &format!("v{version}"), &[]);
    id
}

/// Makes the program ask for `json` by version.
fn ask_for(world: &World, version: &str) {
    let repository = world.repository.display();
    let text = format!(
        "[package]\nname = \"shop\"\n\n[dependencies]\n\
         json = {{ git = \"{repository}\", version = \"{version}\" }} # for prices\n"
    );
    fs::write(world.folder.join("shop/asterion.toml"), text).unwrap();
}

/// A package in a folder that asks for `json` by version, and calls it.
fn user_of_json(world: &World, name: &str, version: &str) {
    let folder = world.folder.join(name);
    fs::create_dir_all(folder.join("src")).unwrap();
    let repository = world.repository.display();
    let manifest = format!(
        "[package]\nname = \"{name}\"\n\n[dependencies]\n\
         json = {{ git = \"{repository}\", version = \"{version}\" }}\n"
    );
    fs::write(folder.join("asterion.toml"), manifest).unwrap();
    let code = "import json\n\npub fn answer() -> i32 { json.answer() }\n";
    fs::write(folder.join("src/lib.ast"), code).unwrap();
}

/// Makes the program use `invoices` and `reports`, and no `json` itself.
fn use_invoices_and_reports(world: &World) {
    let manifest = "[package]\nname = \"shop\"\n\n[dependencies]\n\
                    invoices = { path = \"../invoices\" }\nreports = { path = \"../reports\" }\n";
    fs::write(world.folder.join("shop/asterion.toml"), manifest).unwrap();
    let main = "import invoices\nimport reports\n\n\
                fn main() -> Unit does Console {\n  \
                Console.print_line(\"${invoices.answer()} ${reports.answer()}\")\n}\n";
    fs::write(world.folder.join("shop/src/main.ast"), main).unwrap();
}

/// What `asterion update` prints, after it worked.
fn update(world: &World, more: &[&str]) -> String {
    let output = world.asterion_with("update", more);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

/// Why `asterion update` did nothing.
fn refused(world: &World, more: &[&str]) -> String {
    let lock = world.lock();
    let output = world.asterion_with("update", more);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(world.lock(), lock, "nothing was updated");
    let errors = String::from_utf8(output.stderr).unwrap();
    errors.replace(&format!("{}/", world.folder.display()), "")
}

// [PKG-15]
#[test]
fn the_newest_compatible_version_is_chosen_once() {
    let world = World::new("git_release_once");
    release(&world, "2.0.9", 209);
    release(&world, "2.1.0", 210);
    let id = release(&world, "2.10.1", 2101);
    release(&world, "2.11.0-beta.1", 2110);
    release(&world, "3.0.0", 300);
    ask_for(&world, "2.1");
    assert_eq!(world.run(), "2101\n");
    let lock = world.lock();
    let repository = world.repository.display();
    let entry = format!(
        "name = \"json\"\nversion = \"2.10.1\"\ngit = \"{repository}\"\ntag = \"v2.10.1\"\n\
         commit = \"{id}\"\nsha256 = \""
    );
    assert!(lock.contains(&entry), "{lock}");

    // A newer version changes nothing, and a build does not even need the repository.
    release(&world, "2.12.0", 2120);
    let away = world.folder.join("away");
    fs::rename(&world.repository, &away).unwrap();
    assert_eq!(world.run(), "2101\n");
    assert_eq!(world.lock(), lock);
    fs::rename(&away, &world.repository).unwrap();

    let said = update(&world, &[]);
    assert_eq!(
        said,
        "json: 2.10.1 -> 2.12.0\n\
         json: 3.0.0 is newer than 2.12.0, and not compatible with it: `asterion update json@3` \
         moves to it\n"
    );
    assert_eq!(world.run(), "2120\n");
}

// [PKG-15]
#[test]
fn a_build_never_changes_the_version_in_the_lock_file() {
    let world = World::new("git_release_stale");
    release(&world, "1.4.0", 14);
    ask_for(&world, "1.4");
    assert_eq!(world.run(), "14\n");
    release(&world, "1.5.0", 15);
    ask_for(&world, "1.5");
    assert_eq!(
        world.problem(),
        "shop/asterion.toml: `json` is needed in the version 1.5, but `asterion.lock` has 1.4.0. \
         To choose again, run `asterion update json`\n"
    );
    assert_eq!(update(&world, &["json"]), "json: 1.4.0 -> 1.5.0\n");
    assert_eq!(world.run(), "15\n");
    // A commit in the file that no version chose does not count as one.
    let id = git(&world.repository, &["rev-parse", "HEAD"]);
    world.depend_on(&id);
    update(&world, &[]);
    assert!(!world.lock().contains("tag = "));
    ask_for(&world, "1.5");
    let problem = world.problem();
    assert!(problem.contains("not chosen by this version"), "{problem}");
}

// [PKG-15]
#[test]
fn a_git_tag_that_was_moved_is_an_error() {
    let world = World::new("git_release_moved");
    let first = release(&world, "1.0.0", 1);
    ask_for(&world, "1.0");
    assert_eq!(world.run(), "1\n");
    let second = setup::commit_of(
        &world.repository,
        "version = \"1.0.0\"\n",
        "pub fn answer() -> i32 { 2 }\npub fn more() -> i32 { 3 }\n",
    );
    tag(&world, "v1.0.0", &["--force"]);
    // The build uses the commit of the lock file.
    assert_eq!(world.run(), "1\n");
    assert_eq!(
        refused(&world, &[]),
        format!(
            "the Git tag `v1.0.0` of `json` was moved: it was at the commit {first}, and is at \
             {second} now. A version never changes, so ask the author of `json` why. To use the \
             new commit anyway, run `asterion update --accept json`\n"
        )
    );
    // Without a copy of the commit, a build says why it cannot be fetched any more.
    fs::remove_dir_all(world.folder.join("cache")).unwrap();
    let gone = world.folder.join("gone");
    fs::rename(&world.repository, &gone).unwrap();
    fs::create_dir_all(&world.repository).unwrap();
    git(&world.repository, &["init", "--quiet"]);
    release(&world, "1.0.0", 5);
    let problem = world.problem();
    assert!(
        problem.starts_with("the Git tag `v1.0.0` of `json` was moved"),
        "{problem}"
    );
    fs::remove_dir_all(&world.repository).unwrap();
    fs::rename(&gone, &world.repository).unwrap();

    let said = update(&world, &["--accept", "json"]);
    assert_eq!(
        said,
        "json: 1.0.0 -> 1.0.0\n  second number: `lib.more` is new\n"
    );
    assert_eq!(world.run(), "2\n");
}

// [PKG-07]
#[test]
fn packages_that_ask_for_compatible_versions_share_one() {
    let world = World::new("git_release_shared");
    release(&world, "1.1.0", 11);
    release(&world, "1.2.0", 12);
    user_of_json(&world, "invoices", "1.1");
    user_of_json(&world, "reports", "1.2");
    use_invoices_and_reports(&world);
    assert_eq!(world.run(), "12 12\n");
    assert_eq!(world.lock().matches("name = \"json\"").count(), 1);
}

// [PKG-07]
#[test]
fn versions_that_are_not_compatible_are_an_error_that_shows_who_needs_what() {
    let world = World::new("git_release_disagree");
    release(&world, "1.8.0", 18);
    let second = release(&world, "2.3.0", 23);
    user_of_json(&world, "invoices", "1.8");
    user_of_json(&world, "reports", "2.3");
    use_invoices_and_reports(&world);
    let start = "a program has one version of each package, and no version of `json` is enough \
                 for all that need it:\n  shop -> invoices needs 1.8\n";
    assert_eq!(
        world.problem(),
        format!("{start}  shop -> reports needs 2.3\n")
    );
    assert!(!world.folder.join("shop/asterion.lock").exists());
    // A commit is not another way around it.
    let manifest = world.folder.join("reports/asterion.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let text = text.replace("version = \"2.3\"", &format!("commit = \"{second}\""));
    fs::write(&manifest, text).unwrap();
    assert_eq!(
        world.problem(),
        format!("{start}  shop -> reports needs the commit {second}\n")
    );
}

// [PKG-04] [PKG-07]
#[test]
fn the_packages_of_a_workspace_share_one_version() {
    let world = World::new("git_release_workspace");
    release(&world, "1.0.0", 1);
    release(&world, "2.0.0", 2);
    let root = "[workspace]\npackages = [\"shop\", \"reports\"]\n";
    fs::write(world.folder.join("asterion.toml"), root).unwrap();
    ask_for(&world, "1");
    user_of_json(&world, "reports", "2");
    let problem = world.problem();
    assert!(
        problem.ends_with("\n  shop needs 1\n  reports needs 2\n"),
        "{problem}"
    );
    // `json@2` changes every `asterion.toml` of the workspace that asks for it.
    let said = update(&world, &["json@2"]);
    assert_eq!(said, "");
    let manifest = |name: &str| fs::read_to_string(world.folder.join(name).join("asterion.toml"));
    for name in ["shop", "reports"] {
        assert!(manifest(name).unwrap().contains("version = \"2\" }"));
    }
    assert_eq!(world.run(), "2\n");
}

// [PKG-15]
#[test]
fn an_update_can_go_to_a_version_that_is_not_compatible() {
    let world = World::new("git_release_raise");
    release(&world, "0.4.2", 42);
    ask_for(&world, "0.4");
    assert_eq!(world.run(), "42\n");
    release(&world, "0.5.1", 51);
    assert_eq!(
        update(&world, &["json"]),
        "json: 0.5.1 is newer than 0.4.2, and not compatible with it: `asterion update json@0.5` \
         moves to it\n"
    );
    let manifest = world.folder.join("shop/asterion.toml");
    let before = fs::read_to_string(&manifest).unwrap();
    assert_eq!(update(&world, &["json@0.5"]), "json: 0.4.2 -> 0.5.1\n");
    // Only the version changes, and the comment on its line stays.
    assert_eq!(
        fs::read_to_string(&manifest).unwrap(),
        before.replace("\"0.4\"", "\"0.5\"")
    );
    assert_eq!(world.run(), "51\n");
    assert_eq!(
        refused(&world, &["json@7"]),
        "shop/asterion.toml: there is no version of `json` for 7: the newest Git tag of a version \
         is `v0.5.1`\n"
    );
    assert_eq!(
        refused(&world, &["xml"]),
        "the program has no package `xml` from Git. A folder is written with `/`, such as `./xml`\n"
    );
    assert!(refused(&world, &["xml@2"]).starts_with("no `asterion.toml` here asks for a version"));
}

// [PKG-17]
#[test]
fn a_release_that_changed_more_than_its_version_says_is_refused() {
    let world = World::new("git_release_compared");
    release(&world, "1.0.0", 1);
    ask_for(&world, "1");
    assert_eq!(world.run(), "1\n");
    let code = "pub fn answer(more: i32) -> i32 { more }\n";
    setup::commit_of(&world.repository, "version = \"1.0.1\"\n", code);
    tag(&world, "v1.0.1", &[]);
    let problem = refused(&world, &[]);
    assert!(
        problem.starts_with(
            "`json` changed more than its version says: with these changes, 1.0.1 after 1.0.0 \
             has to be at least 2.0.0. Nothing was updated."
        ),
        "{problem}"
    );
}

/// Makes a commit of a package in the folder `name` of the repository, and its Git tag. `needs`
/// is the version of `text` that it asks for.
fn release_in_folder(world: &World, name: &str, version: &str, needs: Option<&str>) {
    let folder = world.repository.join(name);
    fs::create_dir_all(folder.join("src")).unwrap();
    let needs = needs.map_or_else(String::new, |version| {
        let repository = world.repository.display();
        format!(
            "[dependencies]\n\
             text = {{ git = \"{repository}\", version = \"{version}\", path = \"text\" }}\n"
        )
    });
    let manifest = format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n{needs}");
    fs::write(folder.join("asterion.toml"), manifest).unwrap();
    fs::write(folder.join("src/lib.ast"), "pub fn answer() -> i32 { 1 }\n").unwrap();
    git(&world.repository, &["add", "."]);
    git(&world.repository, &["commit", "--quiet", "-m", version]);
    tag(world, &format!("{name}/v{version}"), &["-m", "a release"]);
}

fn locked_versions(world: &World) -> Vec<String> {
    let lock = world.lock();
    let tags = lock.lines().filter_map(|line| line.strip_prefix("tag = "));
    tags.map(str::to_owned).collect()
}

// [PKG-13] [PKG-15]
#[test]
fn an_update_of_one_package_moves_only_what_it_needs() {
    let world = World::new("git_release_folders");
    release_in_folder(&world, "text", "1.1.0", None);
    release_in_folder(&world, "json", "1.0.0", Some("1.1"));
    let repository = world.repository.display();
    let manifest = format!(
        "[package]\nname = \"shop\"\n\n[dependencies]\n\
         text = {{ git = \"{repository}\", version = \"1\", path = \"text\" }}\n\
         json = {{ git = \"{repository}\", version = \"1\", path = \"json\" }}\n"
    );
    fs::write(world.folder.join("shop/asterion.toml"), manifest).unwrap();
    assert_eq!(world.run(), "1\n");
    release_in_folder(&world, "text", "1.2.0", None);
    let nothing = "nothing newer of `json` fits what `asterion.toml` asks for\n";
    assert_eq!(update(&world, &["json"]), nothing);
    assert_eq!(
        locked_versions(&world),
        ["\"json/v1.0.0\"", "\"text/v1.1.0\""]
    );
    release_in_folder(&world, "json", "1.0.1", Some("1.2"));
    release_in_folder(&world, "text", "1.3.0", None);
    assert_eq!(
        update(&world, &["json"]),
        "text: 1.1.0 -> 1.3.0\njson: 1.0.0 -> 1.0.1\n"
    );
    assert_eq!(
        locked_versions(&world),
        ["\"json/v1.0.1\"", "\"text/v1.3.0\""]
    );
}

// [PKG-13]
#[test]
fn a_git_tag_has_to_name_the_version_of_its_package() {
    let world = World::new("git_release_wrong_tag");
    setup::commit(&world.repository, 1);
    ask_for(&world, "1");
    assert_eq!(
        world.problem(),
        "shop/asterion.toml: there is no version of `json` for 1: the repository has no Git tag \
         for one, such as `v1.4.0`\n"
    );
    tag(&world, "v1.4.0", &[]);
    let problem = world.problem();
    assert!(
        problem.starts_with(
            "the Git tag `v1.4.0` of `json` is on a commit whose `asterion.toml` says the \
             version 1.0.1:"
        ),
        "{problem}"
    );
    assert!(!Path::new(&world.folder.join("shop/asterion.lock")).exists());
}
