//! What compiled programs do not make (ARC-11, ARC-14): objects that are opened at once, copies of a value that
//! nobody needs any more, and handlers that are looked up again.
//!
//! A test runs a program with few and with many rounds, and compares how many objects it made, and with how many
//! bytes (`ASTERION_CHECK_OBJECTS`). No test looks at a clock. The other half are programs where the same steps would
//! be wrong. Needs the runtime library next to `asterion`: `just runtime`.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::commands;
use crate::files::folder;
use crate::program;

/// How often the loop of a program runs.
const FEW: u64 = 100;
const MANY: u64 = 1_100;

/// The objects that a program made, and their bytes, and the blocks that the runtime library took for itself.
#[derive(Debug, Clone, Copy)]
pub(super) struct Made {
    pub(super) objects: u64,
    pub(super) bytes: u64,
    /// The bytes that the runtime library took for itself.
    pub(super) aside: u64,
}

/// The program `main` with these declarations before it, in a file of its own.
pub(super) fn written(name: &str, declarations: &str, main: &str) -> PathBuf {
    let file = folder::empty(&format!("waste_{name}")).join("main.ast");
    folder::write(
        &file,
        &format!("{declarations}\nfn main() {{\n{main}\n}}\n"),
    );
    file
}

/// Runs a program natively. It has to write `expected`, and every object has to be gone at its end.
pub(super) fn made(file: &Path, expected: Option<&str>) -> Made {
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", file.to_str().unwrap()])
        .env("ASTERION_CHECK_OBJECTS", "1")
        .output();
    let ran = commands::outcome(&ran.unwrap());
    assert_eq!(ran.code, Some(0), "{}{}", ran.output, ran.errors);
    if let Some(expected) = expected {
        assert_eq!(ran.output, expected);
    }
    let count = |what: &str| -> [u64; 2] {
        let line = ran.errors.lines().find_map(|line| line.strip_prefix(what));
        let line = line.unwrap_or_else(|| panic!("no count in {}", ran.errors));
        let (count, bytes) = line.split_once(", with ").unwrap();
        [count, bytes.trim_end_matches(" bytes")].map(|number| number.parse().unwrap())
    };
    let [objects, bytes] = count("objects made: ");
    let [_, aside] = count("blocks made: ");
    Made {
        objects,
        bytes,
        aside,
    }
}

/// How many objects each round of a loop makes, and how many bytes of objects and of blocks of the runtime library.
/// `main` has `ROUNDS` where the number of its rounds is.
pub(super) fn each_round(name: &str, declarations: &str, main: &str) -> Made {
    let [few, many] = [FEW, MANY].map(|rounds| {
        let main = main.replace("ROUNDS", &rounds.to_string());
        made(&written(name, declarations, &main), None)
    });
    let rounds = MANY - FEW;
    Made {
        objects: (many.objects - few.objects) / rounds,
        bytes: (many.bytes - few.bytes) / rounds,
        aside: many.aside.saturating_sub(few.aside) / rounds,
    }
}

pub(super) fn assert_makes_nothing(name: &str, declarations: &str, main: &str) {
    let made = each_round(name, declarations, main);
    assert_eq!((made.objects, made.bytes), (0, 0), "{name}");
}

/// Runs a program that has to write `expected`, on both targets.
fn assert_writes(name: &str, declarations: &str, main: &str, expected: &str) {
    let file = written(name, declarations, main);
    made(&file, Some(expected));
    let ran = commands::outcome(&program::asterion(&[
        "run",
        "--target",
        "browser",
        file.to_str().unwrap(),
    ]));
    assert_eq!(
        (ran.code, ran.output.as_str()),
        (Some(0), expected),
        "{}",
        ran.errors
    );
}

