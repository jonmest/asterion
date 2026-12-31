//! Links in a folder that a stranger made. Git keeps them, so a repository that was cloned can have
//! them at every place where a command writes.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use crate::files::folder;
use crate::program;

/// What a file of the user says, before and after.
const MINE: &str = "mine\n";

/// A package `shop` that uses JavaScript, and a file of the user next to it.
fn package(name: &str) -> (PathBuf, PathBuf) {
    let folder = folder::empty(name);
    let shop = folder.join("shop");
    fs::create_dir_all(shop.join("src")).unwrap();
    fs::create_dir_all(folder.join("home")).unwrap();
    folder::write(&folder.join("home/file"), MINE);
    let toml = "[package]\nname = \"shop\"\ntargets = [\"browser\"]\n";
    folder::write(&shop.join("asterion.toml"), toml);
    let main = "import std/foreign (IO)\n\n\
                extern \"js\" from \"./page.js\" {\n  fn show() -> Unit does IO\n}\n\n\
                fn main() -> Unit does IO { show() }\n";
    folder::write(&shop.join("src/main.ast"), main);
    folder::write(&shop.join("src/page.js"), "export function show() {}\n");
    (shop, folder.join("home"))
}

/// Runs a command that has to work.
fn works(arguments: &[&str], folder: &Path) {
    let (works, said) = run(arguments, folder);
    assert!(works, "{said}");
}

/// Runs a command that has to fail. Gives its messages.
fn fails(arguments: &[&str], folder: &Path) -> String {
    let (works, said) = run(arguments, folder);
    assert!(!works, "{said}");
    said
}

/// Whether a command works, and its messages.
fn run(arguments: &[&str], folder: &Path) -> (bool, String) {
    let arguments = [arguments, &[folder.to_str().unwrap()]].concat();
    let output = program::asterion(&arguments);
    let said = String::from_utf8(output.stderr).unwrap();
    (output.status.success(), said)
}

/// The files in `home`, all of which have to be as they were.
fn is_untouched(home: &Path) {
    let files = fs::read_dir(home).unwrap();
    let names: Vec<_> = files.map(|file| file.unwrap().file_name()).collect();
    assert_eq!(names, ["file"]);
    assert_eq!(fs::read_to_string(home.join("file")).unwrap(), MINE);
}

// [PKG-10]
#[test]
fn a_build_replaces_a_link_and_not_what_it_leads_to() {
    let (shop, home) = package("strangers_files");
    let dist = shop.join("dist");
    fs::create_dir_all(dist.join("foreign")).unwrap();
    for name in ["main.js", "build.json", "foreign/page.js"] {
        symlink(home.join("file"), dist.join(name)).unwrap();
    }
    // A link to nothing would make a new file there.
    symlink(home.join("new"), dist.join("index.html")).unwrap();
    works(&["build"], &shop);
    is_untouched(&home);
    let page = fs::read_to_string(dist.join("foreign/page.js")).unwrap();
    assert_eq!(page, "export function show() {}\n");
    assert!(!dist.join("index.html").is_symlink());
}

// [PKG-10]
#[test]
fn a_build_writes_into_no_folder_that_is_a_link() {
    let (shop, home) = package("strangers_folders");
    symlink(&home, shop.join("dist")).unwrap();
    let said = fails(&["build"], &shop);
    assert!(
        said.contains("shop/dist is a link, and `asterion` never writes to a link"),
        "{said}"
    );
    is_untouched(&home);
    fs::remove_file(shop.join("dist")).unwrap();
    fs::create_dir(shop.join("dist")).unwrap();
    symlink(&home, shop.join("dist/foreign")).unwrap();
    let said = fails(&["build"], &shop);
    assert!(said.contains("dist/foreign is a link"), "{said}");
    is_untouched(&home);
}

// [PKG-10]
#[test]
fn a_build_takes_along_no_file_behind_a_link_out_of_the_package() {
    let (shop, home) = package("strangers_content");
    fs::remove_file(shop.join("src/page.js")).unwrap();
    symlink(home.join("file"), shop.join("src/page.js")).unwrap();
    let said = fails(&["build"], &shop);
    assert!(
        said.contains("is a link to a file outside of the package"),
        "{said}"
    );
    assert!(!shop.join("dist").exists());
    // Another name for a file of the package is no way out.
    fs::remove_file(shop.join("src/page.js")).unwrap();
    folder::write(&shop.join("shown.js"), "export function show() {}\n");
    symlink("../shown.js", shop.join("src/page.js")).unwrap();
    works(&["build"], &shop);
}

// [PKG-10], [PKG-30]
#[test]
fn the_build_of_an_app_stays_in_its_folder() {
    let folder = folder::empty("strangers_app");
    let home = folder.join("home");
    fs::create_dir_all(home.join("page")).unwrap();
    folder::write(&home.join("page/file"), MINE);
    let app = folder.join("app");
    for name in ["page", "service"] {
        fs::create_dir_all(app.join(name).join("src")).unwrap();
        let toml = format!("[package]\nname = \"{name}\"\n");
        folder::write(&app.join(name).join("asterion.toml"), &toml);
        let main = "fn main() -> Unit does Console { print_line(\"a\") }\n";
        folder::write(&app.join(name).join("src/main.ast"), main);
    }
    let toml = "[workspace]\npackages = [\"page\", \"service\"]\n\n[app]\npage = \"page\"\n\
                service = \"service\"\naddress = \"ADDRESS\"\nfiles = \"FILES\"\n\
                assets = [\"icon\"]\n";
    folder::write(&app.join("asterion.toml"), toml);
    folder::write(&app.join("page/index.html"), "<p>mine</p>");
    symlink(&home, app.join("dist")).unwrap();
    folder::write(&app.join("page/icon"), "icon");
    let build = ["build"];
    let said = fails(&build, &app);
    assert!(said.contains("app/dist is a link"), "{said}");
    assert_eq!(fs::read_to_string(home.join("page/file")).unwrap(), MINE);
    fs::remove_file(app.join("dist")).unwrap();
    // A hidden file is not for whoever opens the page.
    fs::remove_file(app.join("page/icon")).unwrap();
    fs::create_dir(app.join("page/icon")).unwrap();
    folder::write(&app.join("page/icon/.env"), "secret");
    works(&build, &app);
    assert!(app.join("dist/page/index.html").is_file());
    assert!(!app.join("dist/page/icon").exists());
    fs::remove_dir_all(app.join("page/icon")).unwrap();
    symlink(home.join("page/file"), app.join("page/icon")).unwrap();
    let said = fails(&build, &app);
    assert!(
        said.contains("page/icon is a link to a file outside of the package"),
        "{said}"
    );
}

