//! The standard library itself: in the repository, as a copy for editors, and among other copies.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use crate::commands;
use crate::files::folder;
use crate::files::packages::lsp::{self, Server};

const HOUR: Duration = Duration::from_secs(60 * 60);

/// The library in this repository.
fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../stdlib/src")
}

fn copy(from: &Path, to: &Path) {
    folder::create(to);
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            folder::write(&target, &fs::read_to_string(entry.path()).unwrap());
        }
    }
}

// [CMD-01], [PKG-24]
#[test]
fn a_file_of_the_standard_library_is_checked_as_a_part_of_it() {
    // It has `extern` declarations that only the library can have.
    let crypto = library().join("crypto/key.ast");
    let one = commands::asterion(&["check"], &crypto);
    assert_eq!(one.code, Some(0), "{}", one.errors);
    assert_eq!(one.errors, "no problems in 1 file\n");
    let all = commands::asterion(&["check"], &library());
    assert_eq!(all.code, Some(0), "{}", all.errors);
    // Not one warning either: what the compiler says about the library, it says to others as well.
    assert!(all.errors.starts_with("no problems in "), "{}", all.errors);
}

// [CMD-01], [PKG-24], [EXP-07]
#[test]
fn an_array_that_the_standard_library_copies_again_and_again_is_found() {
    let folder = folder::empty("library_copies_arrays").join("src");
    copy(&library(), &folder);
    let path = folder.join("encoding/base64.ast");
    let text = fs::read_to_string(&path).unwrap();
    let more = "\npub fn halves(of: usize, all: Array[usize]) -> Array[usize] {\n  \
                if of == 0 { all } else { halves(of / 2, halves(of / 2, all).push(of)) }\n}\n";
    folder::write(&path, &format!("{text}{more}"));
    let checked = commands::asterion(&["check"], &folder);
    assert_eq!(checked.code, Some(0), "{}", checked.errors);
    // The library is for both targets, and a native program changes this array in place.
    let warning = "warning[EXP-07]: in the browser, each call of this function copies `all`, because `halves`";
    let place = "encoding/base64.ast:";
    assert!(checked.errors.contains(warning), "{}", checked.errors);
    assert!(checked.errors.contains(place), "{}", checked.errors);
    assert!(
        checked.errors.contains("\n1 warning in "),
        "{}",
        checked.errors
    );
}

// [CMD-01], [PKG-24]
#[test]
fn a_mistake_in_the_standard_library_is_found_where_it_is() {
    let folder = folder::empty("library_mistake").join("src");
    copy(&library(), &folder);
    let path = folder.join("encoding/base64.ast");
    let text = fs::read_to_string(&path).unwrap();
    folder::write(
        &path,
        &text.replacen("pub fn decode(", "pub fn decoded(", 1),
    );
    let user = commands::asterion(&["check"], &folder.join("encoding/basic.ast"));
    assert_eq!(user.code, Some(1));
    assert!(
        user.errors
            .contains("the module `base64` has nothing called `decode`"),
        "{}",
        user.errors
    );
    let other = commands::asterion(&["check"], &folder.join("core/char.ast"));
    assert_eq!(other.errors, "no problems in 1 file\n");
}

// [MOD-01], [PKG-24]
#[test]
fn two_files_of_the_library_that_are_the_same_module_are_a_mistake() {
    let folder = folder::empty("library_twice").join("src");
    copy(&library(), &folder);
    folder::write(
        &folder.join("encoding/yaml.ast"),
        "pub fn one() -> i32 { 1 }\n",
    );
    let checked = commands::asterion(&["check"], &folder);
    assert_eq!(checked.code, Some(1));
    let errors = checked.errors.replace(folder.to_str().unwrap(), "src");
    let message = "`src/encoding/yaml/lib.ast` and `src/encoding/yaml.ast` are both the module `std/encoding/yaml`";
    assert!(errors.contains(message), "{errors}");
}

// [PKG-24]
#[test]
fn a_program_with_modules_that_are_called_like_those_of_the_library_is_a_program() {
    let folder = folder::empty("library_names");
    folder::write(
        &folder.join("asterion.toml"),
        "[package]\nname = \"shop\"\n",
    );
    for name in ["prelude", "array", "i32", "string"] {
        folder::write(
            &folder.join(format!("src/{name}.ast")),
            "pub fn one() -> i32 { 1 }\n",
        );
    }
    let main = "fn main() -> Unit does Console { print_line(\"a\") }\n";
    folder::write(&folder.join("src/main.ast"), main);
    let checked = commands::asterion(&["check"], &folder.join("src/main.ast"));
    assert_eq!(checked.errors, "no problems in 1 file\n");
}

