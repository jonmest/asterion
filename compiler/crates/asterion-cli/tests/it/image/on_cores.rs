//! `asterion build` with one processor and with all that there are.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;

use crate::files::folder;

/// The text of a file.
fn text(path: &Path) -> String {
    String::from_utf8(folder::read(path)).unwrap()
}

/// The number of the first processor that this process may use.
fn first_core() -> String {
    let status = text(Path::new("/proc/self/status"));
    let mut lines = status.lines();
    let list = lines.find_map(|line| line.strip_prefix("Cpus_allowed_list:"));
    let first = list.unwrap().trim().split([',', '-']).next();
    first.unwrap().to_owned()
}

/// Builds the program in `folder` with this command, and gives back its executable and its record.
fn built(mut command: Command, folder: &Path) -> (Vec<u8>, String) {
    // The program is not started, so any start program will do. The one with Kafka is not everywhere.
    let start = Path::new(env!("CARGO_BIN_EXE_asterion")).with_file_name("asterion-start");
    let command = command.arg("build").arg(folder);
    let output = command.env("ASTERION_RUNTIME", start).output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    let dist = folder.join("dist");
    let record = text(&dist.join("build.json"));
    let name = folder.file_name().unwrap();
    let program = folder::read(&dist.join(name));
    fs::remove_dir_all(dist).unwrap();
    (program, record)
}

/// Builds the package `member` in an example.
fn is_the_same_on_all_cores(example: &str, member: &str) {
    let all = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let folder = |cores: &str| {
        let folder = folder::empty(&format!("on_{cores}_{example}")).join(example);
        folder::copy(&all.join(example), &folder);
        folder.join(member)
    };
    let asterion = env!("CARGO_BIN_EXE_asterion");
    let mut on_one = Command::new("taskset");
    on_one.args(["--cpu-list", &first_core(), asterion]);
    let (one, many) = thread::scope(|scope| {
        let one = scope.spawn(|| built(on_one, &folder("one_core")));
        let many = built(Command::new(asterion), &folder("many_cores"));
        (one.join().unwrap(), many)
    });
    assert!(one.0 == many.0, "the executables differ");
    assert_eq!(one.1, many.1);
}

// [ARC-25]
#[test]
fn a_service_is_the_same_program_with_one_processor_and_with_many() {
    is_the_same_on_all_cores("app_registry", "");
}

// [ARC-25]
#[test]
fn a_program_of_many_packages_is_the_same_with_one_processor_and_with_many() {
    is_the_same_on_all_cores("exchange", "exchange");
}

// [ARC-25]
#[test]
fn a_build_says_how_long_its_steps_take_only_if_it_is_asked() {
    let folder = folder::empty("steps_of_a_build");
    folder::write(
        &folder.join("src/main.ast"),
        "fn main() { print_line(\"hello\") }\n",
    );
    let times = |command: &mut Command| {
        let output = command.arg("build").arg(&folder).output().unwrap();
        assert!(output.status.success());
        let said = String::from_utf8(output.stderr).unwrap();
        let record = text(&folder.join("dist/build.json"));
        (
            said.lines()
                .filter(|line| line.starts_with("time: "))
                .count(),
            record,
        )
    };
    let asterion = env!("CARGO_BIN_EXE_asterion");
    let (without, record) = times(&mut Command::new(asterion));
    let (with, same) = times(Command::new(asterion).env("ASTERION_DEBUG_TIME", "1"));
    assert_eq!(without, 0);
    assert!(with > 5, "{with}");
    assert_eq!(record, same);
}
