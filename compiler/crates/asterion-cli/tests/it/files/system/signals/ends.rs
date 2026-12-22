//! How a native program ends besides coming to its end.
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::process::Command;

use super::inspect::built;

// [EXP-48]
#[test]
fn a_crash_does_not_write_the_reserved_memory() {
    let source = r#"import std/async with Async
import std/files with FileError, Files

fn main() -> Unit does Async, Console, Files, Fail[FileError] {
  async.scope(fn(scope) {
    scope.start { print("") }
    print_line(Files.read_text("/proc/self/smaps"))
  })
}
"#;
    let output = Command::new(built("ends_reserved", source))
        .output()
        .unwrap();
    let maps = String::from_utf8(output.stdout).unwrap();
    // The kibibytes that the system would write after a crash: `dd` means that it leaves them out.
    let (mut size, mut written) = (0, 0);
    for line in maps.lines() {
        if let Some(rest) = line.strip_prefix("Size:") {
            size = rest.trim().trim_end_matches(" kB").parse::<u64>().unwrap();
        }
        if let Some(flags) = line.strip_prefix("VmFlags:")
            && !flags.split_whitespace().any(|flag| flag == "dd")
        {
            written += size;
        }
    }
    assert!(written > 0, "{maps}");
    assert!(
        written < 256 << 10,
        "{written} kB are written after a crash"
    );
}
