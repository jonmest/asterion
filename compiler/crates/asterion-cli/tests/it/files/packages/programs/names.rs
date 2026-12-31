//! Packages whose modules, effects, and types have the same names.

use crate::files::packages::helpers::{self, manifest};
use crate::program;

const PAPER: &str = "pub type Entry = { line: String }

pub effect Log[T] {
  fn write(entry: T, times: i32) -> i32
}

pub fn note(count: i32) -> i32 does Log[Entry] {
  if count == 0 { 0 } else { Log.write(Entry { line: \"${count}\" }, 2) + note(count - 1) }
}
";

const STONE: &str = "pub type Entry = { depth: i32, width: i32 }

pub effect Log[T] {
  fn first() -> i32
  fn write(entry: T) -> String
}

pub fn note(count: i32) -> String does Log[Entry] {
  if count == 0 { return \"${Log.first()}\" }
  \"${note(count - 1)} ${Log.write(Entry { depth: count, width: 1 })}\"
}
";

const MAIN: &str = "import paper/log as paper
import stone/log as stone

fn both(count: i32) -> String does paper.Log[paper.Entry], stone.Log[stone.Entry] {
  if count == 0 { return \"\" }
  \"${paper.note(count)}: ${stone.note(count)}\\n${both(count - 1)}\"
}

fn main() {
  let text = handle {
    handle both(2) {
      paper.Log.write(entry, times) => resume(entry.line.byte_len().to_i32() * times)
    }
  } {
    stone.Log.first() => resume(7)
    stone.Log.write(entry) => resume(\"${entry.depth + entry.width}\")
  }
  print(text)
}
";

// [PKG-05], [EFF-07]
#[test]
fn an_effect_of_one_package_is_not_that_of_another_one_with_its_module_and_name() {
    let folder = helpers::folder_with(
        "packages_same_names",
        &[
            ("app/asterion.toml", &manifest("app", &["paper", "stone"])),
            ("app/src/main.ast", MAIN),
            ("paper/asterion.toml", &manifest("paper", &[])),
            ("paper/src/log.ast", PAPER),
            ("stone/asterion.toml", &manifest("stone", &[])),
            ("stone/src/log.ast", STONE),
        ],
    );
    let app = folder.join("app");
    for target in ["native", "browser"] {
        let output = program::asterion(&["run", "--target", target, app.to_str().unwrap()]);
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "", "{target}");
        let printed = String::from_utf8(output.stdout).unwrap();
        assert_eq!(printed, "4: 7 2 3\n2: 7 2\n", "{target}");
    }
}
