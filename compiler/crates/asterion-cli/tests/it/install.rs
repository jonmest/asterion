//! `install.sh`, with small scripts in place of the programs of a release.

#![cfg(target_os = "linux")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::files::folder;

/// Makes the files of a release in `$1`, for this machine and with the version `$2`.
const RELEASE: &str = r#"
set -eu
case "$(uname -m)" in x86_64) name=asterion-linux-x64 ;; *) name=asterion-linux-arm64 ;; esac
mkdir -p "$1/$name"
cd "$1"
printf '#!/bin/sh\necho "asterion %s"\n' "$2" >"$name/asterion"
echo "$2" >"$name/asterion-start"
echo licenses >"$name/LICENSES.txt"
chmod +x "$name/asterion"
ln -sf asterion "$name/ast"
tar -czf "$name.tar.gz" "$name"
sha256sum "$name.tar.gz" >SHA256SUMS
"#;

/// Where the tools are that the script needs.
const SYSTEM: &str = "/usr/bin:/bin";

/// A folder for one test, with a release in `release`. The programs go to `bin`.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        if folder.exists() {
            fs::remove_dir_all(&folder).unwrap();
        }
        fs::create_dir_all(folder.join("bin")).unwrap();
        let place = Self(folder);
        place.release("0.1.0");
        place
    }

    fn release(&self, version: &str) {
        self.shell(RELEASE, version);
    }

    /// Runs a script with the folder of the release as `$1` and `argument` as `$2`.
    fn shell(&self, script: &str, argument: &str) {
        let mut command = Command::new("sh");
        command.args(["-c", script, "sh"]);
        command.arg(self.0.join("release")).arg(argument);
        assert!(command.status().unwrap().success());
    }

    /// Runs `install.sh` with this `PATH`.
    fn install(&self, path: &str) -> Output {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../install.sh");
        let release = fs::canonicalize(self.0.join("release")).unwrap();
        Command::new("sh")
            .arg(script)
            .args(["--from", &format!("file://{}", release.display()), "--to"])
            .arg(self.bin())
            .env("PATH", path)
            .output()
            .unwrap()
    }

    /// `PATH` with the folder of the programs in it.
    fn path(&self) -> String {
        format!("{}:{SYSTEM}", self.bin().display())
    }

    fn bin(&self) -> PathBuf {
        fs::canonicalize(self.0.join("bin")).unwrap()
    }

    /// The names of the installed files.
    fn installed(&self) -> Vec<String> {
        let entries = fs::read_dir(self.bin()).unwrap();
        let mut names: Vec<_> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn printed(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

// [ARC-30]
#[test]
fn the_script_installs_and_updates_the_programs_only() {
    let place = Place::new("install_and_update");
    let first = place.install(&place.path());
    let bin = place.bin().display().to_string();
    assert_eq!(
        printed(&first),
        format!("installed asterion 0.1.0 in {bin}\n")
    );
    assert_eq!(place.installed(), ["ast", "asterion", "asterion-start"]);

    place.release("0.2.0");
    assert!(place.install(&place.path()).status.success());
    let short = Command::new(place.bin().join("ast")).output().unwrap();
    assert_eq!(printed(&short), "asterion 0.2.0\n");
    assert_eq!(place.installed(), ["ast", "asterion", "asterion-start"]);
}

// [ARC-30]
#[test]
fn the_script_installs_nothing_if_the_checksum_is_wrong() {
    let place = Place::new("install_checksum");
    place.shell(
        r#"for file in "$1"/*.tar.gz; do echo "$2" >>"$file"; done"#,
        "x",
    );
    let output = place.install(&place.path());
    let message = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1));
    assert!(message.contains("the checksum of"), "{message}");
    assert!(place.installed().is_empty());
}

