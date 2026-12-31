//! What a debugger and a profile show of a program in which the compiler leaves out what nobody reads (ARC-11, PRG-57,
//! PRG-76). A debugger shows it all the same. A profile names each function that still makes something. Needs the runtime
//! library next to `asterion`: `just runtime`.

use std::process::Command;

use crate::files::folder;
use crate::files::system::signals::{debugger, inspect};

/// `passed` hands on an order that no function reads, and `block` runs code that only reads what it captured.
const SHOP: &str = "type Order = { id: i32, name: String }

effect Count { fn add(n: i32) -> Unit }

fn block[E](body: fn() -> Unit does (Count, E)) -> Unit does Count, E {
  Count.add(1)
  body()
}

fn passed(times: i32, unread: Order) -> i32 {
  if times > 0 { return passed(times - 1, unread) }
  times + 7
}

fn counted(order: Order, limit: i32) -> i32 {
  let mut sum = 0
  handle {
    block {
      let twice = order.id * limit
      Count.add(twice)
    }
  } {
    Count.add(n) => {
      sum += n
      resume(())
    }
  }
  sum
}

";

// [PRG-76], [ARC-11]
#[test]
fn a_debugger_shows_what_nobody_reads() {
    if !debugger::has("gdb") {
        return;
    }
    let shop = folder::empty("left_out_debugged");
    let main = "fn main() {\n  let order = Order { id: 4, name: \"tea\" }\n  print_line(\"${passed(2, order)} ${counted(order, 5)}\")\n}\n";
    folder::write(&shop.join("src/main.ast"), &format!("{SHOP}{main}"));
    let path = debugger::only("left_out_gdb", &["gdb"]);
    let commands = [
        "break main.ast:12",
        "break main.ast:20",
        "run",
        "info args",
        "bt",
        "continue",
        "info locals",
        "bt",
        "delete",
        "continue",
    ];
    let printed = debugger::debug(&path, &[shop.to_str().unwrap()], &commands);
    debugger::assert_in_order(
        &printed,
        &[
            "unread = Order { id: 4, name: \"tea\" }\n",
            "times = 0\n",
            "#0  passed (unread=Order { id: 4, name: \"tea\" }, times=0)",
            "main ()",
            "twice = 20\n",
            "block",
            "counted",
            "7 21\n",
        ],
    );
}

/// The two steps are one loop in every other program (decision 0124). Here, the first one runs to its end before the
/// second one begins.
// [PRG-76], [ARC-11]
#[test]
fn a_debugger_stops_in_each_step_of_a_chain() {
    if !debugger::has("gdb") {
        return;
    }
    let chain = folder::empty("left_out_chain");
    let main = "fn main() {
  let numbers = [5, 6]
  let sum = numbers
    .map(fn(n) {
      let third = n * 3
      third + 1
    })
    .filter(fn(n) {
      let half = n / 2
      half * 2 == n
    })
    .sum()
  print_line(\"${sum}\")
}
";
    folder::write(&chain.join("src/main.ast"), main);
    let path = debugger::only("left_out_chain_gdb", &["gdb"]);
    let mut commands = vec!["break main.ast:6", "break main.ast:10", "run"];
    for _ in 0..4 {
        commands.extend(["info locals", "continue"]);
    }
    let printed = debugger::debug(&path, &[chain.to_str().unwrap()], &commands);
    let stops = [
        "third = 15\n",
        "third = 18\n",
        "half = 8\n",
        "half = 9\n",
        "16\n",
    ];
    debugger::assert_in_order(&printed, &stops);
}

// [PRG-57], [ARC-11]
#[test]
fn a_profile_names_what_still_makes_objects() {
    let main = r#"
fn kept(count: i32) -> Array[Order] does Count {
  let mut all: Array[Order] = []
  block {
    for id in 0..count { all = all.push(Order { id: id + passed(1, Order { id, name: "gone" }), name: "order ${id}" }) }
  }
  all
}

fn main() -> Unit does Console, Files, Inspect, Fail[InspectError], Fail[FileError] {
  let all = handle kept(200000) { Count.add(_) => resume(()) }
  files.write_bytes("memory.pb.gz", Inspect.memory_profile())?
  print_line("${all.len()} ${counted(all[3], 2)}")
}
"#;
    let imports = "import std/observe/inspect (Inspect, InspectError)\nimport std/system/files (FileError, Files)\n\n";
    let executable = inspect::built("left_out_profiled", &format!("{imports}{SHOP}{main}"));
    let folder = executable.parent().unwrap().to_owned();
    let output = Command::new(&executable)
        .current_dir(&folder)
        .env_remove("ASTERION_CHECK_OBJECTS")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "200000 21\n",
        "{errors}"
    );
    let memory = inspect::unpacked(&folder.join("memory.pb.gz"));
    for name in [
        "new Order",
        "a function in kept",
        "block",
        "kept",
        "src/main.ast",
    ] {
        assert!(memory.contains(name), "{name}");
    }
}
