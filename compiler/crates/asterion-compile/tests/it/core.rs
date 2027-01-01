//! What code becomes in Core.

use std::collections::BTreeMap;
use std::iter;

use asterion_core::{
    Beginning, Body, Definition, EffectDeclaration, Expr, FieldType, FunctionType, Program,
    ReachedFrom, Ty, TypeDeclaration, Used,
};
use asterion_span::ItemId;
use insta::assert_snapshot;

use crate::program;

/// The program in Core, without the declarations of the library.
fn core(text: &str) -> String {
    let compilation = program::compile(text);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let core = compilation.program.clone().unwrap();
    let mut library = core.clone();
    let is_library = |id: ItemId| compilation.is_library(id.file);
    library.functions.retain(|one| is_library(one.id));
    library.values.retain(|id| is_library(*id));
    library.foreign.retain(|one| is_library(one.id));
    library.traits.retain(|one| is_library(one.id));
    library.implementations.retain(|one| is_library(one.id));
    library.tests.clear();
    library.main = None;
    let mut left: BTreeMap<String, usize> = BTreeMap::new();
    for declaration in declarations(&library.to_string()) {
        *left.entry(declaration).or_default() += 1;
    }
    let is_own = |declaration: &String| match left.get_mut(declaration) {
        Some(count) if *count > 0 => {
            *count -= 1;
            false
        }
        _ => true,
    };
    let core = declarations(&core.to_string());
    core.into_iter().filter(is_own).collect()
}

/// The declarations in the text of a program. The first line of each is not indented.
fn declarations(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in text.split_inclusive('\n') {
        let goes_on = line.starts_with([' ', '}', '\n']);
        match found.last_mut().filter(|_| goes_on) {
            Some(last) => last.push_str(line),
            None => found.push(line.to_owned()),
        }
    }
    found
}

#[test]
fn the_prelude_is_compiled() {
    let compilation = program::compile("");
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    assert_snapshot!(program::library().program.to_string());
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

fn cheaper(order: Order) -> Order { { ..order, total: order.total - 5 } }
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
  let _ = (1, true) |> apply(_, fn((a, _)) a)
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
fn caught(x: i32) -> Result[i32, i32] { check(x) }
fn passed_on(x: Result[i32, Bool]) -> i32 does Fail[Bool] { x? }
fn attempt[T, E](code: fn() -> T does (Fail[i32], E)) -> Result[T, i32] does E { code() }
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
    Store.load(id) => id
    Store.save(_, total) => { let rest = resume(()); rest && total == 1 }
    return () => true
  }
}
fn query() -> i32 does Db, Fail[Bool] { Db.query(1)? }
fn caught() -> Result[i32, Bool] { attempt { handle query()? { Db.query(_) => Fail.raise(false) } } }
fn passed() -> fn(i32) -> i32 does Store { Store.load }
"
    ));
}

