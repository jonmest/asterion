//! Random Asterion programs for checking that targets agree. There are two kinds: `program` makes
//! those about values and calculations, and `flows` those about the order in which things happen.

mod body;
mod command;
mod expr;
mod features;
mod flows;
mod folds;
mod functions;
mod numbers;
mod program;
#[cfg(test)]
mod tests;
mod types;
mod values;

pub(crate) use command::run;
