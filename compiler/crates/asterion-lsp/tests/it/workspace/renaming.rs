//! Renaming changes every use, in all packages, or nothing.

use crate::workspace::world::{World, member};

const API: &str = "\
pub type Task = { id: i32, title: String } deriving (Eq, Debug)

pub type Problem =
  | Missing { id: i32 }
  | Closed

pub effect Board {
  fn add(title: String) -> Task
  fn close(id: i32) -> Unit
}

pub trait Titled {
  fn title(self) -> String
}

impl Titled for Problem {
  fn title(self) -> String { \"a problem\" }
}

pub fn untitled(id: i32) -> Task { Task { id, title: \"\" } }
";

const SERVICE: &str = "\
import board_api (Board, Problem, Task, Titled, untitled)

/// A task of this service.
pub type Row = { task: Task }

impl Titled for Row {
  fn title(self) -> String { self.task.title }
}

pub fn serve[T, E](body: fn() -> T does (Board, E)) -> T does E {
  handle body() {
    Board.add(title) => resume(Task { id: 1, title })
    Board.close(_) => resume(())
  }
}

pub fn why(problem: Problem) -> i32 {
  match problem {
    Missing { id } => id
    Closed => 0
  }
}

pub fn first() -> Task { { ..untitled(id: 1), title: \"first\" } }

test \"tasks are added\" {
  let task = serve { Board.add(\"tea\") }
  assert(task.title == \"tea\")
  assert(why(Missing { id: 3 }) == 3)
  serve { Board.close(task.id) }
}
";

const PAGE: &str = "\
import board_api (Board)

pub fn add_all(titles: Array[String]) -> Unit does Board {
  for title in titles {
    let task: board_api.Task = Board.add(title)
    let board_api.Task { id, title: _ } = task
    Board.close(id)
  }
}
";

const API_TEST: &str = "\
import lib (Board, untitled)

test \"an API can be pretended\" {
  let task = handle { Board.add(\"tea\") } {
    Board.add(_) => resume(untitled(2))
    Board.close(_) => resume(())
  }
  assert(task.id == 2)
}
";

/// The three packages, with a `^` before the first `marked` in the module `lib` of the API.
fn board(marked: &str) -> World {
    let api = API.replacen(marked, &format!("^{marked}"), 1);
    assert_ne!(api, API, "`{marked}` is there");
    World::new(&[
        member("board_api", &[], &[("lib", &api), ("lib_test", API_TEST)]),
        member("board_service", &["board_api"], &[("lib", SERVICE)]),
        member("board_page", &["board_api"], &[("lib", PAGE)]),
    ])
}

fn renamed(marked: &str, new_name: &str) -> World {
    let changed = board(marked).renamed(new_name).unwrap();
    changed.is_right();
    changed
}

// [PKG-24]
#[test]
fn an_operation_is_renamed_in_the_clauses_that_handle_it() {
    let changed = renamed("add(title", "create");
    let service = changed.module("board_service", "lib");
    assert!(service.contains("    Board.create(title) => resume("));
    assert!(service.contains("serve { Board.create(\"tea\") }"));
    assert!(
        changed
            .module("board_page", "lib")
            .contains("= Board.create(title)")
    );
    let test = changed.module("board_api", "lib_test");
    assert!(test.contains("handle { Board.create(\"tea\") } {\n    Board.create(_) =>"));
}

// [PKG-24]
#[test]
fn an_effect_is_renamed_before_each_of_its_operations() {
    let changed = renamed("Board {", "Desk");
    for (member, module) in [
        ("board_api", "lib"),
        ("board_api", "lib_test"),
        ("board_service", "lib"),
        ("board_page", "lib"),
    ] {
        let text = changed.module(member, module);
        assert!(text.contains("Desk") && !text.contains("Board"), "{text}");
    }
}

// [PKG-24]
#[test]
fn a_type_is_renamed_in_every_package() {
    let task = renamed("Task =", "Job");
    assert!(
        task.module("board_page", "lib")
            .contains("let board_api.Job { id, title: _ } = task")
    );
    assert!(
        task.module("board_service", "lib")
            .contains("pub type Row = { task: Job }")
    );
}

// [PKG-24]
#[test]
fn a_field_is_renamed_in_every_package() {
    let title = renamed("title: String }", "name");
    let service = title.module("board_service", "lib");
    assert!(service.contains("Task { id: 1, name: title }"), "{service}");
    assert!(service.contains(", name: \"first\" }"), "{service}");
    assert!(service.contains("fn title(self) -> String { self.task.name }"));
    assert!(
        title
            .module("board_page", "lib")
            .contains("{ id, name: _ }")
    );
}

// [PKG-24]
#[test]
fn a_variant_is_renamed_in_every_package() {
    let missing = renamed("Missing", "Absent");
    let service = missing.module("board_service", "lib");
    assert!(service.contains("    Absent { id } => id"));
    assert!(service.contains("why(Absent { id: 3 })"));
}

// [PKG-24]
#[test]
fn a_field_of_a_variant_is_renamed_in_every_package() {
    let id = renamed("id: i32 }\n  | Closed", "number");
    let service = id.module("board_service", "lib");
    assert!(service.contains("    Missing { number: id } => id"));
    assert!(service.contains("Missing { number: 3 }"));
}

// [PKG-24]
#[test]
fn a_trait_is_renamed_where_it_is_implemented() {
    let named = renamed("Titled {", "Named");
    assert!(
        named
            .module("board_service", "lib")
            .contains("impl Named for Row")
    );
}

// [PKG-24]
#[test]
fn a_function_of_a_trait_is_renamed_in_its_implementations() {
    let name = renamed("title(self)", "name");
    let service = name.module("board_service", "lib");
    assert!(service.contains("  fn name(self) -> String { self.task.title }"));
}

// [PKG-24]
#[test]
fn a_parameter_is_renamed_where_a_call_names_it() {
    let number = renamed("id: i32) -> Task {", "number");
    assert!(
        number
            .module("board_api", "lib")
            .contains("Task { id: number, title")
    );
    assert!(
        number
            .module("board_service", "lib")
            .contains("untitled(number: 1)")
    );
}

// [PKG-24]
#[test]
fn a_place_in_another_package_renames_the_same() {
    let service = SERVICE.replacen("Board.add(title) =>", "Board.^add(title) =>", 1);
    let world = World::new(&[
        member("board_api", &[], &[("lib", API), ("lib_test", API_TEST)]),
        member("board_service", &["board_api"], &[("lib", &service)]),
        member("board_page", &["board_api"], &[("lib", PAGE)]),
    ]);
    let from_clause = world.renamed("create").unwrap();
    let from_effect = renamed("add(title", "create");
    for (member, module) in [
        ("board_api", "lib"),
        ("board_api", "lib_test"),
        ("board_service", "lib"),
        ("board_page", "lib"),
    ] {
        assert_eq!(
            from_clause.module(member, module),
            from_effect.module(member, module)
        );
    }
}

fn refused(text: &str, new_name: &str) -> String {
    World::file(text).renamed(new_name).err().unwrap().0
}

// [PKG-24]
#[test]
fn a_new_name_that_changes_what_other_code_means_is_refused() {
    // The call would call the parameter.
    let hidden = refused(
        "fn ^twice(value: i32) -> i32 { value * 2 }\n\nfn four(double: i32) -> i32 { twice(double) }\n",
        "double",
    );
    assert_eq!(
        hidden,
        "`double` would then mean something else in shop/src/main.ast:3: choose another name"
    );
    // The variable of the closure would hide the one outside.
    let inner = refused(
        "fn add(^base: i32, items: Array[i32]) -> Array[i32] {\n  items.map(fn(item) item + base)\n}\n",
        "item",
    );
    assert_eq!(inner, "`item` already exists here");
    let next = refused(
        "type ^Shape = { side: i32 }\n\ntype Circle = { r: i32 }\n",
        "Circle",
    );
    assert_eq!(next, "`Circle` already exists here");
}

// [PKG-24]
#[test]
fn a_name_that_another_closure_has_as_well_is_no_obstacle() {
    let world = World::file(
        "fn sums(items: Array[i32]) -> Array[i32] {\n  items.map(fn(^x) x + 1).map(fn(item) item + 2)\n}\n",
    );
    let changed = world.renamed("item").unwrap();
    let text = changed.module("shop", "main");
    assert!(text.contains("items.map(fn(item) item + 1).map(fn(item) item + 2)"));
}

// [PKG-24], [FFI-01]
#[test]
fn a_foreign_function_keeps_the_name_that_it_has_there() {
    let text = "extern \"js\" from \"./page.js\" {\n  fn ^now() -> f64 does ()\n}\n\npub fn time() -> f64 { now() }\n";
    assert_eq!(
        refused(text, "today"),
        "`now` is also the name of the function in the foreign code, so it has to be changed there \
         and here by hand"
    );
}
