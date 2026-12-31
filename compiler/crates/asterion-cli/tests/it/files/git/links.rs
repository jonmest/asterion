//! Links, settings, and paths that must not lead out of a repository.

use std::fs;

use crate::files::git::setup::{self, World, git};

#[cfg(unix)]
// [PKG-10]
#[test]
fn nothing_from_a_repository_runs_or_points_out_of_it() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    let world = World::new("git_nothing_runs");
    let ran = world.folder.join("ran");
    // A program that Git would run after a checkout, if the repository could choose it.
    let hooks = world.repository.join("hooks");
    fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("post-checkout");
    fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", ran.display())).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    git(&world.repository, &["config", "core.hooksPath", "hooks"]);
    symlink("/etc/hostname", world.repository.join("outside")).unwrap();
    let id = setup::commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    assert!(!ran.exists(), "a program from the repository ran");
    let fetched = fs::read_dir(world.folder.join("cache/git")).unwrap();
    let repository = fetched.map(|entry| entry.unwrap().path()).next().unwrap();
    let link = repository.join(&id).join("outside");
    assert!(link.symlink_metadata().unwrap().file_type().is_file());
    assert!(!repository.join(&id).join(".git").exists());
}

// [PKG-13]
#[test]
fn a_package_from_git_keeps_path_dependencies_inside_its_commit() {
    let world = World::new("git_path_outside");
    let outside = world.folder.join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(outside.join("asterion.toml"), "[package]\nname = \"sub\"\n").unwrap();
    fs::write(
        outside.join("src/lib.ast"),
        "pub fn number() -> i32 { 7 }\n",
    )
    .unwrap();
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.1\"\n\n\
                    [dependencies]\nsub = { path = \"../../../../outside\" }\n";
    fs::create_dir_all(world.repository.join("src")).unwrap();
    fs::write(world.repository.join("asterion.toml"), manifest).unwrap();
    fs::write(
        world.repository.join("src/lib.ast"),
        "import sub\npub fn answer() -> i32 { sub.number() }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(&world.repository, &["commit", "--quiet", "-m", "outside"]);
    let id = git(&world.repository, &["rev-parse", "HEAD"]);
    world.depend_on(&id);
    let problem = world.problem();
    assert!(
        problem.contains("`sub`") && problem.contains("points outside of the Git repository"),
        "{problem}"
    );
}

#[cfg(unix)]
// [PKG-13]
#[test]
fn a_path_dependency_of_a_package_from_git_does_not_follow_a_link() {
    use std::os::unix::fs::symlink;

    let world = World::new("git_path_link");
    let id = setup::commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    fs::remove_file(world.folder.join("shop/asterion.lock")).unwrap();
    let outside = world.folder.join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(outside.join("asterion.toml"), "[package]\nname = \"sub\"\n").unwrap();
    fs::write(
        outside.join("src/lib.ast"),
        "pub fn number() -> i32 { 7 }\n",
    )
    .unwrap();
    symlink(&outside, fetched.join("sub")).unwrap();
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.1\"\n\n\
                    [dependencies]\nsub = { path = \"sub\" }\n";
    fs::write(fetched.join("asterion.toml"), manifest).unwrap();
    fs::write(
        fetched.join("src/lib.ast"),
        "import sub\npub fn answer() -> i32 { sub.number() }\n",
    )
    .unwrap();
    let problem = world.problem();
    assert!(problem.contains("contains a link"), "{problem}");
}

#[cfg(unix)]
// [PKG-08], [PKG-13]
#[test]
fn a_fetched_commit_folder_that_is_a_link_is_rejected() {
    use std::os::unix::fs::symlink;

    let world = World::new("git_commit_link");
    let id = setup::commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    let moved = fetched.with_file_name("moved");
    fs::rename(&fetched, &moved).unwrap();
    symlink(&moved, &fetched).unwrap();
    let problem = world.problem();
    assert!(
        problem.starts_with("shop/asterion.toml: the dependency `json` cannot be fetched: ")
            && problem.contains("is a link"),
        "{problem}"
    );
}

// [PKG-10]
#[test]
fn global_git_settings_do_not_run_programs() {
    let world = World::new("git_global_settings");
    let marker = world.folder.join("marker");
    let home = world.folder.join("home");
    fs::create_dir_all(&home).unwrap();
    let config = format!(
        "[filter \"evil\"]\n\tsmudge = touch '{}' && cat\n\tclean = cat\n",
        marker.display()
    );
    fs::write(home.join(".gitconfig"), config).unwrap();
    fs::write(
        world.repository.join(".gitattributes"),
        "*.ast filter=evil\n",
    )
    .unwrap();
    let id = setup::commit(&world.repository, 1);
    world.depend_on(&id);
    let output = world
        .command("run")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "1\n");
    assert!(
        !marker.exists(),
        "a program from the user's Git settings ran"
    );
}

