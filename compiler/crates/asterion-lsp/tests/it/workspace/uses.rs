//! The list of uses has the same places as a rename, and the clauses of an operation are found.

use serde_json::Value;

use crate::workspace::world::{World, member};

const API: &str = "\
pub effect Board {
  fn add(title: String) -> Unit
}

pub type Task = { title: String }

pub type State =
  | Open
  | Closed
";

const SERVICE: &str = "\
import board_api (Board, State, Task)

/// Runs `body`, and forgets what it adds.
pub fn serve(body: fn() -> Unit does Board) -> Unit {
  handle body() { Board.add(_) => () }
}

pub fn title(task: Task) -> String { task.title }

pub fn next(state: State) -> State {
  match state {
    Open => Closed
    Closed => Open
  }
}
";

const PAGE: &str = "\
import board_api (Board)

pub fn tea() -> Unit does Board { Board.add(\"tea\") }
";

fn board(marked: &str) -> World {
    let marked = |text: &str| text.replacen(marked, &format!("^{marked}"), 1);
    World::new(&[
        member("board_api", &[], &[("lib", &marked(API))]),
        member("board_service", &["board_api"], &[("lib", SERVICE)]),
        member("board_page", &["board_api"], &[("lib", PAGE)]),
    ])
}

/// The places in an answer, such as `board_page:3`.
fn places(answer: &Value) -> Vec<String> {
    let places = answer["result"].as_array().unwrap().iter().map(|place| {
        let uri = place["uri"].as_str().unwrap();
        let member = uri.strip_prefix("file:///work/").unwrap();
        let member = member.split('/').next().unwrap();
        let line = place["range"]["start"]["line"].as_u64().unwrap() + 1;
        format!("{member}:{line}")
    });
    places.collect()
}

fn asked(method: &str, marked: &str) -> Vec<String> {
    let world = board(marked);
    places(&world.ask(method, &world.place()))
}

// [PKG-24]
#[test]
fn uses_of_every_kind_of_name_are_found_in_all_packages() {
    let uses = |marked| asked("textDocument/references", marked);
    assert_eq!(
        uses("add("),
        ["board_api:2", "board_page:3", "board_service:5"]
    );
    assert_eq!(uses("title: String }"), ["board_api:5", "board_service:8"]);
    assert_eq!(
        uses("Open"),
        ["board_api:8", "board_service:12", "board_service:13"]
    );
    assert_eq!(
        uses("Task"),
        ["board_api:5", "board_service:1", "board_service:8"]
    );
}

// [PKG-24]
#[test]
fn an_operation_leads_to_the_clauses_that_handle_it() {
    assert_eq!(
        asked("textDocument/implementation", "add("),
        ["board_service:5"]
    );
}

// [PKG-24]
#[test]
fn a_clause_shows_its_operation() {
    let service = SERVICE.replacen("Board.add", "Board.^add", 1);
    let world = World::new(&[
        member("board_api", &[], &[("lib", API)]),
        member("board_service", &["board_api"], &[("lib", &service)]),
    ]);
    let hover = world.ask("textDocument/hover", &world.place());
    let text = hover["result"]["contents"]["value"].as_str().unwrap();
    assert!(text.contains("fn add(title: String) -> Unit"), "{text}");
    let definition = world.ask("textDocument/definition", &world.place());
    let uri = definition["result"]["uri"].as_str().unwrap();
    assert!(uri.ends_with("board_api/src/lib.ast"), "{uri}");
    assert_eq!(definition["result"]["range"]["start"]["line"], 1);
}

// [PKG-24], [EFF-12]
#[test]
fn an_operation_in_its_own_clause_says_where_it_goes() {
    let shown = |call: &str| {
        let text = format!(
            "effect Ask {{ fn ask(x: i32) -> i32 }}\n\n\
             fn more[T, E](body: fn() -> T does (Ask, E)) -> T does Ask, E {{\n  \
               handle body() {{ Ask.ask(x) => {call} }}\n}}\n"
        );
        let world = World::file(&text);
        world.ask("textDocument/hover", &world.place())["result"].to_string()
    };
    let further_out = "goes to the handler further out";
    assert!(shown("Ask.^ask(x + 1)").contains(further_out));
    assert!(!shown("handle Ask.^ask(x) { Ask.ask(y) => y }").contains(further_out));
    assert!(!shown("x.^abs()").contains(further_out));
}
