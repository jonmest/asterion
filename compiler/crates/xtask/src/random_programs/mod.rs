//! Random Asterion programs for checking that targets agree.

mod body;
mod command;
mod expr;
mod features;
mod folds;
mod functions;
mod numbers;
mod program;
#[cfg(test)]
mod tests;
mod types;
mod values;

pub(crate) use command::run;
