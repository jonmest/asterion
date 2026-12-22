//! What commands do with a real disk and a real terminal: links, other disks, names that are not
//! UTF-8, folders that the user may not open, and the zone of the machine.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use crate::commands::{self, Outcome};
use crate::files::folder;

/// Runs a program in the folder `place` of its package, after `prepare` put something there.
fn run(name: &str, main: &str, prepare: impl FnOnce(&Path)) -> (Outcome, PathBuf) {
    let folder = commands::package(name, main);
    let executable = commands::built(&folder, name);
    let place = folder.join("place");
    folder::create(&place);
    prepare(&place);
    let output = Command::new(executable).current_dir(&place).output();
    (commands::outcome(&output.unwrap()), place)
}

// [PRG-13]
#[test]
fn saving_keeps_permissions_and_links() {
    let main = "import std/files with FileError, FileSystem, Files

fn main() -> Unit does Console, Files, FileSystem, Fail[FileError] {
  Files.save_text(\"run.sh\", \"echo b\")
  Files.save_text(\"link\", \"through a link\")
  Files.save_text(\"into/link\", \"new\")
  Files.save_text(\"/dev/null\", \"gone\")
  Files.copy(\"run.sh\", \"page.html\")
  print_line(Files.list(\".\").join(\" \"))
}
";
    let (ran, place) = run("saving_keeps", main, |place| {
        folder::create(&place.join("into"));
        folder::create(&place.join("far"));
        for (name, mode) in [("run.sh", 0o755), ("target", 0o640), ("page.html", 0o644)] {
            folder::write(&place.join(name), "old");
            folder::set_permissions(&place.join(name), mode);
        }
        folder::link("target", &place.join("link"));
        folder::link("../far/new", &place.join("into/link"));
    });
    assert_eq!(ran.errors, "");
    assert_eq!(ran.output, "far into link page.html run.sh target\n");
    let mode = |name| folder::permissions(&place.join(name));
    assert_eq!((mode("run.sh"), mode("target")), (0o755, 0o640));
    assert_eq!(mode("page.html"), 0o644);
    let text = |name| String::from_utf8(folder::read(&place.join(name))).unwrap();
    assert_eq!(text("target"), "through a link");
    assert_eq!(text("far/new"), "new");
    assert!(place.join("link").is_symlink() && place.join("into/link").is_symlink());
}

// [PRG-53]
#[test]
fn a_folder_with_a_name_that_is_not_utf8_says_so_and_can_be_removed() {
    let main = "import std/files with FileError, FileSystem, Files

fn main() -> Unit does Console, Files, FileSystem, Fail[FileError] {
  if let Err(error) = try Files.list(\"lossy\") { print_line(error) }
  if let Err(error) = try FileSystem.entries(\"lossy\") { print_line(error) }
  FileSystem.remove_all(\"lossy\")
  FileSystem.remove_all(\"link\")
  print_line(Files.list(\".\").join(\" \"))
}
";
    let (ran, _) = run("lossy_names", main, |place| {
        folder::create(&place.join("lossy/in"));
        folder::create(&place.join("kept"));
        folder::link("kept", &place.join("link"));
        let name = OsStr::from_bytes(b"bad\xff.txt");
        folder::write(&place.join("lossy/in").join(name), "a");
        folder::write(&place.join("lossy").join(name), "a");
    });
    let says = "`lossy`: a name in it is not UTF-8: `bad\u{fffd}.txt`\n";
    assert_eq!(ran.errors, "");
    assert_eq!(ran.output, format!("{says}{says}kept\n"));
}

// [PRG-53]
#[test]
fn a_folder_that_is_closed_is_an_error_in_the_middle_of_the_walk() {
    let main = "import std/files with FileError, FileSystem, Files

fn main() -> Unit does Console, Files, FileSystem {
  with found = FileSystem.each(\"sample\", leave_out: Some([\".git\"]))
  match found {
    Ok(entry) => print_line(entry.path)
    Err(error) => print_line(error)
  }
}
";
    let (ran, place) = run("closed_folder", main, |place| {
        for name in ["a", "closed", "z", ".git"] {
            folder::create(&place.join("sample").join(name));
            folder::write(&place.join("sample").join(name).join("1"), "");
        }
        folder::set_permissions(&place.join("sample/closed"), 0);
    });
    let is_root = folder::can_be_listed(&place.join("sample/closed"));
    folder::set_permissions(&place.join("sample/closed"), 0o700);
    assert_eq!(ran.errors, "");
    let inside = if is_root {
        "sample/closed/1"
    } else {
        "there is no permission to use `sample/closed`"
    };
    let expected = format!("sample/a\nsample/a/1\nsample/closed\n{inside}\nsample/z\nsample/z/1\n");
    assert_eq!(ran.output, expected);
}

// [PRG-13]
#[test]
fn a_folder_moves_to_another_disk_with_its_dates_and_permissions() {
    // The folder of Linux for shared memory is a disk of its own nearly everywhere. Where it is
    // not, this is a move on one disk, with the same result.
    let other = Path::new("/dev/shm").join(format!("asterion-move-{}", process::id()));
    let main = format!(
        "import std/files with FileError, FileSystem, Files

fn main() -> Unit does Console, Files, FileSystem, Fail[FileError] {{
  let old = Files.info(\"album/a.sh\")
  FileSystem.set_permissions(\"album/a.sh\", 0o755)
  Files.move(\"album\", \"{other}\")
  print_line((Files.info(\"{other}/a.sh\") == old).debug())
  print_line((FileSystem.permissions(\"{other}/a.sh\") == 0o755).debug())
  print_line(Files.exists(\"album\").debug())
  if let Err(error) = try Files.move(\"{other}\", \"none/album\") {{ print_line(error) }}
  Files.move(\"{other}/a.sh\", \"b.sh\")
  print_line(Files.read_text(\"b.sh\"))
  FileSystem.remove_all(\"{other}\")
}}
",
        other = other.display()
    );
    let (ran, _) = run("other_disk", &main, |place| {
        folder::create(&place.join("album"));
        folder::write(&place.join("album/a.sh"), "echo a");
    });
    assert_eq!(ran.errors, "");
    let expected = "true\ntrue\nfalse\n`none/album` does not exist\necho a\n";
    assert_eq!(ran.output, expected);
}

// [PRG-13]
#[test]
fn what_the_system_makes_up_and_pipes_are_read_as_files_are() {
    let main = "import std/files with FileError, Files

fn main() -> Unit does Console, Files, Fail[FileError] {
  print_line(Files.read_text(\"/proc/self/status\").contains(\"VmPeak\").debug())
  print(Files.read_text(\"/dev/stdin\"))
  Files.save_text(\"/dev/stderr\", \"end\")
}
";
    let folder = commands::package("pipes", main);
    let executable = commands::built(&folder, "pipes");
    let script = "printf 'one\\ntwo\\n' | \"$0\" | cat";
    let output = Command::new("sh")
        .args(["-c", script])
        .arg(executable)
        .output()
        .unwrap();
    let ran = commands::outcome(&output);
    assert_eq!(ran.errors, "end");
    assert_eq!(ran.output, "true\none\ntwo\n");
}

// [PRG-12], [PRG-33], [PRG-11]
#[test]
fn a_command_knows_its_zone_and_writes_its_progress_in_one_place() {
    let main = "import std/console with StandardError
import std/env with Env
import std/zone with ZoneError

fn main() -> Unit does Console, StandardError, Env, Fail[ZoneError] {
  StandardError.print(\"\\r40%\")
  StandardError.print(\"\\r80%\")
  StandardError.print_line(\"\")
  print_line(\"${Env.zone()} ${Console.is_terminal()}\")
}
";
    let folder = commands::package("zone_and_progress", main);
    let executable = commands::built(&folder, "zone_and_progress");
    let run = |zone: &str| {
        let output = Command::new(&executable).env("TZ", zone).output();
        commands::outcome(&output.unwrap())
    };
    let here = run(":Asia/Tokyo");
    assert_eq!(here.errors, "\r40%\r80%\n");
    assert_eq!(here.output, "Asia/Tokyo false\n");
    let unknown = run("CET-1CEST");
    assert_eq!(unknown.code, Some(1));
    let expected = "error: `CET-1CEST` is not a time zone such as `Europe/Stockholm`\n";
    assert!(unknown.errors.ends_with(expected), "{}", unknown.errors);
}

// [PRG-33], [PRG-11]
#[test]
fn text_without_a_line_end_reaches_the_standard_error_of_javascript() {
    let main = "import std/console with StandardError

fn main() -> Unit does Console, StandardError {
  StandardError.print(\"40%\")
  StandardError.print_line(\" done\")
  StandardError.print(\"end\")
  print_line(Console.is_terminal().debug())
}
";
    let folder = commands::package("progress_js", main);
    let ran = commands::asterion(&["run", "--target", "browser"], &folder);
    assert_eq!(ran.errors, "40% done\nend");
    assert_eq!(ran.output, "false\n");
}

// [PRG-13], [PRG-53]
#[test]
fn files_in_memory_do_what_files_on_a_disk_do() {
    let (ran, _) = run("same_files", include_str!("disk/same.ast"), |_| {});
    assert_eq!(ran.errors, "");
    assert_eq!(ran.output, "91 91\n");
}

/// Runs a program in an empty folder with this umask.
fn run_with_umask(executable: &Path, place: &Path, umask: &str) -> Outcome {
    folder::create(place);
    let script = format!("umask {umask}; exec \"$0\"");
    let mut command = Command::new("sh");
    let command = command.args(["-c", &script]).arg(executable);
    commands::outcome(&command.current_dir(place).output().unwrap())
}

/// What `disk/permissions.ast` writes where new files and folders have these permissions.
fn made(file: &str, folder: &str) -> String {
    include_str!("disk/permissions.txt")
        .replace("FILE", file)
        .replace("FOLDER", folder)
}

// [PRG-13], [PRG-53]
#[test]
fn new_files_have_the_usual_permissions_and_private_ones_are_for_their_user() {
    let main = include_str!("disk/permissions.ast");
    let folder = commands::package("new_files", main);
    let executable = commands::built(&folder, "new_files");
    let in_memory = made("644", "755");
    for (umask, file, folder_mode) in [
        ("022", "644", "755"),
        ("027", "640", "750"),
        ("077", "600", "700"),
        ("000", "666", "777"),
    ] {
        let ran = run_with_umask(&executable, &folder.join(umask), umask);
        assert_eq!(ran.errors, "", "{umask}");
        let on_disk = made(file, folder_mode);
        let expected = format!("{on_disk}in memory\n{in_memory}");
        assert_eq!(ran.output, expected, "{umask}");
    }
}

// [PRG-13]
#[test]
fn nobody_else_reads_a_file_before_it_is_at_its_path() {
    let main = include_str!("disk/unfinished.ast");
    let folder = commands::package("unfinished", main);
    let executable = commands::built(&folder, "unfinished");
    let ran = run_with_umask(&executable, &folder.join("place"), "022");
    assert_eq!(ran.errors, "");
    let expected = "new: [true] 644
new, private: [true] 600
in place of a private one: [true] 600
in place of an open one: [true] 644
private, in place of an open one: [true] 600
";
    assert_eq!(ran.output, expected);
}
