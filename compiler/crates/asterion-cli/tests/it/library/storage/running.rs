//! Running the programs beside this file with each storage, and comparing what they print.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, process};

use super::server::Server;
use crate::files::folder;

/// A program of the folder `storage`, which is compiled once and runs with each storage.
struct Program(PathBuf);

impl Program {
    /// Compiles a copy of a file or a folder, because the result is written beside it.
    fn build(source: &str) -> Program {
        Program::build_in(source, source)
    }

    /// The same in a folder with this name, for a program that several tests build.
    fn build_in(name: &str, source: &str) -> Program {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/library/storage");
        let place = folder::empty(&format!("storage_{name}"));
        let source = from.join(source);
        let name = if source.join("asterion.toml").exists() {
            folder::create(&place.join("src"));
            for file in ["asterion.toml", "src"] {
                copy(&source.join(file), &place.join(file));
            }
            "programs"
        } else {
            copy(&source.join("main.ast"), &place.join("main.ast"));
            "main"
        };
        let path = if name == "main" {
            place.join("main.ast")
        } else {
            place.clone()
        };
        let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["build", "--target", "native"])
            .arg(path)
            .env_remove("ASTERION_RUNTIME")
            .output()
            .unwrap();
        let failure = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{failure}");
        Program(place.join("dist").join(name))
    }

    /// What it prints. `place` is where its storage is.
    fn printed(&self, place: &[&str]) -> String {
        let output = Command::new(&self.0).args(place).output().unwrap();
        let failure = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{failure}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }
}

/// Copies a file, or the files in a folder.
fn copy(from: &Path, to: &Path) {
    if from.is_dir() {
        for (name, _) in folder::entries(from) {
            copy(&from.join(&name), &to.join(&name));
        }
    } else {
        folder::write_bytes(to, &folder::read(from));
    }
}

/// The arguments for a folder of a test that nobody uses yet.
fn new_folder(name: &str) -> String {
    let folder = folder::empty(name).join("data");
    folder.to_str().unwrap().to_owned()
}

/// A real server, if there is one. `just test` prints whether there is.
struct Real {
    place: Vec<String>,
    lacks: String,
}

impl Real {
    fn find() -> Option<Real> {
        let text = |name: &str| env::var_os(name).map(|text| text.into_string().unwrap());
        let place = text("ASTERION_TEST_STORAGE");
        let line = if place.is_some() {
            "the tests with a real server for files ran"
        } else {
            "the tests with a real server for files were skipped: `ASTERION_TEST_STORAGE` has no address; \
             `just check-storage` starts servers for them"
        };
        let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join("storage-tests.txt");
        folder::write(&file, &format!("{line}\n"));
        place.map(|place| Real {
            place: place.split(' ').map(str::to_owned).collect(),
            lacks: text("ASTERION_TEST_STORAGE_LACKS").unwrap_or_default(),
        })
    }

    /// The arguments of a program that uses the server.
    fn arguments(&self) -> Vec<&str> {
        let place = self.place.iter().map(String::as_str);
        ["server"].into_iter().chain(place).collect()
    }
}

// [PRG-291], [PRG-292], [PRG-293]
#[test]
fn every_storage_does_the_same_with_everything_that_there_is() {
    let expected = include_str!("story/printed.txt");
    let story = Program::build("story");
    assert_eq!(story.printed(&["memory"]), expected);
    let folder = new_folder("storage_story_data");
    assert_eq!(story.printed(&["folder", &folder]), expected);
    if let Some(real) = Real::find() {
        assert_eq!(story.printed(&real.arguments()), expected);
    }
}

// [PRG-285]
#[test]
fn ten_programs_that_people_write_work_with_every_storage() {
    let expected = include_str!("programs/printed.txt");
    let programs = Program::build("programs");
    assert_eq!(programs.printed(&["memory"]), expected);

    // The program answers the links to its folder at a port that is free now.
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port().to_string()
    };
    let folder = new_folder("storage_programs_data");
    assert_eq!(programs.printed(&["folder", &folder, &port]), expected);
    if let Some(real) = Real::find().filter(|real| real.lacks != "conditions") {
        assert_eq!(programs.printed(&real.arguments()), expected);
    }
}