/// Starts the server with this cache, and waits until it has answered.
fn started(cache: &Path) -> Server {
    let mut server = Server::start_with(cache);
    server.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#);
    server.receive_with(r#""id":1"#);
    server.send(r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#);
    server
}

/// Makes the copy of another version that was used last this long ago.
fn older(cache: &Path, name: &str, age: Duration) -> PathBuf {
    let version = cache.join(name);
    let sources = version.join("stdlib");
    folder::create(&sources);
    folder::write(&sources.join("list.ast"), "pub fn old() -> i32 { 1 }\n");
    set_age(&sources, age);
    version
}

fn set_age(path: &Path, age: Duration) {
    let time = UNIX_EPOCH + UNIX_EPOCH.elapsed().unwrap() - age;
    let file = OpenOptions::new().read(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

/// The folder of the version of the server.
fn own(cache: &Path) -> PathBuf {
    let mut found = fs::read_dir(cache)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    found
        .find(|path| path.join("stdlib/prelude.ast").exists())
        .unwrap()
}

// [PKG-24]
#[test]
fn a_new_copy_of_the_library_replaces_those_that_nobody_uses() {
    let folder = folder::empty("library_copies");
    let cache = folder.join("cache");
    let old = older(&cache, "0.0.9-0123456789ab", 25 * HOUR);
    let recent = older(&cache, "0.0.9-aaaaaaaaaaaa", 23 * HOUR);
    // This one was made long ago, and used today.
    let used = older(&cache, "0.0.9-bbbbbbbbbbbb", 900 * HOUR);
    folder::write(&used.join("used"), "");
    let long_unused = older(&cache, "0.0.9-cccccccccccc", 900 * HOUR);
    folder::write(&long_unused.join("used"), "");
    set_age(&long_unused.join("used"), 25 * HOUR);
    // None of these is a copy of the library alone.
    let fetched = older(&cache, "git", 900 * HOUR);
    let named = older(&cache, "0.0.9-notes", 900 * HOUR);
    let with_more = older(&cache, "0.0.9-dddddddddddd", 900 * HOUR);
    folder::write(&with_more.join("notes.txt"), "mine\n");
    // Links are not followed, neither to a version nor to its sources.
    let elsewhere = older(&folder, "elsewhere", 900 * HOUR);
    folder::link(
        elsewhere.to_str().unwrap(),
        &cache.join("0.0.9-eeeeeeeeeeee"),
    );
    let linked = cache.join("0.0.9-ffffffffffff");
    folder::create(&linked);
    folder::link(
        elsewhere.join("stdlib").to_str().unwrap(),
        &linked.join("stdlib"),
    );

    let server = started(&cache);
    for gone in [old, long_unused] {
        assert!(!gone.exists(), "{}", gone.display());
    }
    for kept in [recent, used, fetched, named, with_more, elsewhere] {
        assert!(kept.join("stdlib/list.ast").exists(), "{}", kept.display());
    }
    assert!(linked.join("stdlib/list.ast").exists());
    assert!(own(&cache).join("used").exists());
    drop(server);
}

// [PKG-24]
#[test]
fn a_copy_of_the_library_stays_while_a_program_uses_it() {
    let cache = folder::empty("library_used").join("cache");
    let first = started(&cache);
    // The copy of a version that runs since yesterday.
    let running = cache.join("0.0.9-0123456789ab");
    let own = own(&cache);
    folder::rename(&own, &running);
    set_age(&running.join("used"), 25 * HOUR);
    // The one of a version that is gone, of which the editor still has a file open.
    let open = older(&cache, "0.0.9-aaaaaaaaaaaa", HOUR);
    copy(&library(), &open.join("stdlib"));
    let path = open.join("stdlib/encoding/base64.ast");
    let mut second = started(&cache);
    assert!(running.join("stdlib/prelude.ast").exists());
    assert!(open.join("stdlib/prelude.ast").exists());

    second.send(&lsp::opened(&path, &fs::read_to_string(&path).unwrap()));
    let uri = format!("file://{}", fs::canonicalize(&path).unwrap().display());
    second.send(&format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/documentSymbol","params":{{"textDocument":{{"uri":"{uri}"}}}}}}"#
    ));
    assert!(second.receive_with(r#""id":2"#).contains("decode"));
    set_age(&open.join("used"), 25 * HOUR);
    // Another version is installed and writes its own copy.
    folder::rename(&own, &cache.join("moved"));
    let third = started(&cache);
    assert!(running.join("stdlib/prelude.ast").exists());
    assert!(path.exists());
    drop((first, second));

    folder::rename(&own, &cache.join("moved again"));
    drop(started(&cache));
    assert!(!running.exists());
    assert!(!open.exists());
    drop(third);
}