// [ARC-11]
#[test]
fn a_value_that_is_opened_at_once_is_never_made() {
    let half = "fn half(n: i64) -> Option[i64] { if n % 2 == 0 { Some(n / 2) } else { None } }
fn quarter(n: i64) -> Option[i64] { match half(n) { Some(m) => half(m), None => None } }
fn both(n: i64) -> (i64, i64) { (n + 1, n * 2) }";
    let main = "  let mut sum: i64 = 0
  for n in 0..ROUNDS {
    sum += half(n).unwrap_or(1) + quarter(n).unwrap_or(3)
    let (more, twice) = both(n)
    sum += more - twice
  }
  print_line(\"${sum}\")";
    assert_makes_nothing("opened", half, main);
}

/// Each round makes one array, of 100 numbers, at its place for good: 32 bytes for the array, and 8 for each number.
// [ARC-11], [TYP-60]
#[test]
fn an_array_whose_length_is_known_never_moves() {
    let loops = [
        ("mapped", "numbers.map(fn(n) n + round)"),
        ("counted", "(0..100).map(fn(n) n + round)"),
        ("later", "(5..=104).map(fn(n) n + round)"),
        (
            "backwards",
            "(0..200).step_by(2).reverse().map(fn(n) n + round)",
        ),
        ("repeated", "Array.repeat(round, 100)"),
    ];
    for (name, made) in loops {
        let main = format!(
            "  let numbers: Array[i64] = (0..100).to_array()
  let mut sum: i64 = 0
  for round in 0..ROUNDS {{
    let made = {made}
    sum += made[0] + made[99]
  }}
  print_line(\"${{sum}}\")"
        );
        let made = each_round(&format!("room_{name}"), "", &main);
        assert_eq!((made.objects, made.bytes), (1, 832), "{name}");
    }
}

/// The usual form of code that writes a format: a trait says how each type is written, and a function runs a block between
/// two operations. What it writes goes through all of that to one `handle`.
// [ARC-11], [EFF-08]
#[test]
fn a_block_that_a_function_runs_and_the_handlers_for_it_are_never_made() {
    let declarations = "effect Writing { fn starts() -> Unit; fn number(n: i64) -> Unit; fn ends() -> Unit }
trait Encode { fn encode(self) -> Unit does Writing }
impl Encode for i64 { fn encode(self) -> Unit does Writing { Writing.number(self) } }
type Line = { count: i64, price: i64 }
fn object[E](body: fn() -> Unit does (Writing, E)) -> Unit does Writing, E { Writing.starts(); body(); Writing.ends() }
fn field[T: Encode](value: T) -> Unit does Writing { value.encode() }
impl Encode for Line {
  fn encode(self) -> Unit does Writing {
    object { field(self.count); field(self.price); field(self.count + 1); field(self.price + 1); field(self.count + 2) }
  }
}
fn all(lines: Array[Line], rounds: i64) -> Unit does Writing {
  for _ in 0..rounds { for line in lines { line.encode() } }
}";
    let main = "  let mut sum: i64 = 0
  handle all([Line { count: 1, price: 2 }, Line { count: 3, price: 4 }], ROUNDS) {
    Writing.starts() => sum += 1
    Writing.number(n) => sum += n
    Writing.ends() => sum += 1
  }
  print_line(\"${sum}\")";
    assert_makes_nothing("blocks", declarations, main);
}

// [ARC-11]
#[test]
fn a_failure_that_is_passed_on_and_caught_in_one_function_is_never_made() {
    let declarations = "fn checked(n: i64) -> i64 does Fail[i64] { if n % 3 == 0 { Fail.raise(n) } else { n + 1 } }
fn passed_on(n: i64) -> i64 does Fail[i64] { checked(n)? + 1 }";
    let main = "  let mut sum: i64 = 0
  for n in 0..ROUNDS { sum += match (attempt { passed_on(n)? }) { Ok(value) => value, Err(value) => -value } }
  print_line(\"${sum}\")";
    assert_makes_nothing("failure", declarations, main);
}

// [ARC-11]
#[test]
fn a_record_that_changes_in_a_loop_is_never_made() {
    let declarations = "type Point = { x: i64, y: i64, name: String }";
    let main = "  let mut point = Point { x: 0, y: 0, name: \"p\" }
  for n in 0..ROUNDS { point = { ..point, x: point.x + n }; point = { ..point, y: point.y - n } }
  print_line(\"${point.x} ${point.y} ${point.name}\")";
    assert_makes_nothing("record", declarations, main);
}

// [ARC-11], [EFF-04]
#[test]
fn a_function_that_calls_what_it_gets_needs_no_object_for_it() {
    let declarations = "fn apply(step: fn(i64) -> i64, n: i64) -> i64 { step(n) }";
    let main = "  let mut sum: i64 = 0
  for n in 0..ROUNDS { sum += apply(fn(k) k + sum % 2, n) }
  print_line(\"${sum}\")";
    assert_makes_nothing("closure", declarations, main);
}

// [EXP-07], [ARC-14]
#[test]
fn a_function_changes_an_argument_that_its_caller_gives_away() {
    let declarations = "type Bag = { items: Array[i64], count: i64 }
fn added(bag: Bag, item: i64) -> Bag { { ..bag, items: bag.items.push(item), count: bag.count + 1 } }
fn twice(bag: Bag, item: i64) -> Bag { added(added(bag, item), item) }";
    let main = "  let mut bag = Bag { items: [], count: 0 }
  for n in 0..ROUNDS { bag = twice(bag, n) }
  print_line(\"${bag.count} ${bag.items.len()}\")";
    // A copy of all items in each round would be thousands of bytes. The array gets a larger place a few times.
    let made = each_round("argument", declarations, main);
    assert!(made.objects <= 2 && made.bytes < 250, "{made:?}");
}

// [ARC-14], [EXP-07]
#[test]
fn a_function_that_builds_a_record_again_lets_go_of_the_old_one() {
    let declarations = "type Tree = | Leaf | Node(Tree, i64, Tree)
type Found = { values: Array[i64], leaves: i64 }
fn long(count: i64) -> Tree { let mut tree = Leaf; for i in 0..count { tree = Node(tree, i, Leaf) }; tree }
fn visit(tree: Tree, found: Found) -> Found {
  match tree {
    Leaf => { ..found, leaves: found.leaves + 1 }
    Node(left, value, right) => {
      let one = visit(left, found)
      visit(right, { ..one, values: one.values.push(value) })
    }
  }
}";
    let main = "  let found = visit(long(ROUNDS), Found { values: [], leaves: 0 })
  print_line(\"${found.values.len()} ${found.leaves}\")";
    // A copy of the array in each call would be thousands of bytes.
    let made = each_round("built_again", declarations, main);
    assert!(made.bytes < 400, "{made:?}");
}

// [EXP-07], [ARC-14]
#[test]
fn a_fold_changes_the_array_that_goes_from_round_to_round() {
    let main = "  let all = (0..ROUNDS).fold([], fn(items: Array[i64], n: i64) items.push(n))
  print_line(\"${all.len()}\")";
    let made = each_round("fold", "", main);
    assert!(made.objects <= 1 && made.bytes < 100, "{made:?}");
}

// [EXP-07]
#[test]
fn what_somebody_else_still_has_is_never_changed() {
    let declarations = "type Bag = { items: Array[i64], count: i64 }
fn added(bag: Bag, item: i64) -> Bag { { ..bag, items: bag.items.push(item), count: bag.count + 1 } }
fn joined(left: Array[i64], right: Array[i64]) -> Array[i64] { left.push(9).concat(right) }";
    let main = "  let first = added(Bag { items: [1], count: 1 }, 2)
  let second = added(first, 3)
  let third = added(first, 4)
  print_line(\"${first.items.debug()} ${second.items.debug()} ${third.items.debug()}\")
  print_line(\"${joined(first.items, first.items).debug()} ${first.items.debug()}\")
  let mut all: Array[Bag] = []
  let mut bag = first
  for n in 0..3 { all = all.push(bag); bag = added(bag, n) }
  print_line(all.map(fn(bag) bag.items.len().debug()).join(\" \"))";
    let expected = "[1, 2] [1, 2, 3] [1, 2, 4]\n[1, 2, 9, 1, 2] [1, 2]\n2 3 4\n";
    assert_writes("shared", declarations, main, expected);
}

/// Functions without effects in their types that give something else each time.
const STEPS: &str = "fn twice[E](step: fn(i32) -> i32 does E) -> (i32, i32) does E { (step(1), step(1)) }
fn often[E](step: fn(i32) -> i32 does E, count: i32) -> i32 does E { let mut last: i32 = 0; for _ in 0..count { last = step(1) }; last }
fn unused[E](step: fn(i32) -> i32 does E) -> i32 does E { let _ = step(1); 7 }";

// [MODE-20]
#[test]
fn a_function_value_that_changes_a_variable_runs_as_often_as_it_is_called() {
    let main = "  let mut sum: i32 = 0
  let step = fn(n: i32) { sum += n; sum }
  print_line(twice(step).debug())
  print_line(\"${often(step, 5)} ${sum}\")
  print_line(\"${unused(step)} ${sum}\")
  print_line([1, 1, 1].map(fn(n: i32) { sum += n; sum }).debug())
  print_line(\"${[1, 1].fold(0, fn(all: i32, n: i32) { sum += n; all + sum })} ${sum}\")";
    let expected = "(1, 2)\n7 7\n7 8\n[9, 10, 11]\n25 13\n";
    assert_writes("changes", STEPS, main, expected);
}

// [MODE-20]
#[test]
fn a_function_value_that_reads_a_variable_sees_each_change_of_it() {
    let main = "  let mut seen: i32 = 0
  let read = fn(n: i32) seen + n
  let mut all: Array[i32] = []
  for _ in 0..3 { all = all.push(read(1)); seen += 10; all = all.push(read(1)) }
  print_line(all.debug())";
    assert_writes("reads", "", main, "[1, 11, 11, 21, 21, 31]\n");
}

/// A function of a trait that an implementation does not write itself gives back a value of a type that the
/// implementation chooses. Where the generic function that calls it comes to its call, the value that nobody reads is
/// still let go of.
// [ARC-11], [ARC-14], [TYP-34]
#[test]
fn an_object_that_a_trait_gives_back_is_dropped_where_the_function_is_inlined() {
    let declarations = "trait Pick {
  type Out
  fn extra(self) -> Self.Out
  fn pick(self, other: Self.Out) -> Self.Out { other }
}

impl Pick for i32 {
  type Out = String
  fn extra(self) -> String { \"x${self}\" }
}

fn through[T: Pick](items: Array[T]) -> i32 {
  let mut count = 0
  for item in items {
    let extra = Pick.extra(item)
    let _ = Pick.pick(item, extra)
    count += 1
  }
  count
}";
    let main = "  print_line(\"${through([1, 2])}\")";
    assert_writes("pick", declarations, main, "2\n");
}

/// A function of a trait with a type parameter of its own gives a value of that type back. Where a generic function
/// that calls it comes to its call, the object that nobody reads is still let go of.
// [ARC-11], [ARC-14], [TYP-34]
#[test]
fn an_object_that_a_generic_trait_function_gives_back_is_dropped_where_it_is_inlined() {
    let declarations = "trait Pick {
  fn pick[U](self, value: U) -> U { value }
}

impl Pick for i32 {}

fn through[T: Pick + Display](items: Array[T]) -> i32 {
  let mut count = 0
  for item in items {
    let _ = Pick.pick(item, \"x${item}\")
    count += 1
  }
  count
}";
    let main = "  print_line(\"${through([1, 2])}\")";
    assert_writes("pick_generic", declarations, main, "2\n");
}

// [EFF-06], [PRG-120]
#[test]
fn the_same_stream_gives_the_same_value_each_time() {
    let declarations = "import std/core/stream (Stream)
fn first(numbers: Stream[i32, ()]) -> i32 { numbers.next().map(fn(found) found.0).unwrap_or(0) }
fn numbers() -> Stream[i32, ()] { Stream.from_items([1, 2, 3]) }";
    let main = "  let one = numbers()
  let Some((a, rest)) = one.next() else { return () }
  let mut all = [a, first(one), first(rest), first(one), first(rest)]
  for _ in 0..2 { let fresh = numbers(); all = all.push(first(fresh)); all = all.push(first(fresh)) }
  print_line(all.debug())";
    let expected = "[1, 1, 2, 1, 2, 1, 1, 1, 1]\n";
    assert_writes("two", declarations, main, expected);
}

// [EFF-04], [EXP-36]
#[test]
fn the_order_of_effects_and_of_panics_stays() {
    let declarations = "effect Log { fn write(text: String) -> Unit }
fn half(n: i32) -> Option[i32] does Log { Log.write(\"half ${n}\"); if n % 2 == 0 { Some(n / 2) } else { None } }
fn work(n: i32) -> i32 does Log {
  defer Log.write(\"end ${n}\")
  match half(n) { Some(m) => { Log.write(\"some\"); m }, None => { Log.write(\"none\"); 0 } }
}";
    let main =
        "  let sum = handle { work(4) + work(3) } { Log.write(text) => { print_line(text) } }
  print_line(\"${sum}\")
  let stopped = handle { let first = work(6); first + work(8) } {
    Log.write(text) => if text == \"end 6\" { stop -1 } else { print_line(text) }
  }
  print_line(\"${stopped}\")";
    let file = written("order", declarations, main);
    let ran = commands::outcome(&program::asterion(&[
        "run",
        "--target",
        "native",
        file.to_str().unwrap(),
    ]));
    let page = commands::outcome(&program::asterion(&[
        "run",
        "--target",
        "browser",
        file.to_str().unwrap(),
    ]));
    assert_eq!((ran.code, &ran.output), (page.code, &page.output));
    assert!(
        ran.output
            .starts_with("half 4\nsome\nend 4\nhalf 3\nnone\nend 3\n2\nhalf 6\nsome\n"),
        "{}",
        ran.output
    );
}

// [ARC-11], [TYP-43]
#[test]
fn a_float_that_is_equal_to_zero_keeps_its_sign() {
    let declarations = "fn above(x: f64) -> f64 { if x == 0.0 { 1.0 / x } else { x } }
fn below(x: f64) -> f64 { if x != 0.0 { return x }; 1.0 / x }";
    let main = "  print_line(\"${above(-0.0)} ${above(0.0)} ${below(-0.0)} ${below(0.0)}\")";
    let expected = "-Infinity Infinity -Infinity Infinity\n";
    assert_writes("sign", declarations, main, expected);
}

/// An array in a map is pushed to and put back. The map has it meanwhile, and only the first push of several copies.
// [EXP-07], [TYP-60]
#[test]
fn a_push_to_an_array_that_others_have_copies_no_elements() {
    let types = "type Tree = { name: String, below: Array[Tree] }
type Named[T] = { name: String, inside: Option[T] }

fn grown[T](of: fn(i64) -> T, rounds: i64) -> usize {
  let mut all: Map[i64, Array[T]] = Map.from_array([(1, []), (2, [])])
  for n in 0..rounds { all = all.insert(1, all.get(1).expect(\"one\").push(of(n))) }
  all.get(1).expect(\"one\").len()
}";
    let elements = [
        ("number", "n"),
        ("text", "\"${n}\""),
        ("tree", "Tree { name: \"${n}\", below: [] }"),
        ("named", "Named { name: \"${n}\", inside: Some(\"a\") }"),
        ("pair", "(n, [\"${n}\"])"),
    ];
    for (name, element) in elements {
        let main = format!("  print_line(\"${{grown(fn(n) {element}, ROUNDS)}}\")");
        let made = each_round(&format!("shared_{name}"), types, &main);
        // Some thousand bytes if each push copied. A part has 40, and the rest is the element and the node of the map.
        assert!(made.bytes < 400, "{name}: {made:?}");
    }
}

/// What the runtime library counts as closed when nobody has it any more. It stops the program if the compiler puts
/// one of these behind an array that others have (decision 0121).
// [EXP-07], [EFF-32]
#[test]
fn locks_and_channels_never_share_the_room_of_an_array() {
    let main = "import std/async (Async, Channel, Lock)

trait Source {
  type Item
  fn one(self) -> Self.Item does Async
}

type Locks = { name: String }

impl Source for Locks {
  type Item = Lock
  fn one(self) -> Lock does Async { Lock.new() }
}

fn chosen[S: Source](source: S) -> usize does Async {
  let all = grown(source.one(), source.one(), source.one())
  all.push(source.one()).len() + all.len()
}

fn longer[T](all: Array[T], more: T) -> usize { all.push(more).len() }

fn grown[T](first: T, second: T, third: T) -> Array[T] {
  let mut all = [first]
  all = all.push(second)
  all.push(third)
}

fn main() -> Unit does Console, Async {
  let locks = grown(Lock.new(), Lock.new(), Lock.new())
  let pairs = grown((1, Lock.new()), (2, Lock.new()), (3, Lock.new()))
  let open = async.scope(fn(s) {
    let channels: Array[Channel[i64]] = grown(s.channel(1), s.channel(1), s.channel(1))
    longer(channels, s.channel(1)) + channels.len()
  })
  print_line(\"${longer(locks, Lock.new())} ${longer(pairs, (4, Lock.new()))} ${open}\")
  print_line(\"${locks.push(Lock.new()).len()} ${locks.len()} ${pairs.len()}\")
  print_line(chosen(Locks { name: \"a\" }))
}
";
    let file = folder::empty("waste_locks").join("main.ast");
    folder::write(&file, main);
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", file.to_str().unwrap()])
        .env("ASTERION_CHECK_OBJECTS", "2")
        .output();
    let ran = commands::outcome(&ran.unwrap());
    assert_eq!(ran.output, "4 4 7\n4 3 3\n7\n", "{}", ran.errors);
}

/// The candidates that do not fit end early, and nobody looks at an `Option` that is only asked for.
// [ARC-11]
#[test]
fn an_object_for_a_branch_that_is_not_taken_is_never_made() {
    let declarations = "type Three = { a: i64, b: i64, c: i64 }
effect Skip { fn this() -> Never }
effect Found { fn three(three: Three) -> Unit }
fn check(three: Three, sum: i64) -> Unit does Skip, Found {
  if three.a + three.b + three.c != sum { Skip.this() }
  Found.three(three)
}";
    let main = "  let mut found: i64 = 0
  handle {
    for n in 0..ROUNDS {
      handle check(Three { a: n, b: 1, c: 2 }, 7) { Skip.this() => stop }
    }
  } {
    Found.three(three) => found += three.a
  }
  print_line(\"${found}\")";
    assert_makes_nothing("branch", declarations, main);
}

/// Each call goes through a loop of ten rounds, and its handler and its closure are the same in each of them.
// [ARC-11]
#[test]
fn a_handler_and_a_closure_that_stay_the_same_in_a_loop_are_made_once() {
    let declarations = "effect Skip { fn this() -> Never }
fn check(n: i64, limit: i64) -> i64 does Skip {
  if n == 0 { 1 } else if n > limit { Skip.this() } else { 1 + check(n - 1, limit) }
}
fn sum(limit: i64) -> i64 {
  let mut sum: i64 = 0
  for n in 0..10 {
    sum += handle check(n, limit) { Skip.this() => stop 0 }
  }
  sum
}";
    let main = "  let mut all: i64 = 0
  for n in 0..ROUNDS { all += sum(n % 7) }
  print_line(\"${all}\")";
    let made = each_round("once", declarations, main);
    assert!(made.objects <= 4, "{} objects for ten rounds", made.objects);
}

// [EFF-06]
#[test]
fn a_constant_table_is_made_once_and_not_in_each_round() {
    let declarations = "type Row = { name: String, weight: i64 }
fn row(name: String, weight: i64) -> Row { Row { name, weight } }
fn table() -> Array[Row] { [row(\"a\", 1), row(\"b\", 2), row(\"c\", 3)] }";
    let main = "  let mut sum: i64 = 0
  for n in 0..ROUNDS { sum += table()[n % 3].weight }
  print_line(\"${sum}\")";
    assert_makes_nothing("constant_table", declarations, main);
}
