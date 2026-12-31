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
    let main = "import std/system/files (FileError, Files)

fn main() -> Unit does Console, Files, Fail[FileError] {
  files.write_text(\"run.sh\", \"echo b\")?
  files.write_text(\"link\", \"through a link\")?
  files.write_text(\"into/link\", \"new\")?
  files.write_text(\"/dev/null\", \"gone\")?
  files.copy(\"run.sh\", \"page.html\")?
  print_line(files.list(\".\")?.join(\" \"))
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

// [PRG-113], [PRG-53]
#[test]
fn a_name_that_is_not_utf8_is_a_path_as_every_other_one() {
    let main = "import std/system/files (FileError, Files)
import std/encoding\nimport std/encoding/json
import std/system/paths

fn main() -> Unit does Console, Files, Fail[FileError] {
  for entry in files.walk(\"lossy\")? { print_line(paths.shown(entry.path)) }
  let [name] = files.find(\"lossy/*.txt\")? else { return }
  print_line(files.read_text(name)?)
  print_line(files.read_text(\"${name}x\").map_err(fn(error) error.display()).debug())
  // The path survives a file with a list of paths.
  files.write_text(\"list\", json.encode([name]))?
  let saved: Result[Array[String], encoding.DecodeError] = json.decode(files.read_text(\"list\")?)
  print_line((saved == Ok([name])).debug())
  files.copy_folder(\"lossy\", \"copy\")?
  Files.move(name, paths.with_extension(name, \"md\"))?
  Files.remove_all(\"lossy/in\")?
  print_line(files.open(\"a\\u{0}2fb\", Read).is_err().debug())
}
";
    let (ran, place) = run("lossy_names", main, |place| {
        folder::create(&place.join("lossy/in"));
        let name = OsStr::from_bytes(b"bad\xff.txt");
        folder::write(&place.join("lossy/in").join(name), "a");
        folder::write(&place.join("lossy").join(name), "content");
    });
    assert_eq!(ran.errors, "");
    let missing = "cannot open `lossy/bad\\\\xff.txtx`: it does not exist";
    let expected = format!(
        "lossy/bad\\xff.txt\nlossy/in\nlossy/in/bad\\xff.txt\ncontent\nErr(\"{missing}\")\ntrue\ntrue\n"
    );
    assert_eq!(ran.output, expected);
    let name = |bytes| OsStr::from_bytes(bytes).to_owned();
    assert_eq!(
        folder::read(&place.join("copy").join(name(b"bad\xff.txt"))),
        b"content"
    );
    assert_eq!(
        folder::read(&place.join("lossy").join(name(b"bad\xff.md"))),
        b"content"
    );
}

// [PRG-53]
#[test]
fn a_folder_that_is_closed_is_an_error_in_the_middle_of_the_walk() {
    let main = "import std/system/files (FileError, Files)

fn main() -> Unit does Console, Files, Fail[FileError] {
  for found in files.walk_results(\"sample\", leave_out: [\".git\"]) {
    match found {
      Ok(entry) => print_line(entry.path)
      Err(error) => print_line(error)
    }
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
        "cannot list `sample/closed`: there is no permission"
    };
    let expected = format!("sample/a\nsample/a/1\nsample/closed\n{inside}\nsample/z\nsample/z/1\n");
    assert_eq!(ran.output, expected);
}

// [EXP-61], [PRG-112]
#[test]
fn nothing_stays_open_after_a_loop_through_a_stream() {
    let main = "import std/system/files (FileError, Files)

fn open_now() -> usize does Files, Fail[FileError] { files.list(\"/proc/self/fd\")?.len() }

fn first(path: String) -> Option[String] does Files, Fail[FileError] {
  for line in files.lines(path)? { return Some(line) }
  None
}

fn main() -> Unit does Console, Files, Fail[FileError] {
  let before = open_now()?
  let lines = files.lines(\"list\")
  for line in lines? {
    print_line(\"${line} ${open_now()? - before}\")
    break
  }
  let after_break = open_now()?
  let _ = first(\"list\")?
  let after_return = open_now()?
  let failed = attempt { for line in files.lines(\"list\")? { let _ = files.read_text(line)? } }
  let after_failure = open_now()?
  let (walk, watch) = (files.walk(\".\"), files.watch(\".\"))
  let Some((_, rest)) = walk.next()? else { panic(\"there is a file\") }
  let while_open = open_now()?
  rest.close()?
  watch.close()?
  let closed = open_now()?
  let counts = [after_break, after_return, after_failure, while_open, closed]
  print_line(counts.map(fn(count) count - before).debug())
  // The stream is used after this, and begins again.
  print_line(lines.take(9).to_array()?.map(fn(lines) lines.len()).debug())
  print_line(failed.is_err().debug())
}
";
    let (ran, _) = run("closed_streams", main, |place| {
        folder::create(&place.join("in"));
        folder::write(&place.join("in/a"), "");
        folder::write(&place.join("list"), "none\nx\n");
    });
    assert_eq!(ran.errors, "");
    assert_eq!(ran.output, "none 1\n[0, 0, 0, 2, 0]\nSome(2)\ntrue\n");
}

/// Arrays share the free room behind them. What somebody else put there would live as long as the old array, and a file
/// would stay open for as long (decision 0121).
// [PRG-13], [EXP-07]
#[test]
fn a_file_in_a_longer_array_is_closed_although_the_old_array_lives_on() {
    let main = "import std/system/files (FileError, FileMode, Files, OpenFile)

type Named[T] = { name: String, inside: Option[T] }

fn open_now() -> usize does Files, Fail[FileError] { files.list(\"/proc/self/fd\")?.len() }

fn opened() -> OpenFile does Files, Fail[FileError] { Files.open_file(\"list\", FileMode.Read)? }

fn grown[T](first: T, second: T, third: T) -> Array[T] {
  let mut all = [first]
  all = all.push(second)
  all.push(third)
}

fn longer[T](items: Array[T], more: T) -> usize { items.push(more).len() }

fn named[T](items: Array[Named[T]], more: T) -> usize {
  items.push(Named { name: \"n\", inside: Some(more) }).len()
}

fn main() -> Unit does Console, Files, Fail[FileError] {
  let before = open_now()?
  let files = grown(opened()?, opened()?, opened()?)
  let plain = files.push(opened()?).len()
  print_line(\"plain ${plain} ${open_now()? - before}\")
  print_line(\"generic ${longer(files, opened()?)} ${open_now()? - before}\")
  let many = files.concat([opened()?, opened()?]).len()
  print_line(\"many ${many} ${open_now()? - before}\")
  let nothing: Option[OpenFile] = None
  let row = fn() Named { name: \"a\", inside: nothing }
  let rows = grown(row(), row(), row())
  print_line(\"in a record ${named(rows, opened()?)} ${open_now()? - before}\")
  let closures = grown(fn() 1, fn() 2, fn() 3)
  let last = opened()?
  let kept = fn() if true { 4 } else { let _ = last; 5 }
  let sum = closures.push(kept).map(fn(each) each()).sum()
  print_line(\"in a closure ${sum}\")
  print_line(\"${files.len()} ${rows.len()} ${closures.len()}\")
}
";
    let (ran, _) = run("closed_behind", main, |place| {
        folder::write(&place.join("list"), "x\n");
    });
    assert_eq!(ran.errors, "");
    assert_eq!(
        ran.output,
        "plain 4 3\ngeneric 4 3\nmany 5 3\nin a record 4 3\nin a closure 10\n3 3 3\n"
    );
}

// [PRG-13]
#[test]
fn a_folder_moves_to_another_disk_with_its_dates_and_permissions() {
    // The folder of Linux for shared memory is a disk of its own nearly everywhere. Where it is
    // not, this is a move on one disk, with the same result.
    let other = Path::new("/dev/shm").join(format!("asterion-move-{}", process::id()));
    let main = format!(
        "import std/system/files (FileError, Files)

fn main() -> Unit does Console, Files, Fail[FileError] {{
  let old = Files.info(\"album/a.sh\")?
  Files.set_permissions(\"album/a.sh\", 0o755)?
  Files.move(\"album\", \"{other}\")?
  let new = Files.info(\"{other}/a.sh\")?
  print_line((new.changed == old.changed && new.size == old.size).debug())
  print_line((Files.info(\"{other}/a.sh\")?.permissions == 0o755).debug())
  print_line(files.exists(\"album\")?.debug())
  if let Err(error) = Files.move(\"{other}\", \"none/album\") {{ print_line(error) }}
  Files.move(\"{other}/a.sh\", \"b.sh\")?
  print_line(files.read_text(\"b.sh\")?)
  Files.remove_all(\"{other}\")?
}}
",
        other = other.display()
    );
    let (ran, _) = run("other_disk", &main, |place| {
        folder::create(&place.join("album"));
        folder::write(&place.join("album/a.sh"), "echo a");
    });
    assert_eq!(ran.errors, "");
    let expected = format!(
        "true\ntrue\nfalse\ncannot move `{other}` to `none/album`: the folder for it does not exist\necho a\n",
        other = other.display()
    );
    assert_eq!(ran.output, expected);
}

// [PRG-13]
#[test]
fn what_the_system_makes_up_and_pipes_are_read_as_files_are() {
    let main = "import std/system/files (FileError, Files)

fn main() -> Unit does Console, Files, Fail[FileError] {
  print_line(files.read_text(\"/proc/self/status\")?.contains(\"VmPeak\").debug())
  print(files.read_text(\"/dev/stdin\")?)
  files.write_text(\"/dev/stderr\", \"end\")?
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
    let main = "import std/system/console

import std/time (Clock, TimeError)

fn main() -> Unit does Console, Clock, Fail[TimeError] {
  Console.write_error(\"\\r40%\")
  Console.write_error(\"\\r80%\")
  console.print_error(\"\")
  print_line(\"${Clock.zone()?} ${Console.terminal(Output).is_some()}\")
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
    // As for every other program of the system.
    assert_eq!(run("").output, "UTC false\n");
    let unknown = run("CET-1CEST");
    assert_eq!(unknown.code, Some(1));
    let expected = "error: `CET-1CEST` is not a time zone such as `Europe/Stockholm`\n";
    assert!(unknown.errors.ends_with(expected), "{}", unknown.errors);
}

// [PRG-33], [PRG-11]
#[test]
fn text_without_a_line_end_reaches_the_standard_error_of_javascript() {
    let main = "import std/system/console

fn main() -> Unit does Console {
  Console.write_error(\"40%\")
  console.print_error(\" done\")
  Console.write_error(\"end\")
  print_line(Console.terminal(Errors).is_some())
}
";
    let folder = commands::package("progress_js", main);
    let ran = commands::asterion(&["run", "--target", "browser"], &folder);
    assert_eq!(ran.errors, "40% done\nend");
    assert_eq!(ran.output, "false\n");
}

// [PRG-13], [PRG-53], [PRG-110], [PRG-111], [PRG-112]
#[test]
fn files_in_memory_do_what_files_on_a_disk_do() {
    for (name, main, lines) in [
        ("same_files", include_str!("disk/same.ast"), 506),
        ("same_folders", include_str!("disk/same_folders.ast"), 215),
    ] {
        let folder = commands::package(name, main);
        let executable = commands::built(&folder, name);
        let ran = run_with_umask(&executable, &folder.join("place"), "022");
        assert_eq!(ran.errors, "", "{name}");
        assert_eq!(ran.output, format!("{lines} {lines}\n"), "{name}");
    }
}

// [PRG-13], [PRG-110]
#[test]
fn files_in_memory_have_the_same_edges_as_files_on_a_disk() {
    let folder = commands::package("same_edges", include_str!("disk/edges.ast"));
    let executable = commands::built(&folder, "same_edges");
    let ran = run_with_umask(&executable, &folder.join("place"), "022");
    assert_eq!(
        (ran.errors, ran.output),
        (String::new(), "72 72\n".to_owned())
    );
}

// [PRG-12], [PRG-53], [PRG-60], [PRG-110], [PRG-112]
#[test]
fn closed_folders_other_folders_and_odd_variables_are_what_the_library_says() {
    let folder = commands::package("odd_places", include_str!("disk/odd.ast"));
    let executable = commands::built(&folder, "odd_places");
    let place = folder.join("place");
    folder::create(&place);
    let mut command = Command::new(executable);
    command.current_dir(&place).env("TMPDIR", &place);
    for (name, value) in [("ODD~", "last"), ("ODD\u{e9}", "é"), ("ODDA", "")] {
        command.env(name, value);
    }
    command.env(OsStr::from_bytes(b"ODD\xe9"), OsStr::from_bytes(b"\xff"));
    let ran = commands::outcome(&command.output().unwrap());
    assert_eq!(ran.errors, "");
    assert_eq!(ran.output, include_str!("disk/odd.txt"));
}

/// Runs a program in an empty folder with this umask.
fn run_with_umask(executable: &Path, place: &Path, umask: &str) -> Outcome {
    folder::create(place);
    let script = format!("umask {umask}; exec \"$0\"");
    let mut command = Command::new("sh");
    let command = command.args(["-c", &script]).arg(executable);
    commands::outcome(&command.current_dir(place).output().unwrap())
}

/// What `disk/permissions.ast` writes with this umask.
fn made(umask: u32) -> String {
    let left = |permissions: u32| format!("{:03o}", permissions & !umask);
    let mut made = include_str!("disk/permissions.txt")
        .replace("FILE", &left(0o666))
        .replace("FOLDER", &left(0o777));
    for permissions in [0o644, 0o755, 0o640] {
        made = made.replace(&format!("COPY{permissions:o}"), &left(permissions));
    }
    made
}

// [PRG-13], [PRG-53]
#[test]
fn new_files_have_the_usual_permissions_and_private_ones_are_for_their_user() {
    let main = include_str!("disk/permissions.ast");
    let folder = commands::package("new_files", main);
    let executable = commands::built(&folder, "new_files");
    let in_memory = made(0o022);
    for umask in ["022", "027", "077", "000"] {
        let ran = run_with_umask(&executable, &folder.join(umask), umask);
        assert_eq!(ran.errors, "", "{umask}");
        let on_disk = made(u32::from_str_radix(umask, 8).unwrap());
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
