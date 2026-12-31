//! Random Asterion programs for checking that targets agree. There are six kinds: `program` makes
//! those about values and calculations, `flows` those about the order in which things happen,
//! `shared` those about variables that closures and clauses change while others read their value,
//! `places` those about steps that change something inside of a variable, `floats` those that
//! calculate with numbers with a point, and `chains` those about loops that hand their elements on in
//! arrays.

mod body;
mod chains;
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