/// What `count` programs made at random say, beginning with the one of the number `first`.
fn random_programs_say(program: &Program, first: &str, count: &str, place: &[&str]) -> String {
    program.printed(&[&[first, count], place].concat())
}

/// A folder that goes with the value.
struct Passing(PathBuf);

impl Passing {
    /// It is in memory if the machine has a place for that. The programs made at random wait more than a
    /// thousand times until a file is safely on the disk, which takes minutes on a busy one, and what they
    /// compare is the same in both places. The other tests of this file use the disk.
    fn new(name: &str) -> Passing {
        let memory = Path::new("/dev/shm");
        let place = if memory.is_dir() {
            memory.join(format!("asterion-{name}-{}", process::id()))
        } else {
            folder::empty(name)
        };
        folder::create(&place);
        Passing(place)
    }
}

impl Drop for Passing {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// Compares 20 programs in a folder with memory.
fn a_folder_does_the_same(first: &str) {
    let random = Program::build_in(&format!("random_from_{first}"), "random");
    let place = Passing::new(&format!("storage_random_data_{first}"));
    let folder = place.0.join("data");
    let folder = folder.to_str().unwrap();
    let in_memory = random_programs_say(&random, first, "20", &["within", "memory"]);
    assert!(in_memory.lines().count() > 500);
    let in_folder = random_programs_say(&random, first, "20", &["within", "folder", folder]);
    assert_eq!(in_memory, in_folder);
}

// [PRG-291], [PRG-292], [PRG-293]
#[test]
fn programs_made_at_random_do_the_same_in_a_folder_1_of_2() {
    a_folder_does_the_same("1");
}

// [PRG-291], [PRG-292], [PRG-293]
#[test]
fn programs_made_at_random_do_the_same_in_a_folder_2_of_2() {
    a_folder_does_the_same("21");
}

// [PRG-291], [PRG-292], [PRG-293]
#[test]
fn programs_made_at_random_do_the_same_with_a_real_server() {
    let Some(real) = Real::find() else {
        return;
    };
    let random = Program::build("random");
    let keys = if real.lacks == "within" {
        "apart"
    } else {
        "within"
    };
    let place = real.arguments();
    assert_eq!(
        random_programs_say(&random, "1", "20", &[keys, "memory"]),
        random_programs_say(&random, "1", "20", &[&[keys], &place[..]].concat())
    );
}

// [PRG-291], [PRG-296]
#[test]
fn a_real_server_takes_our_signatures_and_refuses_what_it_has_to() {
    if let Some(real) = Real::find() {
        let expected = include_str!("checks/printed.txt");
        assert_eq!(
            Program::build("checks").printed(&real.arguments()[1..]),
            expected
        );
    }
}

// [PRG-288], [PRG-291], [PRG-294], [EFF-33]
#[test]
fn a_program_goes_on_when_a_server_breaks_off_and_says_what_it_knows_when_it_cannot() {
    let trouble = Program::build("trouble");
    Server::during(|server| {
        assert_eq!(
            trouble.printed(&[&server.url()]),
            include_str!("trouble/printed.txt")
        );

        // Reading goes on where it was, and what no other try can repair is asked once.
        // Those that look at it ask nothing twice.
        let counts = ["cut", "over", "moved", "busy", "slow"].map(|key| server.asked(key).len());
        assert_eq!(counts, [6, 1, 1, 3, 10]);
        let last = server.asked("refused").pop();
        assert_eq!(last.as_deref(), Some("DELETE refused?uploadId=u%201"));

        // Nobody else gets the token, and nobody the secret.
        let heard = server.heard();
        assert!(!heard.contains("elsewhere") && !heard.contains("a secret"));
    });
}
