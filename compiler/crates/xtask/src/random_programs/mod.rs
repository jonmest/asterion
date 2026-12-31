//! Random Asterion programs for checking that targets agree. There are five kinds: `program` makes
//! those about values and calculations, `flows` those about the order in which things happen,
//! `shared` those about variables that closures and clauses change while others read their
//! value, `floats` those that calculate with numbers with a point, and `keys` those that sort
//! values of all types and use them as keys.

mod body;
mod command;
mod expr;
mod features;
mod floats;
mod flows;
mod folds;
mod functions;
mod keys;
mod numbers;
mod program;
mod shared;
#[cfg(test)]
mod tests;
mod types;
mod values;

pub(crate) use command::run;