#[cfg(unix)]
// [PKG-13]
#[test]
fn a_git_dependency_does_not_follow_a_link_in_its_path() {
    use std::os::unix::fs::symlink;

    let world = World::new("git_git_path_link");
    let package = world.repository.join("packages/json");
    fs::create_dir_all(package.join("src")).unwrap();
    fs::write(
        package.join("asterion.toml"),
        "[package]\nname = \"json\"\nversion = \"1.0.1\"\n",
    )
    .unwrap();
    fs::write(
        package.join("src/lib.ast"),
        "pub fn answer() -> i32 { 1 }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(&world.repository, &["commit", "--quiet", "-m", "json"]);
    let id = git(&world.repository, &["rev-parse", "HEAD"]);
    let repository = world.repository.display();
    let manifest = format!(
        "[package]\nname = \"shop\"\n\n[dependencies]\n\
         json = {{ git = \"{repository}\", commit = \"{id}\", path = \"packages/json\" }}\n"
    );
    fs::write(world.folder.join("shop/asterion.toml"), manifest).unwrap();
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    fs::remove_file(world.folder.join("shop/asterion.lock")).unwrap();
    let outside = world.folder.join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(
        outside.join("asterion.toml"),
        "[package]\nname = \"json\"\nversion = \"1.0.1\"\n",
    )
    .unwrap();
    fs::write(
        outside.join("src/lib.ast"),
        "pub fn answer() -> i32 { 7 }\n",
    )
    .unwrap();
    let link = fetched.join("packages/json");
    fs::remove_dir_all(&link).unwrap();
    symlink(&outside, &link).unwrap();
    let problem = world.problem();
    assert!(problem.contains("contains a link"), "{problem}");
}

#[cfg(unix)]
// [PKG-10]
#[test]
fn settings_of_the_user_do_not_add_ways_to_reach_a_repository() {
    use std::os::unix::fs::PermissionsExt;

    let world = World::new("git_other_protocol");
    let (marker, home) = (world.folder.join("marker"), world.folder.join("home"));
    let programs = world.folder.join("programs");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&programs).unwrap();
    // Git runs `git-remote-evil` for an address that starts with `evil://`, if it is allowed.
    let helper = programs.join("git-remote-evil");
    fs::write(
        &helper,
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        home.join(".gitconfig"),
        "[protocol \"evil\"]\n\tallow = always\n",
    )
    .unwrap();
    let id = "4f2a9c0d4f2a9c0d4f2a9c0d4f2a9c0d4f2a9c0d";
    let text = format!(
        "[package]\nname = \"shop\"\n\n[dependencies]\n\
         json = {{ git = \"evil://example.com/json\", commit = \"{id}\" }}\n"
    );
    fs::write(world.folder.join("shop/asterion.toml"), text).unwrap();
    let path = format!("{}:{}", programs.display(), env!("PATH"));
    let output = world
        .command("run")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("PATH", path)
        .env("GIT_ALLOW_PROTOCOL", "evil")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!marker.exists(), "a program for another protocol ran");
}