// [TYP-70]
#[test]
fn a_function_of_a_trait_is_made_for_each_implementation_and_type_of_number() {
    let compilation = program::compile(
        "
pub fn total(numbers: Array[u8], words: Array[String]) -> usize {
  let joined = words.fold(\"\", fn(all, word) \"${all}${word}\")
  numbers.fold(joined.byte_len(), fn(all, number) all + number.to_usize())
}
pub fn squares(end: i64) -> i64 { (0..end).fold(0, fn(all, number) all + number * number) }
pub fn any[I: Iter[Item = i32]](items: local I) -> i32 { items.fold(0, fn(all, item) all + item) }
",
    );
    let core = compilation.program.unwrap().to_string();
    let made = |name: &str| core.matches(&format!("\nfn {name}[")).count();
    // One for all arrays, one for the ranges of `i64`, and one that asks the evidence.
    assert_eq!(made("impl Iter for Array[T].fold"), 1);
    assert_eq!(made("impl Iter for Range[i64].fold"), 1);
    assert_eq!(made("Iter.fold"), 1);
}

// [EXP-07], [TYP-70]
#[test]
fn a_function_of_iter_does_not_keep_the_array_that_changes_in_a_loop() {
    let compilation = program::compile(
        "
pub fn firsts(items: Array[i32]) -> Array[i32] {
  let mut found: Array[i32] = []
  for item in items {
    if !found.any(fn(other) other == item) { found = found.push(item) }
  }
  found
}
",
    );
    // It would be warned about if each step copied the array.
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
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

// [TYP-90], [TYP-91]
#[test]
fn what_the_library_promises_to_change_in_place_changes_in_place() {
    let array = "Array[i32]";
    let map = "Map[i32, i32]";
    let steps = [
        (array, "push(1)", "array_push_owned"),
        (array, "set(0, 1)", "array_with_owned"),
        (array, "insert(0, 1)", "array_insert_owned"),
        (array, "remove(0)", "array_remove_owned"),
        (array, "concat([1])", "array_concat_owned"),
        (array, "take(1)", "array_take_owned"),
        (array, "skip_last(1)", "array_take_owned"),
        (map, "insert(1, 2)", "map_put_owned"),
        (map, "insert_with(1, 2, i32.wrapping_add)", "map_put_owned"),
        (map, "update(1, fn(_) 2)", "map_put_owned"),
        (map, "remove(1)", "map_without_owned"),
        ("Set[i32]", "insert(1)", "map_put_owned"),
        ("Set[i32]", "remove(1)", "map_without_owned"),
    ];
    let functions = steps.map(|(ty, step, owned)| {
        let body = format!("value = value.{step}");
        (format!("(start: {ty}) -> {ty}"), body, owned)
    });
    assert_each_changes_in_place("", &functions);
}

// [TYP-91], [TYP-92]
#[test]
fn a_field_of_a_record_changes_in_place_however_the_step_is_written() {
    let mut functions = Vec::new();
    for (kind, change, owned) in [
        ("Array[i32]", ".push(1)", "array_push_owned"),
        ("Map[i32, i32]", ".insert(1, 2)", "map_put_owned"),
        ("Set[i32]", ".remove(1)", "map_without_owned"),
        ("String", "", "text_append_owned"),
    ] {
        let new = |place: &str| match change {
            "" => format!("\"${{{place}}}a\""),
            _ => format!("{place}{change}"),
        };
        let (one, inner) = (new("value.held"), new("value.state.held"));
        for step in [
            format!("value.held = {one}"),
            format!("value = {{ ..value, held: {one} }}"),
            format!("value = {{ ..value, held: {one}, count: value.count + 1 }}"),
            format!("value = State {{ words: value.words, held: {one}, count: 1 }}"),
            format!("value = {{ ..value, words: value.words.insert(1, 1), held: {one} }}"),
            format!("value = if value.count > 3 {{ {{ ..value, held: {one} }} }} else {{ value }}"),
        ] {
            let state = format!("State[{kind}]");
            functions.push((format!("(start: {state}) -> {state}"), step, owned));
        }
        for step in [
            format!("value.state.held = {inner}"),
            format!("value = {{ ..value, state: {{ ..value.state, held: {inner} }} }}"),
        ] {
            let around = format!("Around[{kind}]");
            functions.push((format!("(start: {around}) -> {around}"), step, owned));
        }
    }
    let kept = "{ ..value, words: value.words.insert(1, 1), held: value.held.insert(item) }";
    functions.push((
        "[T: Ord](start: State[Set[T]], item: T) -> State[Set[T]]".to_owned(),
        format!("value = {kept}"),
        "map_put_owned",
    ));
    let types = "pub type State[T] = { words: Map[i32, i32], held: T, count: i32 }
pub type Around[T] = { state: State[T], name: String }
pub fn name(around: Around[i32]) -> String { around.name }
";
    assert_each_changes_in_place(types, &functions);
}

/// A step with the code of `update` in it changes the map in place on every target, wherever the map is, and only reads the
/// value. A native program finds out later where the value can leave the map.
// [TYP-91], [EXP-07]
#[test]
fn update_in_a_step_changes_the_map_in_place_and_reads_the_value() {
    let code = core(
        "
pub type Kept = { map: Map[i32, String], count: i32 }
pub fn own(start: Map[i32, String]) -> Map[i32, String] {
  let mut value = start
  for key in 0..9 { value = value.update(key, fn(old) old.unwrap_or(\"\")) }
  value
}
pub fn with_another(start: Map[i32, String]) -> Map[i32, String] {
  let mut value = start
  for key in 0..9 { value = value.insert_with(key, \"a\", fn(old, _) old) }
  value
}
pub fn field(start: Kept) -> Kept {
  let mut value = start
  for key in 0..9 { value.map = value.map.update(key, fn(old) old.unwrap_or(\"\")) }
  value
}
pub fn shared(start: Map[i32, String]) -> usize {
  let mut value = start
  let change = fn(key: i32) { value = value.update(key, fn(old) old.unwrap_or(\"\")) }
  change(1)
  value.len()
}
",
    );
    let declarations = declarations(&code);
    for name in ["own", "with_another", "field", "shared"] {
        let start = format!("fn {name}(");
        let text = declarations.iter().find(|text| text.starts_with(&start));
        let text = text.unwrap();
        assert!(
            text.contains("map_put_owned(") && text.contains("map_value("),
            "{text}"
        );
        assert!(
            !text.contains("map_take(") && !text.contains("map_hold("),
            "{text}"
        );
    }
}

// [EXP-07]
#[test]
fn an_array_in_an_array_changes_in_place() {
    let functions = [
        ("value[1][0] = 7", "array_with_held"),
        ("value[1][0] += 7", "array_with_held"),
        (
            "value[1] = value[1].push(value[0].len())",
            "array_push_held",
        ),
        (
            "value[value.len() - 1] = value[value.len() - 1].concat([1])",
            "array_concat_held",
        ),
    ];
    let functions = functions.map(|(step, held)| {
        let ty = "Array[Array[usize]]";
        (format!("(start: {ty}) -> {ty}"), step.to_owned(), held)
    });
    assert_each_changes_in_place("", &functions);
}

/// Checks for functions, each with its parameter `start`, a step that changes `value`, and the built-in
/// function that makes the change in place, that this one is in its code, in a loop and in a closure.
fn assert_each_changes_in_place(types: &str, functions: &[(String, String, &str)]) {
    assert_each_changes(types, functions, ["for _ in 0..9 {", "}"]);
    assert_each_changes(types, functions, ["let change = fn() {", "}\n  change()"]);
}

/// The same for steps between two texts.
fn assert_each_changes(types: &str, functions: &[(String, String, &str)], around: [&str; 2]) {
    let [before, after] = around;
    let written = functions.iter().enumerate().map(|(position, (signature, step, _))| {
        format!(
            "fn f{position}{signature} {{\n  let mut value = start\n  {before} {step} {after}\n  value\n}}\n"
        )
    });
    let program: Vec<String> = iter::once(types.to_owned()).chain(written).collect();
    let declarations = declarations(&core(&program.concat()));
    for (position, (_, step, owned)) in functions.iter().enumerate() {
        let starts = [format!("fn f{position}("), format!("fn f{position}[")];
        let is_it = |text: &&String| starts.iter().any(|start| text.starts_with(start));
        let found = declarations.iter().find(is_it);
        let text = found.unwrap();
        let has_copy = text.contains("map_put(") || text.contains("map_without(");
        assert!(
            text.contains(&format!("{owned}(")) && !has_copy,
            "{before} {step}: {text}"
        );
    }
}

// [EXP-07], [EXP-30]
#[test]
fn a_changed_array_with_a_name_of_its_own_changes_in_place() {
    let code = core(
        "
pub fn collected(left: i32, all: Array[i32]) -> Array[i32] {
  if left == 0 { return all }
  let more = all.push(left)
  let both = more.push(left)
  if left % 2 == 0 { collected(left - 1, both) } else { collected(left - 1, both.push(0)) }
}
pub fn folded(count: i32, start: Array[i32]) -> Array[i32] {
  (0..count).fold(start, fn(all, step) {
    let more = all.push(step)
    more
  })
}
pub fn emptied(start: Array[i32]) -> i32 {
  let mut all = start
  let mut sum = 0
  while let Some(last) = all.last() {
    let rest = all.take(all.len() - 1)
    sum = (sum + last) % 7
    all = rest
  }
  sum
}
",
    );
    let changes = |name: &str| code.matches(name).count();
    // Each of them would copy the array in each round if it had another name.
    assert_eq!(changes("array_push_owned("), 4, "{code}");
    assert_eq!(changes("push[i32]("), 0, "{code}");
    assert_eq!(changes("array_take_owned("), 1, "{code}");
    assert_eq!(changes("take[i32]("), 0, "{code}");
}

// [EXP-07], [EXP-30]
#[test]
fn a_changed_array_keeps_its_name_where_the_old_one_is_needed() {
    let code = core(
        "
pub fn both(left: i32, all: Array[i32], before: Array[i32]) -> Array[i32] {
  if left == 0 { return before }
  let more = all.push(left)
  both(left - 1, more, all)
}
",
    );
    assert!(code.contains("more: Array[i32] = push[i32](#1"), "{code}");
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
  state = { ..state, items: state.items.push(n), count: state.count + 1 }
  state.items = state.items.push(n)
  state.items[0] = state.items[1]
  state.inner.items = state.inner.items.push(n)
  state.count = state.count + 1
  let inner = state.inner
  state = { ..state, items: state.items.push(1), count: state.items[0] }
  state = { ..state, items: state.items.push(2), inner }
  state
}
fn collected(body: fn() -> Unit does Emit) -> Array[i32] {
  let mut state = State { items: [], count: 0, inner: Inner { items: [] } }
  handle body() {
    Emit.item(n) => {
      state = { ..state, items: state.items.push(n) }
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

// [TYP-20], [TYP-35], [TYP-36], [TYP-70]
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
fn longer() -> Unit { let _ = goal() }
fn short() -> i32 { goal() }
fn goal() -> i32 { 1 }
fn unused() -> i32 { goal() }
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
    let links = program.links(&|_| true);
    let way = |beginning: Beginning<'_>, to: &str| {
        let ways = links.ways(beginning, &|_, _| true);
        let way = ways.way_to(id(to));
        way.iter().map(name).collect::<Vec<_>>().join(", ")
    };
    assert_eq!(way(Beginning::Main, "goal"), "main, short, goal");
    assert_eq!(way(Beginning::Main, "unused"), "");
    assert_eq!(way(Beginning::Tests, "goal"), "test 0, longer, goal");
    assert_eq!(way(Beginning::Tests, "short"), "");
    let some = [id("unused"), id("long")];
    assert_eq!(way(Beginning::Items(&some), "goal"), "unused, goal");
    // A step that is not allowed is on no way.
    let short = ReachedFrom::Item(id("short"));
    let ways = links.ways(Beginning::Main, &|from, _| from != short);
    let way: Vec<_> = ways.way_to(id("goal")).iter().map(name).collect();
    assert_eq!(way.join(", "), "main, long, longer, goal");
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
  handle Give.give(tx) { Give.give(given) => given.id } + load(tx) + bump(2)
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
  handle Give.give(tx) { Give.give(given) => given.id } + load(tx) + bump(2)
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

// [TYP-46], [TYP-84]
#[test]
fn a_conversion_that_cannot_fail_is_one_step() {
    let program = program::compile("fn wide(number: i32) -> i64 { number.to_i64() }");
    let copies = program.program.unwrap().with_functions_for_types();
    let text = copies.to_string();
    let mut lines = text.lines();
    let conversion = lines.find(|line| line.starts_with("fn impl Numeric for i32._to_i64_at("));
    let conversion = conversion.unwrap();
    assert!(
        conversion.ends_with("convert_i32_to_i64(#1)"),
        "{conversion}"
    );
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
      stack[last] = { ..stack[last], children: stack[last].children.push(n), count: n + 1 }
    }
    Page.close() => {
      let done = stack[stack.len() - 1]
      stack = stack.take(stack.len() - 1)
      stack[0].children = stack[0].children.push(done.count)
    }
  }
  let name = stack[0].name
  let first = stack.get(0)
  if name == \"\" && first.is_some() { stack[0].children } else { [] }
}
fn copied(n: usize) -> Array[Open] {
  let mut stack: Array[Open] = []
  stack[n] = { ..stack[0], children: stack[0].children.push(1) }
  stack
}
"
    ));
}

/// Records, sum types, `opaque` types, and aliases, which have no declaration in Core.
const TYPES: &str = "
type Line = { name: String, count: u8 }
type Order = { id: i32, lines: Lines, note: Option[String] }
type Lines = Array[Line]
type Shape[T] = | Point | Circle(T, T) | Box { width: T, height: T }
pub opaque type Email = String
opaque type Meters[T] = Array[T]
pub opaque type Span = { from: i32, to: i32 }
";

/// Functions with and without code, and a value outside of functions.
const FUNCTIONS: &str = "
type Count = usize
type Counter = { count: i32 }
type Shelf[T] = { inside: T }
trait Show { fn show(self) -> String }
trait Source { type Item; fn take(self) -> Self.Item }
impl Source for Counter { type Item = i32; fn take(self) -> Self.Item { self.count } }
impl[T] Source for Shelf[T] { type Item = T; fn take(self) -> Self.Item { self.inside } }
trait Grow { type Bigger; fn grow(self) -> Self.Bigger }
impl[T] Grow for T { type Bigger = Shelf[T]; fn grow(self) -> Self.Bigger { Shelf { inside: self } } }
fn first[T](items: Array[T], at: Count) -> Option[T] { items.get(at) }
fn apply[A, B, E](value: A, change: fn(A) -> B does E) -> B does E { change(value) }
fn size(counter: local Counter) -> i32 { counter.count }
fn taken[S: Source](source: S) -> S.Item { source.take() }
let limit: Count = 3
";

/// Effects whose operations have type parameters of their own.
const EFFECTS: &str = "
trait Show { fn show(self) -> String }
effect Store[K] {
  fn pick[T](key: K, items: Array[T]) -> Option[T]
  fn put[V: Show](key: K, value: V) -> Unit
  fn first[I: Iter](items: I) -> Option[I.Item]
  fn size() -> usize does Fail[String]
}
effect Choose { fn pick[T](items: Array[T]) -> Option[T] }
fn picked(items: Array[Bool]) -> Option[Bool] does Choose { Choose.pick(items) }
fn handled[A](items: Array[A]) -> Option[A] {
  handle Choose.pick(items) { Choose.pick(all) => all.get(0) }
}
";

/// What the declarations of the module `main` say about types, as text: the functions in the
/// order of the code, then the types, then the effects.
fn declared(text: &str) -> Vec<String> {
    let compilation = program::compile(text);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let is_own = |id: ItemId| compilation.module_of(id.file) == Some("main");
    let declared = &compilation.program.as_ref().unwrap().declared;
    let functions = declared.functions.iter().filter(|one| is_own(one.id));
    let types = declared.types.iter().filter(|one| is_own(one.id));
    let effects = declared.effects.iter().filter(|one| is_own(one.id));
    let functions = functions.map(function_text);
    let types = types.map(type_text);
    functions
        .chain(types)
        .chain(effects.map(effect_text))
        .collect()
}

fn list(types: &[Ty]) -> String {
    let types: Vec<_> = types.iter().map(Ty::to_string).collect();
    types.join(", ")
}

fn function_text(function: &FunctionType) -> String {
    let FunctionType {
        type_parameters,
        parameters,
        result,
        ..
    } = function;
    format!(
        "fn[{}]({}) -> {result}",
        type_parameters.join(", "),
        list(parameters)
    )
}

fn type_text(declaration: &TypeDeclaration) -> String {
    let fields = |fields: &[FieldType]| {
        let fields: Vec<_> = fields
            .iter()
            .map(|field| format!("{}: {}", field.name, field.ty))
            .collect();
        format!("{{ {} }}", fields.join(", "))
    };
    let definition = match &declaration.definition {
        Definition::Record(all) => fields(all),
        Definition::Sum(variants) => {
            let variants = variants.iter().map(|variant| match &*variant.fields {
                [] => format!("| {}", variant.name),
                all => format!("| {} {}", variant.name, fields(all)),
            });
            variants.collect::<Vec<_>>().join(" ")
        }
        Definition::Wrapper(inside) => format!("opaque {inside}"),
    };
    let parameters = declaration.type_parameters.join(", ");
    format!("type {}[{parameters}] = {definition}", declaration.name)
}

fn effect_text(effect: &EffectDeclaration) -> String {
    let operations = effect.operations.iter().map(|operation| {
        let parameters = operation.type_parameters.join(", ");
        let types = list(&operation.parameters);
        format!(
            "fn {}[{parameters}]({types}) -> {}",
            operation.name, operation.result
        )
    });
    let operations: Vec<_> = operations.collect();
    let parameters = effect.type_parameters.join(", ");
    format!(
        "effect {}[{parameters}] {{ {} }}",
        effect.name,
        operations.join("; ")
    )
}

// [TYP-06], [TYP-11], [TYP-13], [MOD-16]
#[test]
fn records_sum_types_and_opaque_types_have_their_fields_in_core() {
    assert_eq!(
        declared(TYPES),
        [
            "type Line[] = { name: String, count: u8 }",
            "type Order[] = { id: i32, lines: Array[Line], note: Option[String] }",
            "type Shape[T] = | Point | Circle { _0: T, _1: T } | Box { width: T, height: T }",
            "type Email[] = opaque String",
            "type Meters[T] = opaque Array[T]",
            "type Span[] = { from: i32, to: i32 }",
        ]
    );
}

// [TYP-14], [TYP-16], [TYP-19], [TYP-34]
#[test]
fn functions_have_their_types_in_core_also_without_code() {
    assert_eq!(
        declared(FUNCTIONS),
        [
            "fn[Self](Self) -> String",
            "fn[Self](Self) -> Self.Item",
            "fn[](Counter) -> i32",
            "fn[T](Shelf[T]) -> T",
            // An implementation for every type says what `Self.Bigger` is.
            "fn[Self](Self) -> Shelf[Self]",
            "fn[T](T) -> Shelf[T]",
            "fn[T](Array[T], usize) -> Option[T]",
            "fn[A, B, E](A, fn(A) -> B does E) -> B",
            "fn[](Counter) -> i32",
            "fn[S](S) -> S.Item",
            "fn[]() -> usize",
            "type Counter[] = { count: i32 }",
            "type Shelf[T] = { inside: T }",
        ]
    );
}

// [EFF-02]
#[test]
fn operations_have_their_own_type_parameters_in_core() {
    assert_eq!(
        declared(EFFECTS),
        [
            "fn[Self](Self) -> String",
            "fn[](Array[Bool]) -> Option[Bool]",
            "fn[A](Array[A]) -> Option[A]",
            "effect Store[K] { fn pick[T](K, Array[T]) -> Option[T]; fn put[V](K, V) -> Unit; \
             fn first[I](I) -> Option[I.Item]; fn size[]() -> usize }",
            "effect Choose[] { fn pick[T](Array[T]) -> Option[T] }",
        ]
    );
    // Code names them by their position: a call says what they stand for, and a clause gives them
    // names that no other type parameter of its function has.
    let code = core(EFFECTS);
    assert!(code.contains("perform Choose.pick[Bool](#0)"), "{code}");
    assert!(code.contains("pick[T$1](#1 all: Array[T$1])"), "{code}");
}

/// The functions, types, and effects that Core names.
#[derive(Default)]
struct Named {
    functions: Vec<ItemId>,
    types: Vec<ItemId>,
    effects: Vec<ItemId>,
}

impl Named {
    fn ty(&mut self, ty: &Ty) {
        if let Ty::Named { id, .. } = ty {
            self.types.push(*id);
        }
        if let Ty::Effect { id, .. } = ty {
            self.effects.push(*id);
        }
        for part in ty.parts() {
            self.ty(part);
        }
    }

    fn all(&mut self, types: &[Ty]) {
        for ty in types {
            self.ty(ty);
        }
    }

    fn used(&mut self, used: &Used) {
        self.functions.push(used.function);
        self.all(&used.types);
    }

    fn body(&mut self, body: &Body) {
        self.ty(&body.effects);
        for (_, variable) in body.variables.iter() {
            self.ty(&variable.ty);
        }
        for (_, expr) in body.expressions.iter() {
            if let Expr::Call { used, .. } | Expr::Function(used) = expr {
                self.used(used);
            }
            if let Expr::Value(value) = expr {
                self.functions.push(*value);
            }
            if let Expr::Create { ty, .. }
            | Expr::Wrap { ty, .. }
            | Expr::List { ty, .. }
            | Expr::Array { ty, .. } = expr
            {
                self.ty(ty);
            }
            if let Expr::Perform { types, effects, .. } = expr {
                self.all(types);
                self.ty(&effects.row);
            }
        }
    }

    /// What the code of a program names.
    fn in_code(program: &Program) -> Self {
        let mut named = Self::default();
        for function in &program.functions {
            named.functions.push(function.id);
            named.body(&function.body);
        }
        for test in &program.tests {
            named.body(&test.body);
        }
        let in_traits = program.traits.iter().flat_map(|one| &one.functions);
        named
            .functions
            .extend(in_traits.map(|function| function.id));
        named
            .functions
            .extend(program.foreign.iter().map(|one| one.id));
        let members = program
            .implementations
            .iter()
            .flat_map(|one| &one.functions);
        for member in members {
            named.functions.push(member.wanted);
            named.used(&member.used);
        }
        named
    }

    /// What the declarations in Core name themselves.
    fn add_declared(&mut self, program: &Program) {
        let declared = &program.declared;
        for function in &declared.functions {
            self.all(&function.parameters);
            self.ty(&function.result);
        }
        for declaration in &declared.types {
            let fields = match &declaration.definition {
                Definition::Record(fields) => fields.iter().collect(),
                Definition::Sum(variants) => variants
                    .iter()
                    .flat_map(|variant| &variant.fields)
                    .collect(),
                Definition::Wrapper(inside) => {
                    self.ty(inside);
                    Vec::new()
                }
            };
            for field in fields {
                self.ty(&field.ty);
            }
        }
        let operations = declared
            .effects
            .iter()
            .flat_map(|effect| &effect.operations);
        for operation in operations {
            self.all(&operation.parameters);
            self.ty(&operation.result);
        }
    }
}

/// The IDs in `named` that are not in `declared`, and those that are there more than once.
fn not_declared_once(named: &[ItemId], declared: &[ItemId]) -> Vec<ItemId> {
    let count = |id: &ItemId| declared.iter().filter(|other| *other == id).count();
    let mut wrong = Vec::new();
    for id in named.iter().chain(declared) {
        if count(id) != 1 && !wrong.contains(id) {
            wrong.push(*id);
        }
    }
    wrong
}

// [TYP-13]
#[test]
fn each_function_type_and_effect_that_core_names_is_declared_once() {
    // A target finds the declaration of everything that Core names. An alias has none, so Core must
    // never name one.
    for text in ["", TYPES, FUNCTIONS, EFFECTS] {
        let program = program::compile(text).program.unwrap();
        let mut named = Named::in_code(&program);
        named.add_declared(&program);
        let declared = &program.declared;
        let functions: Vec<_> = declared.functions.iter().map(|one| one.id).collect();
        let types: Vec<_> = declared.types.iter().map(|one| one.id).collect();
        let effects: Vec<_> = declared.effects.iter().map(|one| one.id).collect();
        assert_eq!(
            not_declared_once(&named.functions, &functions),
            [],
            "{text}"
        );
        assert_eq!(not_declared_once(&named.types, &types), [], "{text}");
        assert_eq!(not_declared_once(&named.effects, &effects), [], "{text}");
    }
}

// [PRG-121]
#[test]
fn what_the_library_keeps_in_a_cell_is_an_object() {
    // The native target reads the value as an address, so a number would crash there.
    let found = without_objects(&program::library().program);
    assert_eq!(found, Vec::<String>::new());

    let own = "type Side = Left | Right\n\ntype Cell[T] = { value: T }\n\n\
               fn f() -> (Cell[usize], Cell[Side], Cell[Option[usize]]) {\n  \
               let number = Cell { value: 1 }\n  let side = Cell { value: Left }\n  \
               (number, side, Cell { value: None })\n}\n";
    let own = program::compile(own).program.unwrap();
    assert_eq!(without_objects(&own), ["f: Cell[usize]", "f: Cell[Side]"]);
}

/// The types of the cells in the variables of a program whose value is no object.
fn without_objects(program: &Program) -> Vec<String> {
    let has_fields = |id: ItemId| {
        let mut types = program.declared.types.iter();
        let found = types.find(|declared| declared.id == id).unwrap();
        match &found.definition {
            Definition::Sum(variants) => variants.iter().any(|variant| !variant.fields.is_empty()),
            Definition::Record(_) | Definition::Wrapper(_) => true,
        }
    };
    let is_object = |ty: &Ty| match ty {
        Ty::Integer(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::Unit => false,
        Ty::Named { id, .. } => has_fields(*id),
        Ty::String
        | Ty::Never
        | Ty::Parameter(_)
        | Ty::Array(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function { .. }
        | Ty::Row(_)
        | Ty::Effect { .. } => true,
    };
    let mut found = Vec::new();
    for function in &program.functions {
        for (_, variable) in function.body.variables.iter() {
            let mut left = vec![&variable.ty];
            while let Some(ty) = left.pop() {
                left.extend(ty.parts());
                let Ty::Named {
                    name, arguments, ..
                } = ty
                else {
                    continue;
                };
                let line = format!("{}: {ty}", function.name);
                let is_wrong = name == "Cell" && !arguments.iter().all(is_object);
                if is_wrong && !found.contains(&line) {
                    found.push(line);
                }
            }
        }
    }
    found
}

/// Compiles a program without problems and gives its Core.
fn core_program(text: &str) -> Program {
    let compilation = program::compile(text);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    compilation.program.unwrap()
}

fn function_id(program: &Program, name: &str) -> ItemId {
    program
        .functions
        .iter()
        .find(|function| function.name == name)
        .map(|function| function.id)
        .unwrap()
}

fn has_value(program: &Program, caller: &str, value: ItemId) -> bool {
    let function = program
        .functions
        .iter()
        .find(|function| function.name == caller)
        .unwrap();
    function
        .body
        .expressions
        .iter()
        .any(|(_, expression)| matches!(expression, Expr::Value(id) if *id == value))
}

fn has_call(program: &Program, caller: &str, callee: ItemId) -> bool {
    let function = program
        .functions
        .iter()
        .find(|function| function.name == caller)
        .unwrap();
    function.body.expressions.iter().any(
        |(_, expression)| matches!(expression, Expr::Call { used, .. } if used.function == callee),
    )
}

// [EFF-06]
#[test]
fn a_constant_function_is_calculated_once_and_calls_use_its_value() {
    let program = core_program(
        "
effect Counter { fn next() -> i32 }
type Row = { name: String, weight: i32 }
fn row(name: String, weight: i32) -> Row { Row { name, weight } }
fn table() -> Array[Row] { [row(\"a\", 1), row(\"b\", 2)] }
fn pure() -> i32 { 7 }
fn alias() -> Array[Row] { table() }
fn use_table() -> Array[Row] { table() }
fn use_alias() -> Array[Row] { alias() }
fn use_pure() -> i32 { pure() }
fn panics() -> i32 { panic(\"no\") }
fn use_panics() -> i32 { panics() }
fn counted() -> i32 does Counter { Counter.next() }
fn use_counted() -> i32 does Counter { counted() }
fn changes() -> i32 { let mut count = 0; let add = fn() { count += 1; count }; add() }
fn use_changes() -> i32 { changes() }
fn plus(base: u8) -> u8 { base + 10 }
fn overflows() -> u8 { plus(250) }
fn use_overflows() -> u8 { overflows() }
fn loops() -> i32 { let mut count = 0; for n in 0..10 { count += n }; count }
fn use_loops() -> i32 { loops() }
fn forever() -> i32 { forever() }
fn use_forever() -> i32 { forever() }
fn seven() -> i32 { 7 }
fn use_seven() -> i32 { seven() }
fn use_seven_value() -> i32 { let f = seven; f() }
",
    );
    let table = function_id(&program, "table");
    let row = function_id(&program, "row");
    let pure = function_id(&program, "pure");
    let alias = function_id(&program, "alias");
    for promoted in [table, pure, alias] {
        assert!(program.values.contains(&promoted));
    }
    assert!(!program.values.contains(&row));
    assert!(has_value(&program, "use_table", table));
    assert!(!has_call(&program, "use_table", table));
    assert!(has_value(&program, "use_alias", alias));
    assert!(has_value(&program, "use_pure", pure));
    assert!(has_call(&program, "table", row));
    let table_at = program.values.iter().position(|id| *id == table).unwrap();
    let alias_at = program.values.iter().position(|id| *id == alias).unwrap();
    assert!(table_at < alias_at);
    let rejected = [
        ("panics", "use_panics"),
        ("counted", "use_counted"),
        ("changes", "use_changes"),
        ("overflows", "use_overflows"),
        ("loops", "use_loops"),
        ("forever", "use_forever"),
        ("seven", "use_seven"),
    ];
    for (callee, caller) in rejected {
        let id = function_id(&program, callee);
        assert!(!program.values.contains(&id), "{callee}");
        assert!(has_call(&program, caller, id), "{caller}");
        assert!(!has_value(&program, caller, id), "{caller}");
    }
}

// [EFF-06], [ARC-20]
#[test]
fn a_constant_that_makes_too_much_is_not_calculated_once() {
    let huge = "x".repeat(70_000);
    let program = core_program(&format!(
        "fn huge() -> String {{ \"{huge}\" }}\nfn use_huge() -> String {{ huge() }}\nfn small() -> String {{ \"ok\" }}\nfn use_small() -> String {{ small() }}\n"
    ));
    let huge = function_id(&program, "huge");
    let small = function_id(&program, "small");
    assert!(!program.values.contains(&huge));
    assert!(has_call(&program, "use_huge", huge));
    assert!(program.values.contains(&small));
    assert!(has_value(&program, "use_small", small));
}

// [EFF-06], [PRG-76]
#[test]
fn a_debugger_keeps_constant_functions_as_calls() {
    let compilation = program::compile_debugger(
        "fn table() -> Array[i32] { [1, 2, 3] }\nfn use_table() -> Array[i32] { table() }\n",
    );
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let program = compilation.program.unwrap();
    let table = function_id(&program, "table");
    assert!(!program.values.contains(&table));
    assert!(has_call(&program, "use_table", table));
    assert!(!has_value(&program, "use_table", table));
}

// [EFF-06]
#[test]
fn a_value_that_can_hold_a_cell_is_not_calculated_once() {
    let program =
        core_program("import std/encoding/json\nfn text() -> String { json.encode(1) }\n");
    let writers: Vec<_> = program
        .functions
        .iter()
        .filter(|function| function.name == "new_writer")
        .collect();
    assert!(!writers.is_empty());
    for function in writers {
        assert!(!program.values.contains(&function.id));
    }
}
