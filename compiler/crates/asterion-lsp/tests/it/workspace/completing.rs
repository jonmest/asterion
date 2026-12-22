//! What completion offers, and what is in the file after a choice.

use serde_json::Value;

use crate::workspace::world::World;

/// What is offered at the marked place.
fn offered(world: &World) -> Vec<Value> {
    let answer = world.ask("textDocument/completion", &world.place());
    answer["result"]["items"].as_array().unwrap().clone()
}

fn labels(items: &[Value]) -> Vec<&str> {
    let labels = items.iter().map(|item| item["label"].as_str().unwrap());
    labels.collect()
}

const REMOTE: &str = "\
import std/remote with Api

pub effect Notes {
  fn count() -> i32
} deriving (Remote)

pub fn api() -> Api { Api { path: \"/api\", version: \"1\" } }

pub fn all() -> i32 does Notes { Notes.^count() }
";

// [PKG-24], [PRG-20]
#[test]
fn an_effect_offers_what_can_be_written_after_its_dot() {
    let items = offered(&World::file(REMOTE));
    let labels = labels(&items);
    assert_eq!(labels.first(), Some(&"count"));
    assert!(labels.contains(&"exchange"), "{labels:?}");
    let is_name = |label: &&str| {
        label
            .chars()
            .all(|letter| letter.is_alphanumeric() || letter == '_')
    };
    assert!(labels.iter().all(is_name), "{labels:?}");
}
