//! Random Asterion programs for checking that targets agree.

mod body;
mod command;
mod numbers;
mod program;
#[cfg(test)]
mod tests;
mod values;

pub(crate) use command::run;
