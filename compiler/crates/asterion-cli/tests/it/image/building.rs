//! Builds images. They are read back, not started, so no Docker is needed. The runtime library of the
//! native target has to be next to `asterion`: `just runtime`.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::folder;
use crate::files::git::setup;
use crate::image::archive::{self, Entry, Layout};

const HELLO: &str = "fn main() -> Unit does Console { print_line(\"hello\") }\n";

const CLIENT: &str = "import std/net/http\n\n\
                      fn main() {\n  \
                      print_line(http.get(\"https://example.com/\")?.read_text()?)\n}\n";

const CERTIFICATE: &str = "-----BEGIN CERTIFICATE-----\nAA==\n-----END CERTIFICATE-----\n";

/// A package `hello` whose `asterion.toml` has this `[image]`.
fn package(name: &str, image: &str, main: &str) -> PathBuf {
    let folder = folder::empty(name);
    let toml = format!("[package]\nname = \"hello\"\nversion = \"1.2.0\"\n\n[image]\n{image}");
    folder::write(&folder.join("asterion.toml"), &toml);
    folder::write(&folder.join("src/main.ast"), main);
    folder
}

/// Runs `asterion build --image` for this machine, with `certificates` as the root certificates.
/// Gives whether it worked, and what it printed.
fn build(folder: &Path, more: &[&str], certificates: Option<&Path>) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    command.args(["build", "--image"]).args(more).arg(folder);
    command.env_remove("ASTERION_RUNTIME");
    if let Some(certificates) = certificates {
        command.env("SSL_CERT_FILE", certificates);
    }
    let output = command.output().unwrap();
    let printed = String::from_utf8(output.stderr).unwrap();
    (output.status.success(), printed)
}

/// Builds the image as [`build`] does, which has to work.
fn built(folder: &Path, more: &[&str], certificates: Option<&Path>) -> String {
    let (is_built, printed) = build(folder, more, certificates);
    assert!(is_built, "{printed}");
    printed
}

const HERE: [&str; 2] = ["--target", "native"];

/// A package with files, a port, and variables. Its image takes along what `[image]` names.
fn package_with_files(name: &str) -> PathBuf {
    let settings = "files = [\"templates\", \"prices.json\"]\nports = [8080]\n\
                    environment = [\"PLACE=0.0.0.0:8080\", \"KEY\"]\n";
    let folder = package(name, settings, HELLO);
    let deep = folder.join(deep());
    fs::create_dir_all(deep.parent().unwrap()).unwrap();
    folder::write(&deep, "deep");
    folder::write(&folder.join("templates/a.html"), "a");
    folder::write(&folder.join("prices.json"), "{}");
    folder::write(&folder.join("secret.txt"), "mine");
    folder
}

/// The path of a file that is too long for the header of a tar file.
fn deep() -> String {
    format!("templates/{}page.html", "deep/".repeat(20))
}

/// The digest of the image in `dist/hello.tar`, how it starts, and its files.
fn read(folder: &Path) -> (String, String, BTreeMap<String, Entry>) {
    let layout = Layout::read(&folder.join("dist/hello.tar"));
    let digest = archive::digests(&layout.text("index.json")).remove(0);
    let (config, files) = layout.image(&digest);
    (digest, config, files)
}

/// The names of the files, without those of folders.
fn names(files: &BTreeMap<String, Entry>) -> Vec<&str> {
    let names = files.keys().map(String::as_str);
    names.filter(|name| !name.ends_with('/')).collect()
}

// [PKG-31]
#[test]
fn an_image_has_the_program_and_what_the_package_names() {
    let folder = package_with_files("image_package");
    let printed = built(&folder, &HERE, None);
    let start =
        "docker run --read-only --cap-drop ALL --publish 8080:8080 --env KEY=... hello:1.2.0";
    assert!(printed.contains(start), "{printed}");
    let (_, config, files) = read(&folder);
    for part in [
        "\"User\":\"65532:65532\"",
        "\"ExposedPorts\":{\"8080/tcp\":{}}",
        "\"Env\":[\"PLACE=0.0.0.0:8080\"]",
        "\"Entrypoint\":[\"/bin/hello\"]",
        "\"WorkingDir\":\"/app\"",
        "\"asterion.environment\":\"KEY\"",
        "\"org.opencontainers.image.version\":\"1.2.0\"",
        "\"created\":\"1970-01-01T00:00:00Z\"",
    ] {
        assert!(config.contains(part), "{config}");
    }
    let long = format!("app/{}", deep());
    let expected = [
        "app/prices.json",
        "app/templates/a.html",
        &long,
        "bin/hello",
    ];
    assert_eq!(names(&files), expected);
    assert_eq!(files["app/prices.json"].mode, "0000644");
    assert_eq!(files["bin/hello"].mode, "0000755");
}

