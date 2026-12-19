//! What code becomes in Core.

use asterion_core::{Entry, Program, ReachedFrom};
use insta::assert_snapshot;

use crate::program;

/// The program in Core, without the prelude.
fn core(text: &str) -> String {
    let compilation = program::compile(text);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let core = compilation.program.unwrap().to_string();
    let prelude = program::compile("").program.unwrap().to_string();
    // The functions of all modules come before the first implementation.
    let (functions, implementations) = prelude.split_at(prelude.find("\nimpl ").unwrap() + 1);
    let rest = core.strip_prefix(functions).unwrap();
    assert!(rest.contains(implementations));
    rest.replacen(implementations, "", 1)
}

#[test]
fn the_prelude_is_compiled() {
    let program = program::compile("").program.unwrap();
    assert_snapshot!(program.to_string());
}

#[test]
fn blocks_and_conditions() {
    assert_snapshot!(core(
        "
fn larger(a: i32, b: i32) -> i32 {
  let a = a
  let _ = b
  if a > b { a } else { b }
}
fn nothing(x: Bool) -> Unit {
  if x { () }
  {}
}
fn nested() -> u8 { { { 1 } } }
"
    ));
}

#[test]
fn operators() {
    assert_snapshot!(core(
        "
fn numbers(x: i64) -> i64 { -x + 2 * 3 - -4 / x % 5 }
fn smallest() -> i8 { -128 }
fn logic(a: Bool, b: Bool) -> Bool { !a && b || a != b }
fn never() -> i32 { panic(\"a\") + panic(\"b\") }
"
    ));
}

// [TYP-23]
#[test]
fn comparisons_of_code_that_never_has_a_value() {
    assert_snapshot!(core(
        "
fn equal() -> Bool { panic(\"a\") == panic(\"b\") }
fn less() -> Bool { panic(\"a\") < panic(\"b\") }
"
    ));
}

#[test]
fn labeled_arguments_are_evaluated_in_the_order_of_the_code() {
    assert_snapshot!(core(
        "
fn subtract(from: i32, amount: i32) -> i32 { from - amount }
fn f() -> i32 { subtract(1, amount: 2) + subtract(amount: 1 + 1, from: 4) }
"
    ));
}

#[test]
fn tests_know_their_module() {
    assert_snapshot!(core(
        "//! file: shop/price
pub fn total(price: i32) -> i32 { price * 2 }
test \"a \\\"total\\\"\" { assert(total(2) == 4) }
//! file: main
import shop/price
test \"other modules\" { assert(price.total(1) == 2) }
"
    ));
}

#[test]
fn records_and_patterns() {
    assert_snapshot!(core(
        "
type Order = { id: i32, total: i32 }
type Status = | Open | Paid { amount: i32 } | Split(i32, Status)
pub opaque type Email = String

fn cheaper(order: Order) -> Order { { order with total: order.total - 5 } }
fn amount(status: Status) -> i32 {
  match status {
    Open => 0
    Paid { amount } | Split(amount, _) if amount > 1 => amount
    all @ _ => amount(all)
  }
}
fn open(email: Email) -> String { let Email(text) = email; text }
fn create() -> (Email, Status) { (Email(\"a\"), Split(-1, Open)) }
"
    ));
}

#[test]
fn functions_as_values() {
    assert_snapshot!(core(
        "
fn apply[A, B](value: A, change: fn(A) -> B) -> B { change(value) }
fn same[T](value: T) -> T { value }
fn values() -> Unit {
  let _ = apply(1, Some)
  let _ = apply_to(2, same)
  let _ = (1, true) |> apply(fn((a, _)) a)
}
fn apply_to(value: i32, change: fn(i32) -> i32) -> i32 { apply(change: change, value: value) }
"
    ));
}

#[test]
fn failures() {
    assert_snapshot!(core(
        "
fn check(x: i32) -> i32 does Fail[i32] { if x < 0 { Fail.raise(x) } else { x } }
fn caught(x: i32) -> Result[i32, i32] { try check(x) }
fn passed_on(x: Result[i32, Bool]) -> i32 does Fail[Bool] { x? }
fn attempt[T, E](code: fn() -> T does (Fail[i32], E)) -> Result[T, i32] does E { try code() }
fn hidden[E](code: fn() -> i32 does E) -> Result[i32, i32] does E { attempt(code) }
"
    ));
}

// [EFF-11], [EFF-44]
#[test]
fn handlers() {
    assert_snapshot!(core(
        "
effect Store { fn load(id: i32) -> i32; fn save(id: i32, total: i32) -> Unit }
effect Db { fn query(table: i32) -> i32 does Fail[Bool] }
fn update() -> Unit does Store { Store.save(total: Store.load(1), id: 2) }
fn answer() -> Bool {
  handle update() {
    Store.load(id) => resume(id)
    Store.save(_, total) => { let rest = resume(()); rest && total == 1 }
    return () => true
  }
}
fn query() -> i32 does Db, Fail[Bool] { Db.query(1) }
fn caught() -> Result[i32, Bool] { try handle query() { Db.query(_) => resume(Err(false)) } }
fn passed() -> fn(i32) -> i32 does Store { Store.load }
"
    ));
}

// [EXP-07]
#[test]
fn arrays_that_only_one_variable_has_change_in_place() {
    assert_snapshot!(core(
        "
fn grown(count: usize) -> Array[usize] {
  let mut items: Array[usize] = []
  let mut i = 0
  while i < items.len() + count {
    items = items.push(i)
    items[i] = items[i] + items.get(0).unwrap_or(0)
    i = i + 1
  }
  let copy = items
  items = items.concat(copy)
  items
}
fn shared() -> Array[i32] {
  let mut items = [1]
  let read = fn() items
  items = items.push(2)
  items[0] = { items[1] = 3; 4 }
  read()
}
"
    ));
}

// [EXP-07]
#[test]
fn arrays_that_clauses_and_closures_change_in_place() {
    assert_snapshot!(core(
        "
effect Emit { fn item(n: i32) -> Unit }
fn collected(body: fn() -> Unit does Emit) -> Array[i32] {
  let mut items: Array[i32] = []
  handle body() {
    Emit.item(n) => {
      items = items.push(n)
      items[0] = items[0] + n
      resume(())
    }
  }
  items
}
fn resumed(body: fn() -> Unit does Emit) -> Array[i32] {
  let mut items: Array[i32] = []
  handle {
    body()
    items = items.push({ Emit.item(0); 1 })
  } {
    Emit.item(n) => {
      let old = items
      resume(())
      items = old.push(n)
    }
  }
  items
}
fn closures() -> Array[i32] {
  let mut items = [1]
  let add = fn(n: i32) { items = items.push(n) }
  add(2)
  items = items.push({ add(3); 4 })
  items
}
"
    ));
}

// [EXP-07]
#[test]
fn arrays_in_records_change_in_place() {
    assert_snapshot!(core(
        "
type Inner = { items: Array[i32] }
type State = { items: Array[i32], count: i32, inner: Inner }
effect Emit { fn item(n: i32) -> Unit }
fn grown(n: i32) -> State {
  let mut state = State { items: [], count: 0, inner: Inner { items: [] } }
  state = { state with items: state.items.push(n), count: state.count + 1 }
  state.items = state.items.push(n)
  state.items[0] = state.items[1]
  state.inner.items = state.inner.items.push(n)
  state.count = state.count + 1
  let inner = state.inner
  state = { state with items: state.items.push(1), count: state.items[0] }
  state = { state with items: state.items.push(2), inner }
  state
}
fn collected(body: fn() -> Unit does Emit) -> Array[i32] {
  let mut state = State { items: [], count: 0, inner: Inner { items: [] } }
  handle body() {
    Emit.item(n) => {
      state = { state with items: state.items.push(n) }
      resume(())
    }
  }
  state.items
}
"
    ));
}

// [EXP-32]
#[test]
fn deferred_code() {
    assert_snapshot!(core(
        "
effect Log { fn write(step: i32) -> Unit }
fn work() -> i32 does Log { defer Log.write(2); Log.write(1); defer { let x = 3; Log.write(x) }; 4 }
"
    ));
}

// [TYP-20] [TYP-35] [TYP-36]
#[test]
fn traits_and_implementations() {
    assert_snapshot!(core(
        "
trait Show { fn show(self) -> String }
trait Named: Show {
  fn name(self) -> String { self.show() }
  fn pair[A: Show](self, other: A) -> (String, String) { (self.name(), other.show()) }
}
impl Show for Bool { fn show(self) -> String { \"Bool\" } }
impl Named for Bool {}
impl[T: Show] Show for Option[T] {
  fn show(self) -> String { if let Some(x) = self { x.show() } else { \"\" } }
}
impl[T: Named] Named for Option[T] { fn name(self) -> String { self.show() } }
fn known() -> String { true.name() }
fn open[T: Named](x: T) -> (String, String) { Some(x).pair(x) }
fn value[T: Named]() -> fn(T) -> String { Show.show }
"
    ));
}

#[test]
fn what_is_used_indirectly_stays() {
    let code = "
trait Show { fn show(self) -> String }
trait Named: Show { fn name(self) -> String { self.show() } }
impl Show for Bool { fn show(self) -> String { shown() } }
impl Named for Bool {}
fn shown() -> String { \"\" }
fn named[T: Named](x: T) -> String { x.name() }
fn value(x: i32) -> i32 { x }
fn call(f: fn(i32) -> i32) -> i32 { f(1) }
fn main() -> Unit { let _ = named(true); let _ = call(value) }
";
    let program = program::compile(code).program.unwrap().for_main();
    assert_snapshot!(program.to_string());
}

#[test]
fn what_is_never_used_is_removed() {
    let code = "
trait Show { fn show(self) -> String { \"\" }; fn name() -> String { name() } }
impl Show for Bool {}
impl Show for i32 {}
impl[T: Show] Show for Option[T] { fn show(self) -> String { shown() } }
fn name() -> String { \"\" }
fn shown() -> String { \"\" }
fn through[T: Show](x: T) -> String { x.show() }
fn only_in_test() -> Unit { let _ = through(Some(true)) }
fn never_used() -> i32 { max_of(1, 2) }
fn max_of(a: i32, b: i32) -> i32 { if a < b { b } else { a } }
fn in_circles(x: i32) -> Unit { if x > 0 { in_circles(x - 1) } }
fn main() -> Unit { in_circles(3) }
test \"a\" { only_in_test() }
";
    let names = |program: Program| {
        let functions = program.functions.iter().map(|function| &function.name);
        let implementations = program.implementations.iter().map(|all| &all.name);
        let names: Vec<_> = functions.chain(implementations).cloned().collect();
        names.join("\n")
    };
    let compile = || program::compile(code).program.unwrap();
    assert_snapshot!(format!(
        "for tests:\n{}\n\nfor main:\n{}",
        names(compile().for_tests()),
        names(compile().for_main())
    ));
}

// [PKG-11]
#[test]
fn the_way_to_what_is_reached_is_the_shortest_one() {
    let code = "
fn main() -> Unit { long(); let _ = short() }
fn long() -> Unit { longer() }
fn longer() -> Unit { let _ = target() }
fn short() -> i32 { target() }
fn target() -> i32 { 1 }
fn unused() -> i32 { target() }
test \"a\" { longer() }
";
    let program = program::compile(code).program.unwrap();
    let id = |name: &str| {
        let mut functions = program.functions.iter();
        functions.find(|function| function.name == name).unwrap().id
    };
    let name = |step: &ReachedFrom| match step {
        ReachedFrom::Item(item) => {
            let mut functions = program.functions.iter();
            functions
                .find(|function| function.id == *item)
                .unwrap()
                .name
                .clone()
        }
        ReachedFrom::Test(index) => format!("test {index}"),
    };
    let way = |entry: Entry, to: &str| {
        let reach = program.reach(entry);
        let way = reach.way_to(id(to));
        way.iter().map(name).collect::<Vec<_>>().join(", ")
    };
    assert_eq!(way(Entry::Main, "target"), "main, short, target");
    assert_eq!(way(Entry::Main, "unused"), "");
    assert_eq!(way(Entry::Tests, "target"), "test 0, longer, target");
    assert_eq!(way(Entry::Tests, "short"), "");
}

// [MODE-03]
#[test]
fn modes_cost_nothing_in_core() {
    let with_modes = "
type Tx = { id: i32 }
trait Reader { fn read(local self) -> i32 }
impl Reader for Tx { fn read(local self) -> i32 { self.id } }
effect Give { fn give(tx: local Tx) -> i32 }
fn load(tx: local Tx) -> i32 { tx.read() }
fn bump(count: local i32) -> i32 { count + 1 }
fn apply(body: fn(local Tx) -> i32) -> i32 { body(Tx { id: 1 }) }
fn call_kept(body: kept fn() -> i32) -> i32 { body() }
fn run(tx: local Tx) -> i32 {
  let read = fn() tx.id
  handle Give.give(tx) { Give.give(given) => resume(given.id) } + load(tx) + bump(2)
    + apply(fn(inner) inner.id) + read() + call_kept(fn() 3)
}
";
    let without_modes = "
type Tx = { id: i32 }
trait Reader { fn read(self) -> i32 }
impl Reader for Tx { fn read(self) -> i32 { self.id } }
effect Give { fn give(tx: Tx) -> i32 }
fn load(tx: Tx) -> i32 { tx.read() }
fn bump(count: i32) -> i32 { count + 1 }
fn apply(body: fn(Tx) -> i32) -> i32 { body(Tx { id: 1 }) }
fn call_kept(body: fn() -> i32) -> i32 { body() }
fn run(tx: Tx) -> i32 {
  let read = fn() tx.id
  handle Give.give(tx) { Give.give(given) => resume(given.id) } + load(tx) + bump(2)
    + apply(fn(inner) inner.id) + read() + call_kept(fn() 3)
}
";
    assert_eq!(core(with_modes), core(without_modes));

    let rejected = program::compile("type Tx = { id: i32 }\nfn leak(tx: local Tx) -> Tx { tx }");
    let problems = program::problems(&rejected);
    assert!(
        problems.iter().any(|problem| problem.contains("MODE-05")),
        "{problems:?}"
    );
}

// [TYP-46]
#[test]
fn each_number_type_converts_to_each_other_one_in_one_way() {
    let numbers = [
        "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "f32", "f64",
    ];
    let library: Vec<_> = asterion_compile::library().collect();
    for from in numbers {
        let module = format!("std/{from}");
        let (_, text) = library.iter().find(|(name, _)| *name == module).unwrap();
        for to in numbers.iter().filter(|to| **to != from) {
            let ways = ["to", "try_to", "round_to"];
            let found = ways.map(|way| text.contains(&format!("pub fn {way}_{to}(")));
            let count = found.iter().filter(|found| **found).count();
            assert_eq!(count, 1, "{from} to {to}");
        }
    }
}

// [EXP-07]
#[test]
fn arrays_in_records_in_arrays_change_in_place() {
    assert_snapshot!(core(
        "
type Open = { name: String, children: Array[i32], count: i32 }
effect Page { fn text(n: i32) -> Unit; fn close() -> Unit }
fn stacked(body: fn() -> Unit does Page) -> Array[i32] {
  let mut stack: Array[Open] = [Open { name: \"\", children: [], count: 0 }]
  handle body() {
    Page.text(n) => {
      let last = stack.len() - 1
      stack[last] = { stack[last] with children: stack[last].children.push(n), count: n + 1 }
      resume(())
    }
    Page.close() => {
      let done = stack[stack.len() - 1]
      stack = stack.take(stack.len() - 1)
      stack[0].children = stack[0].children.push(done.count)
      resume(())
    }
  }
  let name = stack[0].name
  let first = stack.get(0)
  if name == \"\" && first.is_some() { stack[0].children } else { [] }
}
fn copied(n: usize) -> Array[Open] {
  let mut stack: Array[Open] = []
  stack[n] = { stack[0] with children: stack[0].children.push(1) }
  stack
}
"
    ));
}
