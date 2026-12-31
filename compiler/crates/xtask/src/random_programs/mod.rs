//! Random Asterion programs for checking that targets agree. There are five kinds: `program` makes
//! those about values and calculations, `flows` those about the order in which things happen,
//! `shared` those about variables that closures and clauses change while others read their value,
//! `places` those about steps that change something inside of a variable, and `floats` those that
//! calculate with numbers with a point.

mod body;
mod command;
mod expr;
mod features;
mod floats;
mod flows;
mod folds;
mod functions;
mod numbers;
mod places;
mod program;
mod shared;
#[cfg(test)]
mod tests;
mod types;
mod values;

pub(crate) use command::run;
