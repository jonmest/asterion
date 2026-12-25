//! A whole random Asterion program.

use std::fmt::Write as _;

use super::body;
use super::features::Features;
use super::folds;
use super::functions;
use super::numbers::Random;
use super::types::Decls;

/// Writes a program for `seed`.
pub(crate) fn generate(seed: u64) -> String {
    let features = Features::for_seed(seed);
    let mut rng = Random::new(seed);
    let decls = Decls::generate(&mut rng, features);
    let functions = functions::plan(&mut rng, features, &decls);
    let mut text = String::new();
    text.push_str(&decls.records_source());
    text.push_str(&decls.sums_source());
    text.push_str(&functions::render_all(
        &functions, &mut rng, features, &decls,
    ));
    let (declared, main_body) = body::body(&mut rng, features, &decls, &functions);
    text.push_str(&declared);
    writeln!(text, "fn main() -> Unit does Console {{\n{main_body}}}").ok();
    let mut head = String::new();
    if text.contains("List[") {
        head.push_str("import std/core/list with List\n");
    }
    if text.contains("Stream.") {
        head.push_str("import std/core/stream with Stream\n");
    }
    if text.contains("Folded") {
        text.insert_str(0, folds::TYPES);
    }
    format!("{head}\n{text}")
}