// [ARC-30]
#[test]
fn the_script_leaves_another_program_named_ast_and_explains_the_path() {
    let place = Place::new("install_other_ast");
    place.shell(r#"echo "$2" >"$1/../bin/ast""#, "other");
    let text = printed(&place.install(SYSTEM));
    let bin = place.bin().display().to_string();
    assert!(
        text.contains(&format!("{bin}/ast is another program")),
        "{text}"
    );
    assert!(
        text.contains(&format!("export PATH=\"{bin}:$PATH\"")),
        "{text}"
    );
    place.shell(r#"grep -q "$2" "$1/../bin/ast""#, "other");
}

// [ARC-30]
#[test]
fn the_script_leaves_a_link_named_ast_whose_program_is_not_there_now() {
    let place = Place::new("install_other_link");
    place.shell(r#"ln -s "$2" "$1/../bin/ast""#, "/not/there/ast");
    let text = printed(&place.install(SYSTEM));
    assert!(text.contains("/ast is another program"), "{text}");
    let link = fs::read_link(place.bin().join("ast")).unwrap();
    assert_eq!(link, Path::new("/not/there/ast"));
}

// [ARC-30]
#[test]
fn the_script_installs_into_the_folder_that_it_was_given() {
    let place = Place::new("install_cdpath");
    let other = place.0.join("other");
    fs::create_dir_all(other.join("bin")).unwrap();
    let release = fs::canonicalize(place.0.join("release")).unwrap();
    let output = Command::new("sh")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../install.sh"))
        .args(["--from", &format!("file://{}", release.display())])
        .args(["--to", "bin"])
        .current_dir(&place.0)
        .env("CDPATH", &other)
        .env("PATH", SYSTEM)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(place.installed(), ["ast", "asterion", "asterion-start"]);
}

// [ARC-30]
#[test]
fn the_script_takes_away_a_start_program_that_the_new_version_does_not_have() {
    let place = Place::new("install_old_start");
    place.shell(
        r#"echo "$2" >"$1/../bin/asterion-start-old"; echo "$2" >"$1/../bin/other""#,
        "0.0.1",
    );
    assert!(place.install(&place.path()).status.success());
    let installed = place.installed();
    assert_eq!(installed, ["ast", "asterion", "asterion-start", "other"]);
}

/// Makes a folder `tools` beside the release in `$1`, with what the script needs but `curl`, and a `wget`
/// that knows only what the script asks of it.
const WITHOUT_CURL: &str = r#"
set -eu
mkdir "$1/../tools"
cd "$1/../tools"
for tool in sh uname mkdir mktemp grep sha256sum tar gzip mv rm readlink tail; do
    ln -s "$(command -v "$tool")" "$tool"
done
printf '#!/bin/sh\n[ "$1" = -O ] && exec %s "${3#file://}" "$2"\n' "$(command -v cp)" >wget
chmod +x wget
"#;

// [ARC-30]
#[test]
fn the_script_takes_wget_where_there_is_no_curl_and_says_what_is_missing() {
    let place = Place::new("install_wget");
    place.shell(WITHOUT_CURL, "");
    let tools = place.0.join("tools");
    let path = tools.to_str().unwrap();
    let output = place.install(path);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(place.installed(), ["ast", "asterion", "asterion-start"]);

    for (tool, message) in [
        ("tar", "`tar` is needed"),
        ("wget", "`curl` or `wget` is needed"),
    ] {
        fs::remove_file(tools.join(tool)).unwrap();
        let output = place.install(path);
        let text = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1));
        assert!(text.contains(message), "{text}");
    }
}

// [ARC-30]
#[test]
fn the_readme_of_the_extension_leads_to_addresses() {
    // The tool that packs it refuses links to other files of the repository, and a release ended there.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let readme = folder::read(&root.join("editors/vscode/README.md"));
    let readme = String::from_utf8(readme).unwrap();
    let links: Vec<&str> = readme.split("](").skip(1).collect();
    assert!(!links.is_empty());
    for link in links {
        let (address, _) = link.split_once(')').unwrap();
        assert!(address.starts_with("https://"), "{address}");
    }
}

// [ARC-30]
#[test]
fn the_extension_has_the_version_of_the_release() {
    // VS Code keeps the old one if the number of the new one is the same.
    let extension = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../editors/vscode");
    let version = concat!("\"version\": \"", env!("CARGO_PKG_VERSION"), "\"");
    for (file, count) in [("package.json", 1), ("package-lock.json", 2)] {
        let text = String::from_utf8(folder::read(&extension.join(file))).unwrap();
        let lines = text.lines().filter(|line| line.contains("\"version\": "));
        assert!(
            lines.take(count).all(|line| line.contains(version)),
            "{file}"
        );
    }
}

// [ARC-30]
#[test]
fn every_action_of_a_workflow_is_named_by_its_commit() {
    // A tag can lead to other code tomorrow.
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.github/workflows");
    for entry in fs::read_dir(folder).unwrap() {
        let text = String::from_utf8(folder::read(&entry.unwrap().path())).unwrap();
        for line in text.lines() {
            let Some((_, action)) = line.split_once("uses: ") else {
                continue;
            };
            let commit = action.split_once('@').map(|(_, commit)| commit);
            let commit = commit.and_then(|commit| commit.split_once(" # v"));
            let is_commit =
                |text: &str| text.len() == 40 && text.chars().all(|c| c.is_ascii_hexdigit());
            assert!(
                action.starts_with("./") || commit.is_some_and(|(commit, _)| is_commit(commit)),
                "{line}"
            );
        }
    }
}

// [ARC-30]
#[test]
fn packages_of_npm_run_in_no_job_that_has_the_programs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let text = |name: &str| String::from_utf8(folder::read(&root.join(name))).unwrap();
    let workflow = text(".github/workflows/release.yml");
    let (_, jobs) = workflow.split_once("\njobs:\n").unwrap();
    // The name of a job has two spaces in front of it, and what is in it has more.
    let mut names = Vec::new();
    let mut runs_npm = Vec::new();
    for line in jobs.lines().filter(|line| !line.trim().starts_with('#')) {
        if let Some(name) = line
            .strip_prefix("  ")
            .filter(|name| !name.starts_with(' '))
        {
            names.push(name.to_owned());
        }
        if line.contains("npm") || line.contains("dist-extension\n") || line.contains("setup-node")
        {
            runs_npm.push(names.last().unwrap().clone());
        }
        if line.contains("programs-*") {
            assert!(!runs_npm.contains(names.last().unwrap()), "{line}");
        }
    }
    assert_eq!(runs_npm, ["extension:"]);
    let recipes = text("justfile");
    let (_, archives) = recipes.split_once("\ndist-archives:\n").unwrap();
    let (archives, _) = archives.split_once("\n\n").unwrap();
    assert!(!archives.contains("npm") && !archives.contains("vsce"));
}