// [PKG-10], [ARC-24]
#[test]
fn formatting_changes_no_file_behind_a_link_in_a_folder() {
    let folder = folder::empty("strangers_fmt");
    let untidy = "fn f()->Unit{}\n";
    folder::write(&folder.join("mine.ast"), untidy);
    symlink("../mine.ast", folder.join("src/link.ast")).unwrap();
    let src = folder.join("src");
    works(&["fmt"], &src);
    let mine = || fs::read_to_string(folder.join("mine.ast")).unwrap();
    assert_eq!(mine(), untidy);
    // One that the user names is another name for the file.
    works(&["fmt"], &src.join("link.ast"));
    assert_eq!(mine(), "fn f() -> Unit {}\n");
    assert!(src.join("link.ast").is_symlink());
}

// [PKG-10], [PRG-25], [PRG-26]
#[test]
fn writing_an_api_replaces_links_and_not_what_they_lead_to() {
    let folder = folder::empty("strangers_api");
    let home = folder.join("home");
    fs::create_dir_all(&home).unwrap();
    let effect = "import std/net/remote (Api, CallProblem)\n\n\
                  pub(pkg) effect Shop {\n  fn count() -> i32 does Fail[CallProblem]\n}\n\n\
                  pub(pkg) let api: Api = remote.api(\"/api/shop\", version: \"1\")\n";
    folder::write(&folder.join("src/shop.ast"), effect);
    let toml = "[package]\nname = \"shop\"\nversion = \"1.0.0\"\n";
    folder::write(&folder.join("asterion.toml"), toml);
    works(&["api", "write"], &folder);
    let written = ["api.lock", "src/shop_remote.ast"];
    let read = |path: PathBuf| fs::read_to_string(path).unwrap();
    let before = written.map(|file| read(folder.join(file)));
    for (file, text) in written.iter().zip(&before) {
        let elsewhere = home.join(file.replace('/', "_"));
        folder::write(&elsewhere, text);
        fs::remove_file(folder.join(file)).unwrap();
        symlink(elsewhere, folder.join(file)).unwrap();
    }
    let more = effect.replace(
        "{\n  fn",
        "{\n  fn names() -> Array[String] does Fail[CallProblem]\n  fn",
    );
    folder::write(&folder.join("src/shop.ast"), &more);
    works(&["api", "write"], &folder);
    for (file, text) in written.iter().zip(&before) {
        assert_eq!(read(home.join(file.replace('/', "_"))), *text);
        assert!(!folder.join(file).is_symlink(), "{file}");
        assert_ne!(read(folder.join(file)), *text);
    }
}

// [ARC-22], [PKG-10]
#[test]
fn messages_show_what_would_change_the_terminal_as_code() {
    let folder = folder::empty("strangers_terminal");
    let main = "fn main() -> Unit { \u{1b}[2J \u{9b}31m \u{202e} }\n";
    let name = folder.join("src/a\u{9b}\u{1b}]0;x.ast");
    folder::write(&name, main);
    let said = fails(&["build"], &folder);
    assert!(said.contains("src/a\\u{9b}\\u{1b}]0;x.ast"), "{said}");
    assert!(said.contains("\\u{1b}[2J \\u{9b}31m \\u{202e}"), "{said}");
    let is_bad = |character| character != '\n' && asterion_render::changes_terminal(character);
    assert!(!said.contains(is_bad), "{said:?}");
    // Not only messages about code have names in them.
    let said = fails(&["build"], &folder.join("no\u{9b}\u{1b}[8m"));
    assert!(!said.contains(is_bad), "{said:?}");
}

// [ARC-22], [PRG-33]
#[test]
fn messages_and_logs_have_the_same_list_of_what_changes_the_terminal() {
    let folder = folder::empty("strangers_list");
    let characters = || (0..0x2100).filter_map(char::from_u32);
    let text: String = characters().flat_map(char::escape_unicode).collect();
    let main = format!(
        "fn main() -> Unit does Console {{\n  for character in \"{text}\".chars() {{\n    \
         let shown = Field.new(\"a\", \"${{character}}\").debug()\n    \
         if !shown.contains(\"${{character}}\") {{ print_line(\"${{character.code()}}\") }}\n  \
         }}\n}}\n"
    );
    folder::write(
        &folder.join("src/main.ast"),
        &format!("import std/observe/log (Field)\n\n{main}"),
    );
    let output = program::asterion(&["run", folder.to_str().unwrap()]);
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{said}");
    let listed = characters().filter(|character| asterion_render::changes_terminal(*character));
    let expected: Vec<_> = listed
        .map(|character| u32::from(character).to_string())
        .collect();
    let printed = String::from_utf8(output.stdout).unwrap();
    assert_eq!(printed.lines().collect::<Vec<_>>(), expected);
}