// [PKG-31]
#[test]
fn the_commands_to_start_an_image_can_be_copied() {
    let folder = package("image it's $(id)", "", HELLO);
    let printed = built(&folder, &HERE, None);
    let (_, path) = printed.split_once("docker load --input ").unwrap();
    let (path, _) = path.split_once('\n').unwrap();
    let echo = ["-c", &format!("printf %s {path}")];
    let word = Command::new("sh").args(echo).output().unwrap().stdout;
    let file = folder.join("dist/hello.tar");
    assert_eq!(String::from_utf8(word).unwrap(), file.to_str().unwrap());
}

// [PKG-31]
#[test]
fn an_image_can_be_read_by_docker_with_its_older_store() {
    let folder = package("image_docker", "name = \"ghcr.io/acme/hello\"\n", HELLO);
    built(&folder, &HERE, None);
    let layout = Layout::read(&folder.join("dist/hello.tar"));
    assert_eq!(
        layout.text("oci-layout"),
        "{\"imageLayoutVersion\":\"1.0.0\"}"
    );
    let docker = layout.text("manifest.json");
    let tags = "\"RepoTags\":[\"ghcr.io/acme/hello:1.2.0\"]";
    assert!(docker.contains(tags), "{docker}");
    let paths = docker.split('"').filter(|part| part.starts_with("blobs/"));
    let paths: Vec<_> = paths.collect();
    assert_eq!(paths.len(), 3, "the description and two layers: {docker}");
    for path in paths {
        assert!(layout.files.contains_key(path), "{path}");
    }
}

// [PKG-31], [PKG-19]
#[test]
fn the_same_package_gives_the_same_image_and_the_record_names_it() {
    let bytes = |folder: &Path, name: &str| folder::read(&folder.join("dist").join(name));
    let record = |folder: &Path| String::from_utf8(bytes(folder, "build.json")).unwrap();
    let folder = package_with_files("image_same");
    built(&folder, &HERE, None);
    let (digest, ..) = read(&folder);
    let first = record(&folder);
    assert!(
        first.contains(&format!("\"digest\": \"{digest}\"")),
        "{first}"
    );
    let tar = archive::sha256(&bytes(&folder, "hello.tar"));
    assert!(
        first.contains(&format!("\"hello.tar\": \"{tar}\"")),
        "{first}"
    );
    let other = package_with_files("image_same_elsewhere");
    built(&other, &HERE, None);
    assert_eq!(bytes(&folder, "hello.tar"), bytes(&other, "hello.tar"));
    assert_eq!(first, record(&other));
    // Another file is another input.
    folder::write(&other.join("prices.json"), "[]");
    built(&other, &HERE, None);
    let input = |record: &str| {
        let mut lines = record.lines().filter(|line| line.contains("\"input\""));
        lines.next().unwrap().to_owned()
    };
    assert_ne!(input(&first), input(&record(&other)));
}

// [PKG-31]
#[test]
fn the_program_in_an_image_is_what_a_build_writes() {
    let folder = package("image_program", "", HELLO);
    built(&folder, &HERE, None);
    let (_, _, files) = read(&folder);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native"])
        .arg(&folder)
        .env_remove("ASTERION_RUNTIME")
        .output();
    assert!(output.unwrap().status.success());
    assert_eq!(
        files["bin/hello"].content,
        folder::read(&folder.join("dist/hello"))
    );
    // The next build removed what the one before it wrote.
    assert!(!folder.join("dist/hello.tar").exists());
}

// [PKG-31]
#[test]
fn only_a_program_with_tls_gets_root_certificates() {
    let folder = package("image_certificates", "", CLIENT);
    let roots = folder.join("roots.pem");
    folder::write(&roots, CERTIFICATE);
    let place = "etc/ssl/certs/ca-certificates.crt";
    let printed = built(&folder, &HERE, Some(&roots));
    assert!(
        printed.contains("its root certificates are those in"),
        "{printed}"
    );
    assert_eq!(read(&folder).2[place].content, CERTIFICATE.as_bytes());
    // A key beside a certificate is no business of whoever gets the image.
    let key = "-----BEGIN PRIVATE KEY-----\nBB==\n-----END PRIVATE KEY-----\n";
    folder::write(&roots, &format!("{key}{CERTIFICATE}{key}"));
    built(&folder, &HERE, Some(&roots));
    assert_eq!(read(&folder).2[place].content, CERTIFICATE.as_bytes());
    folder::write(&roots, "nothing");
    let (is_built, printed) = build(&folder, &HERE, Some(&roots));
    assert!(
        !is_built && printed.contains("cannot read root certificates from"),
        "{printed}"
    );
    let plain = package("image_no_certificates", "", HELLO);
    built(&plain, &HERE, Some(&roots));
    assert!(!read(&plain).2.contains_key(place));
}

