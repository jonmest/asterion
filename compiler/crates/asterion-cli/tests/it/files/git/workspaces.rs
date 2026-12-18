//! Workspaces with packages from Git.

use std::fs;
use std::process::Command;

use crate::files::git::setup::{self, World};

// [PKG-04]
#[test]
fn no_package_of_a_workspace_is_built_while_two_of_them_need_two_commits() {
    let world = World::new("git_workspace_first");
    let first = setup::commit(&world.repository, 1);
    let second = setup::commit(&world.repository, 2);
    let root = "[workspace]\npackages = [\"shop\", \"other\"]\n";
    fs::write(world.folder.join("asterion.toml"), root).unwrap();
    let main = fs::read_to_string(world.folder.join("shop/src/main.ast")).unwrap();
    fs::create_dir_all(world.folder.join("other/src")).unwrap();
    fs::write(world.folder.join("other/src/main.ast"), main).unwrap();
    let repository = world.repository.display();
    let other = format!(
        "[package]\nname = \"other\"\n\n[dependencies]\n\
         json = {{ git = \"{repository}\", commit = \"{second}\" }}\n"
    );
    fs::write(world.folder.join("other/asterion.toml"), other).unwrap();
    world.depend_on(&first);
    // There is no `asterion.lock` yet, and `shop` alone would be fine.
    let mut process = Command::new(env!("CARGO_BIN_EXE_asterion"));
    let process = process.arg("build").arg(world.folder.join("shop"));
    let output = process
        .env("ASTERION_CACHE", world.folder.join("cache"))
        .output();
    let output = output.unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(errors.contains("need `json` at two commits"), "{errors}");
    assert!(!world.folder.join("asterion.lock").exists());
    assert!(!world.folder.join("shop/dist").exists());
}

// [PKG-04]
#[test]
fn the_packages_of_a_workspace_share_one_lock_file_and_one_commit() {
    let world = World::new("git_workspace");
    let first = setup::commit(&world.repository, 1);
    let second = setup::commit(&world.repository, 2);
    let root = "[workspace]\npackages = [\"shop\", \"other\"]\n";
    fs::write(world.folder.join("asterion.toml"), root).unwrap();
    let main = fs::read_to_string(world.folder.join("shop/src/main.ast")).unwrap();
    fs::create_dir_all(world.folder.join("other/src")).unwrap();
    fs::write(world.folder.join("other/src/main.ast"), main).unwrap();
    let other = |id: &str| {
        let repository = world.repository.display();
        let text = format!(
            "[package]\nname = \"other\"\n\n[dependencies]\n\
             json = {{ git = \"{repository}\", commit = \"{id}\" }}\n"
        );
        fs::write(world.folder.join("other/asterion.toml"), text).unwrap();
    };
    let asterion = |command: &str, folder: &str| {
        let mut process = Command::new(env!("CARGO_BIN_EXE_asterion"));
        let process = process.arg(command).arg(world.folder.join(folder));
        let output = process
            .env("ASTERION_CACHE", world.folder.join("cache"))
            .output();
        let output = output.unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        (
            output.status.code(),
            errors.replace(&format!("{}/", world.folder.display()), ""),
        )
    };
    world.depend_on(&first);
    other(&first);
    assert_eq!(world.run(), "1\n");
    let lock = || fs::read_to_string(world.folder.join("asterion.lock")).unwrap();
    assert!(lock().contains(&first));
    assert!(!world.folder.join("shop/asterion.lock").exists());
    // The other package finds the same file, and cannot use another commit.
    other(&second);
    let (code, errors) = asterion("run", "other");
    assert_eq!(code, Some(1));
    let both = format!("need `json` at two commits, {first} and {second}.");
    assert!(
        errors.starts_with("asterion.toml: ") && errors.contains(&both),
        "{errors}"
    );
    let (code, errors) = asterion("update", "");
    assert_eq!(code, Some(1));
    assert!(
        errors.starts_with("asterion.toml: ") && errors.contains(&both),
        "{errors}"
    );
    assert!(lock().contains(&first));
    // An update is for all packages of the workspace, wherever it is started.
    world.depend_on(&second);
    let (code, errors) = asterion("update", "other");
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(lock().contains(&second) && !lock().contains(&first));
    assert_eq!(world.run(), "2\n");
}
