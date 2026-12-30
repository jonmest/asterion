//! Random Asterion programs for checking that targets agree. There are three kinds: `program` makes
//! those about values and calculations, `flows` those about the order in which things happen, and
//! `shared` those about variables that closures and clauses change while others read their value.

mod body;
mod command;
mod expr;
mod features;
mod flows;
mod folds;
mod functions;
mod numbers;
mod program;
mod shared;
#[cfg(test)]
mod tests;
mod types;
mod values;

pub(crate) use command::run;