// [PKG-31]
#[test]
fn an_image_is_for_every_machine_that_is_installed() {
    let folder = package("image_machines", "", HELLO);
    built(&folder, &[], None);
    let layout = Layout::read(&folder.join("dist/hello.tar"));
    let index = archive::digests(&layout.text("index.json")).remove(0);
    let asterion = Path::new(env!("CARGO_BIN_EXE_asterion"));
    let is_installed = |name| asterion.with_file_name(name).is_file();
    // The other machine is there only after `just runtime-for`.
    let has_other = ["linux-x64", "linux-arm64"]
        .iter()
        .any(|machine| is_installed(format!("asterion-start-plain-{machine}")));
    if has_other {
        let json = layout.json(&index);
        let manifests = archive::digests(&json);
        assert_eq!(manifests.len(), 2, "{json}");
        for (manifest, architecture) in manifests.iter().zip(["amd64", "arm64"]) {
            let (config, files) = layout.image(manifest);
            let start = format!("{{\"architecture\":\"{architecture}\"");
            assert!(config.starts_with(&start), "{config}");
            assert!(files.contains_key("bin/hello"));
        }
    } else {
        assert!(layout.image(&index).1.contains_key("bin/hello"));
    }
}

// [PKG-31]
#[test]
fn an_image_names_the_commit_that_has_all_its_files() {
    let folder = package("image_commit", "", HELLO);
    folder::write(&folder.join(".gitignore"), "dist/\n");
    let git = |arguments: &[&str]| {
        let output = Command::new("git")
            .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
            .args(["-c", "commit.gpgsign=false", "-C"])
            .arg(&folder)
            .args(arguments)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "--quiet"]);
    git(&["add", "."]);
    git(&["commit", "--quiet", "--message", "one"]);
    let id = git(&["rev-parse", "HEAD"]);
    let config = || {
        let layout = Layout::read(&folder.join("dist/hello.tar"));
        layout
            .image(&archive::digests(&layout.text("index.json"))[0])
            .0
    };
    built(&folder, &HERE, None);
    let label = format!("\"org.opencontainers.image.revision\":\"{id}\"");
    assert!(config().contains(&label), "{}", config());
    folder::write(&folder.join("new.txt"), "new");
    let printed = built(&folder, &HERE, None);
    assert!(
        printed.contains("the image does not say from which commit it was built"),
        "{printed}"
    );
    assert!(!config().contains("image.revision"), "{}", config());
}

// [PKG-31]
#[test]
fn hidden_files_stay_out_of_an_image_unless_they_are_named() {
    let settings = "files = [\"site\", \"site/.well-known\", \".settings\"]\n";
    let folder = package("image_hidden", settings, HELLO);
    for name in [
        ".settings",
        "site/index.html",
        "site/.env",
        "site/.git/config",
        "site/.well-known/a.txt",
        "site/.well-known/.env",
        "site/deep/.env",
    ] {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        folder::write(&path, name);
    }
    let printed = built(&folder, &HERE, None);
    let expected = [
        "app/.settings",
        "app/site/.well-known/a.txt",
        "app/site/index.html",
        "bin/hello",
    ];
    assert_eq!(names(&read(&folder).2), expected);
    let (_, left) = printed.split_once("left out, because").unwrap();
    for name in [
        "site/.env",
        "site/.git",
        "site/.well-known/.env",
        "site/deep/.env",
    ] {
        assert!(left.contains(&format!("{name}\n")), "{printed}");
    }
    assert!(!left.contains("site/.well-known\n"), "{printed}");
}

// [PKG-31]
#[test]
fn an_image_with_a_file_that_git_ignores_names_no_commit() {
    let folder = package("image_ignored", "files = [\"conf\"]\n", HELLO);
    fs::create_dir_all(folder.join("conf")).unwrap();
    folder::write(&folder.join("conf/a.json"), "{}");
    let ignored = "dist/\nconf/local.json\nsrc/made.ast\n";
    folder::write(&folder.join(".gitignore"), ignored);
    setup::git(&folder, &["init", "--quiet"]);
    setup::git(&folder, &["add", "."]);
    setup::git(&folder, &["commit", "--quiet", "-m", "one"]);
    let names_commit = || {
        let record = String::from_utf8(folder::read(&folder.join("dist/build.json"))).unwrap();
        !record.contains("\"commit\": null")
    };
    built(&folder, &HERE, None);
    assert!(names_commit());
    // The code of the package counts as its files do.
    for name in ["conf/local.json", "src/made.ast"] {
        let path = folder.join(name);
        folder::write(&path, "// mine\n");
        let printed = built(&folder, &HERE, None);
        assert!(
            printed.contains("these files are not in the last commit"),
            "{printed}"
        );
        assert!(printed.contains(&format!("{name}\n")), "{printed}");
        assert!(!names_commit());
        fs::remove_file(path).unwrap();
    }
}

// [PKG-31]
#[test]
fn what_cannot_be_in_an_image_is_refused() {
    let folder = package("image_refused", "", HELLO);
    let (is_built, printed) = build(&folder, &["--target", "browser"], None);
    assert!(
        !is_built && printed.contains("a page cannot be a container image, only an executable")
    );
    symlink("/etc/hostname", folder.join("away")).unwrap();
    for (settings, message) in [
        ("name = \"Shop\"", "`Shop` cannot be the name of an image"),
        ("files = [\"none\"]", "which `files` of `[image]` lists"),
        ("files = [\"../a\"]", "without `..`"),
        (
            "files = [\"away\"]",
            "is a link to a file outside of the package",
        ),
    ] {
        let toml = format!("[package]\nname = \"hello\"\n\n[image]\n{settings}\n");
        folder::write(&folder.join("asterion.toml"), &toml);
        let (is_built, printed) = build(&folder, &HERE, None);
        assert!(!is_built && printed.contains(message), "{printed}");
    }
    assert!(!folder.join("dist").exists());
}

// [PKG-31]
#[test]
fn what_is_no_file_with_a_name_in_utf8_is_refused() {
    let folder = package("image_odd", "files = [\"odd\"]\n", HELLO);
    let odd = folder.join("odd");
    fs::create_dir_all(&odd).unwrap();
    // Both would get the same name.
    let bad = odd.join(OsStr::from_bytes(b"a\xff.txt"));
    folder::write(&bad, "one");
    folder::write(&odd.join(OsStr::from_bytes(b"a\xfe.txt")), "two");
    let (is_built, printed) = build(&folder, &HERE, None);
    assert!(!is_built && printed.contains("is not UTF-8"), "{printed}");
    fs::remove_dir_all(&odd).unwrap();
    fs::create_dir_all(&odd).unwrap();
    let made = Command::new("mkfifo").arg(odd.join("pipe")).status();
    assert!(made.unwrap().success());
    let (is_built, printed) = build(&folder, &HERE, None);
    assert!(
        !is_built && printed.contains("odd/pipe is not a file"),
        "{printed}"
    );
}

// [PKG-31], [PKG-30]
#[test]
fn an_app_gives_one_image_with_its_page() {
    let folder = folder::empty("image_app");
    let app = "[workspace]\npackages = [\"page\", \"service\"]\n\n[app]\npage = \"page\"\n\
               service = \"service\"\naddress = \"ADDRESS\"\nfiles = \"FILES\"\n\
               assets = [\"style.css\"]\n";
    folder::write(&folder.join("asterion.toml"), app);
    for name in ["page", "service"] {
        fs::create_dir_all(folder.join(name).join("src")).unwrap();
        let toml = format!("[package]\nname = \"{name}\"\n");
        folder::write(&folder.join(name).join("asterion.toml"), &toml);
        folder::write(&folder.join(name).join("src/main.ast"), HELLO);
    }
    folder::write(&folder.join("page/index.html"), "<p>mine</p>");
    folder::write(&folder.join("page/style.css"), "p {}");
    let printed = built(&folder, &HERE, None);
    assert!(
        printed.contains("--env ADDRESS=... service:latest"),
        "{printed}"
    );
    let layout = Layout::read(&folder.join("dist/service.tar"));
    let (config, files) = layout.image(&archive::digests(&layout.text("index.json"))[0]);
    assert!(config.contains("\"Env\":[\"FILES=/page\"]"), "{config}");
    let expected = [
        "bin/service",
        "page/dist/main.js",
        "page/index.html",
        "page/style.css",
    ];
    assert_eq!(names(&files), expected);
    assert!(folder.join("dist/build.json").is_file());

    let toml = "[package]\nname = \"service\"\n\n[image]\nenvironment = [\"FILES=/x\"]\n";
    folder::write(&folder.join("service/asterion.toml"), toml);
    let (is_built, printed) = build(&folder, &HERE, None);
    assert!(
        !is_built && printed.contains("remove `FILES` from"),
        "{printed}"
    );
}
